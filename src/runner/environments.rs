//! Environment lifecycle: `none → queued → provisioning → ready`, then `stopped`, `repairing`,
//! `failed` or `destroyed`.
//!
//! Every state change is a compare-and-set on `state_version`, so two workers never both win a
//! transition. A build, start, stop or destroy holds the environment's build lock for its whole
//! run; follow-up jobs are dispatched only after the lock is released. A build waits in `queued`
//! while [`max_running`](crate::config::runner::Runner::max_running) environments are already up,
//! and the next queued one is admitted whenever one stops, fails or is destroyed.
//!
//! Provisioning never fails its job: an unreachable runner or a refused recipe is a `failed`
//! state with its reason, and a build or health failure goes to [`repair`](super::repair) while
//! attempts are left.

use std::path::Path;
use std::time::{Duration, Instant};

use laravel::cache;
use laravel::db::Json;
use laravel::model::{create, update};
use laravel::time::ToSpan;
use serde::{Deserialize, Serialize};

use super::anaya_override::{self, Owner};
use super::engine::{Container, Engine};
use super::jobs::{EnvironmentAction, ProvisionEnvironment, RepairEnvironment};
use super::recipe::{self, Recipe};
use super::ssh::clip;
use super::{
    APP_SERVICE, MAIN_SLOT, RunnerError, TOPICS, engine, ensure_enabled, project_name, recipe_dir, slot_dir,
    validator, work_root,
};
use crate::models::{EnvState, Repository, RunnerEnvironment, repo_key, scope};

/// Seconds `compose up --build` may take.
pub const BUILD_TIMEOUT: u64 = 1800;
/// Seconds `compose up` may take when the image is already built.
pub const UP_TIMEOUT: u64 = 600;
/// Seconds every container has to be running and healthy after `up`.
pub const HEALTHY_TIMEOUT: u64 = 180;
pub const HEALTHY_POLL: Duration = Duration::from_secs(3);
/// Seconds the build lock is held at most: past the build, the health wait and the setup steps.
pub const BUILD_LOCK: i64 = 2400;
/// Container logs kept in a health report, per unhealthy container.
pub const REPORT_LOG_LINES: u64 = 60;
/// Most characters of output kept on a failure.
pub const FAILURE_CHARS: usize = 8000;

/// Where a build failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// No checkout, or a recipe the validator refused.
    Static,
    /// Firewall, network, files or workspace sync.
    Setup,
    /// `compose up --build`.
    Build,
    /// A container exited, went unhealthy or never became healthy.
    Health,
}

impl Stage {
    /// Only a broken recipe is worth asking Claude about.
    pub fn repairable(self) -> bool {
        matches!(self, Self::Build | Self::Health)
    }
}

/// A failed build, with what the owner and a repair need to see.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Failure {
    pub stage: Stage,
    pub message: String,
    /// The build output or the unhealthy containers' logs, clipped.
    pub output: String,
    /// The runner itself failed, not the recipe.
    pub offline: bool,
}

impl Failure {
    fn new(stage: Stage, message: impl Into<String>, output: impl Into<String>) -> Self {
        Self {
            stage,
            message: message.into(),
            output: clip(&output.into(), FAILURE_CHARS),
            offline: false,
        }
    }

    fn runner(stage: Stage, error: super::EngineError) -> Self {
        let offline = error.is_offline() || matches!(error, super::EngineError::TimedOut(_));
        Self {
            offline,
            ..Self::new(stage, error.to_string(), "")
        }
    }
}

/// Finds or makes the environment row for a repository, and for a campaign when one owns it.
/// Never talks to the runner.
pub async fn environment_for(campaign_id: Option<u64>, repository: &Repository) -> laravel::Result<RunnerEnvironment> {
    let key = repo_key(&repository.name);
    let project = project_name(&scope(campaign_id, repository.id), &key);
    if let Some(env) = RunnerEnvironment::query()
        .filter(RunnerEnvironment::project.eq(project.clone()))
        .first()
        .await?
    {
        return Ok(env);
    }
    create!(RunnerEnvironment {
        repository_id: repository.id,
        campaign_id,
        repo_key: key,
        project,
        state: EnvState::None,
        checkout: repository.local_path.clone(),
    })
    .await
}

pub async fn find(id: u64) -> laravel::Result<Option<RunnerEnvironment>> {
    RunnerEnvironment::find(id).await
}

async fn reload(env: &RunnerEnvironment) -> laravel::Result<RunnerEnvironment> {
    RunnerEnvironment::find_or_fail(env.id).await
}

/// Moves `env` to `to` when it is still at the version read and in one of `from`. Returns the
/// fresh row when this worker won.
pub async fn transition(
    env: &RunnerEnvironment,
    from: &[EnvState],
    to: EnvState,
) -> laravel::Result<Option<RunnerEnvironment>> {
    let changed = update!(
        RunnerEnvironment::query()
            .filter(RunnerEnvironment::id.eq(env.id))
            .filter(RunnerEnvironment::state_version.eq(env.state_version))
            .filter(RunnerEnvironment::state.is_in(from.iter().copied())) {
            state: to,
            state_version += 1,
        }
    )
    .await?;
    if changed == 0 {
        return Ok(None);
    }
    // A bulk update fires no model events, so the live signal is sent by hand.
    crate::live::touch(TOPICS).await;
    find(env.id).await
}

fn build_lock(id: u64) -> laravel::Result<cache::Lock> {
    cache::lock(&format!("runner:env:{id}:build"), BUILD_LOCK.seconds())
}

/// The checkout to build from: the one given, else the one saved, else the repository's own.
async fn checkout_for(env: &RunnerEnvironment, given: Option<&str>) -> laravel::Result<Option<String>> {
    if let Some(given) = given.map(str::trim).filter(|given| !given.is_empty()) {
        return Ok(Some(given.to_owned()));
    }
    if let Some(saved) = env.checkout.clone().filter(|saved| !saved.is_empty()) {
        return Ok(Some(saved));
    }
    Ok(Repository::find(env.repository_id)
        .await?
        .and_then(|repository| repository.local_path))
}

/// Queues a build from the checkout's recipe. The build itself runs in a job.
pub async fn arm(
    env: &RunnerEnvironment,
    checkout: Option<&str>,
) -> laravel::Result<Result<RunnerEnvironment, RunnerError>> {
    if let Err(error) = ensure_enabled() {
        return Ok(Err(error));
    }
    let env = reload(env).await?;
    if env.state.is_hands_off() {
        return Ok(Err(RunnerError::Busy));
    }
    let Some(checkout) = checkout_for(&env, checkout).await? else {
        return Ok(Err(RunnerError::Fault(
            "The repository has no local checkout to build from. Set its folder first.".into(),
        )));
    };
    // The recipe is read now, from the local disk, so the build always uses what was armed.
    let recipe = match recipe::resolve(Path::new(&checkout)) {
        Ok(recipe) => recipe,
        Err(error) => return Ok(Err(RunnerError::Fault(format!("The checkout can't be read: {error}")))),
    };
    if let Err(error) = validator::check_recipe(&recipe) {
        return Ok(Err(RunnerError::InvalidRecipe(error)));
    }
    let from = [
        EnvState::None,
        EnvState::Ready,
        EnvState::Stopped,
        EnvState::Destroyed,
        EnvState::Failed,
    ];
    let Some(mut env) = transition(&env, &from, EnvState::Queued).await? else {
        return Ok(Err(RunnerError::Busy));
    };
    update!(env {
        checkout: Some(checkout),
        recipe: Some(Json(recipe)),
        repair_attempts: 0,
        last_error: None,
    })
    .await?;
    let _ = (ProvisionEnvironment { environment_id: env.id }).dispatch().await?;
    Ok(Ok(env))
}

/// Queues the stored recipe again, for a repair or a toolchain change.
pub async fn requeue(env: &RunnerEnvironment, from: EnvState) -> laravel::Result<bool> {
    if transition(env, &[from], EnvState::Queued).await?.is_none() {
        return Ok(false);
    }
    let _ = (ProvisionEnvironment { environment_id: env.id }).dispatch().await?;
    Ok(true)
}

/// What a finished build asks for next. Dispatched after the build lock is released.
enum Next {
    Nothing,
    Admit,
    Repair(Failure),
}

/// Builds a queued environment. Called by [`ProvisionEnvironment`].
pub async fn provision(id: u64) -> laravel::Result<()> {
    let next = build_lock(id)?
        .get(async || provision_locked(id).await)
        .await?
        .unwrap_or(Next::Nothing);
    follow(id, next).await
}

async fn follow(id: u64, next: Next) -> laravel::Result<()> {
    match next {
        Next::Nothing => Ok(()),
        Next::Admit => admit_next().await,
        Next::Repair(failure) => {
            let _ = (RepairEnvironment {
                environment_id: id,
                failure,
            })
            .dispatch()
            .await?;
            Ok(())
        }
    }
}

async fn provision_locked(id: u64) -> laravel::Result<Next> {
    let Some(env) = find(id).await? else { return Ok(Next::Nothing) };
    if env.state != EnvState::Queued || ensure_enabled().is_err() {
        return Ok(Next::Nothing);
    }
    let Some(env) = admit(&env).await? else { return Ok(Next::Nothing) };
    let engine = engine().await?;
    match build(&*engine, &env).await {
        Ok(recipe) => {
            let mut env = env;
            let mut slots = env.slot_map();
            slots.insert(MAIN_SLOT.to_owned(), slot_dir(&env, MAIN_SLOT));
            update!(env {
                state: EnvState::Ready,
                state_version += 1,
                env_hash: Some(recipe.hash()),
                image: Some(recipe.image_tag()),
                slots: Some(Json(slots)),
                last_error: None,
                started_at: Some(laravel::now()),
                last_exec_at: Some(laravel::now()),
                stopped_at: None,
            })
            .await?;
            Ok(Next::Admit)
        }
        Err(failure) => fail(env, failure).await,
    }
}

/// Takes a slot under the runner's limit. None leaves the environment queued.
async fn admit(env: &RunnerEnvironment) -> laravel::Result<Option<RunnerEnvironment>> {
    let max = super::config().max_running.max(1);
    let lock = cache::lock("runner:admit", 30.seconds())?;
    let admitted = lock
        .block(30.seconds())
        .get(async || {
            let active = RunnerEnvironment::query()
                .filter(RunnerEnvironment::state.is_in([
                    EnvState::Provisioning,
                    EnvState::Ready,
                    EnvState::Repairing,
                ]))
                .filter(RunnerEnvironment::id.ne(env.id))
                .count()
                .await?;
            if active >= max {
                return Ok(None);
            }
            transition(env, &[EnvState::Queued], EnvState::Provisioning).await
        })
        .await?;
    Ok(admitted)
}

/// Dispatches the oldest queued build when a slot is free.
pub async fn admit_next() -> laravel::Result<()> {
    let queued = RunnerEnvironment::query()
        .filter(RunnerEnvironment::state.eq(EnvState::Queued))
        .order_by(RunnerEnvironment::updated_at)
        .first()
        .await?;
    if let Some(env) = queued {
        let _ = (ProvisionEnvironment { environment_id: env.id }).dispatch().await?;
    }
    Ok(())
}

async fn fail(env: RunnerEnvironment, failure: Failure) -> laravel::Result<Next> {
    let repairs = super::repair::MAX_ATTEMPTS;
    if failure.stage.repairable() && !failure.offline && env.repair_attempts < repairs {
        if let Some(mut env) = transition(&env, &[EnvState::Provisioning], EnvState::Repairing).await? {
            update!(env {
                last_error: Some(failure.message.clone()),
            })
            .await?;
            return Ok(Next::Repair(failure));
        }
        return Ok(Next::Nothing);
    }
    mark_failed(&env, &failure.message).await?;
    Ok(Next::Admit)
}

/// Fails the environment from any state and tells the owner once.
pub async fn mark_failed(env: &RunnerEnvironment, message: &str) -> laravel::Result<()> {
    let mut env = reload(env).await?;
    update!(env {
        state: EnvState::Failed,
        state_version += 1,
        last_error: Some(message.to_owned()),
    })
    .await?;
    super::alerts::environment_failed(&env, message).await;
    Ok(())
}

/// Every step of a build, from the stored recipe to healthy containers.
async fn build(engine: &dyn Engine, env: &RunnerEnvironment) -> Result<Recipe, Failure> {
    let Some(checkout) = env.checkout.clone() else {
        return Err(Failure::new(Stage::Static, "There is no checkout to build from.", ""));
    };
    if !Path::new(&checkout).is_dir() {
        return Err(Failure::new(
            Stage::Static,
            format!("The checkout folder {checkout} is missing."),
            "",
        ));
    }
    let Some(recipe) = env.built_recipe() else {
        return Err(Failure::new(Stage::Static, "There is no recipe to build.", ""));
    };
    validator::check_recipe(&recipe)
        .map_err(|error| Failure::new(Stage::Static, format!("The recipe was refused: {error}"), ""))?;
    let dir = recipe_dir(&env.project);
    let override_file = anaya_override::render(&Owner::from(env), &env.project, &work_root(env), &recipe)
        .map_err(|error| Failure::new(Stage::Static, format!("The override can't be made: {error}"), ""))?;
    engine
        .firewall()
        .await
        .map_err(|error| Failure::runner(Stage::Setup, error))?;
    engine
        .ensure_network(&env.project)
        .await
        .map_err(|error| Failure::runner(Stage::Setup, error))?;
    let mut files = recipe.files();
    files.push(("anaya.override.yml".to_owned(), override_file));
    engine
        .write_files(&dir, &files)
        .await
        .map_err(|error| Failure::runner(Stage::Setup, error))?;
    engine
        .sync_up(&checkout, &slot_dir(env, MAIN_SLOT), &[])
        .await
        .map_err(|error| Failure::runner(Stage::Setup, error))?;
    // podman-compose never re-creates a running container on `up -d`, so a changed recipe takes
    // the old containers down first. Named volumes stay.
    if env.env_hash.as_deref().is_some_and(|built| built != recipe.hash()) {
        engine
            .compose(&env.project, &dir, &["down"], UP_TIMEOUT)
            .await
            .map_err(|error| Failure::runner(Stage::Setup, error))?;
    }
    up(engine, env, &recipe).await?;
    Ok(recipe)
}

/// `compose up -d`, building the image first when the runner doesn't have it, then the health wait.
async fn up(engine: &dyn Engine, env: &RunnerEnvironment, recipe: &Recipe) -> Result<(), Failure> {
    let built = engine
        .image_exists(&recipe.image_tag())
        .await
        .map_err(|error| Failure::runner(Stage::Build, error))?;
    let (args, timeout): (&[&str], u64) = if built {
        (&["up", "-d"], UP_TIMEOUT)
    } else {
        (&["up", "-d", "--build"], BUILD_TIMEOUT)
    };
    let result = engine
        .compose(&env.project, &recipe_dir(&env.project), args, timeout)
        .await
        .map_err(|error| Failure::runner(Stage::Build, error))?;
    if !result.successful() {
        return Err(Failure::new(
            Stage::Build,
            format!("The build failed with exit code {}.", result.exit_code),
            result.output(),
        ));
    }
    wait_healthy(engine, &env.project).await
}

/// What a project's containers say: None while some are still starting.
pub fn judge(containers: &[Container]) -> Option<Result<(), Vec<&Container>>> {
    let bad: Vec<&Container> = containers
        .iter()
        .filter(|container| !container.running() || container.health() == Some("unhealthy"))
        .collect();
    if !bad.is_empty() {
        return Some(Err(bad));
    }
    let app = containers
        .iter()
        .any(|container| container.service() == Some(APP_SERVICE));
    let starting = containers
        .iter()
        .any(|container| container.health() == Some("starting"));
    (app && !starting).then_some(Ok(()))
}

/// Waits until every container of the project runs and none is unhealthy or still starting.
pub async fn wait_healthy(engine: &dyn Engine, project: &str) -> Result<(), Failure> {
    let deadline = Instant::now() + Duration::from_secs(HEALTHY_TIMEOUT);
    loop {
        let containers: Vec<Container> = engine
            .list()
            .await
            .map_err(|error| Failure::runner(Stage::Health, error))?
            .into_iter()
            .filter(|container| container.project() == Some(project))
            .collect();
        match judge(&containers) {
            Some(Ok(())) => return Ok(()),
            Some(Err(bad)) => {
                let names: Vec<String> = bad.iter().map(|container| container.name.clone()).collect();
                let report = health_report(engine, &bad).await;
                return Err(Failure::new(
                    Stage::Health,
                    format!("Not healthy: {}.", names.join(", ")),
                    report,
                ));
            }
            None if Instant::now() >= deadline => {
                return Err(Failure::new(
                    Stage::Health,
                    format!("The containers weren't healthy after {HEALTHY_TIMEOUT} seconds."),
                    "",
                ));
            }
            None => tokio::time::sleep(HEALTHY_POLL).await,
        }
    }
}

/// The last log lines of each failing container.
pub async fn health_report(engine: &dyn Engine, bad: &[&Container]) -> String {
    let mut report = String::new();
    for container in bad {
        let logs = engine
            .logs(&container.id, REPORT_LOG_LINES)
            .await
            .unwrap_or_else(|error| error.to_string());
        report.push_str(&format!("== {} ({}) ==\n{}\n", container.name, container.status_text, logs.trim_end()));
    }
    report
}

/// Gets an environment ready for commands: a ready one as is, a stopped one started again.
pub async fn acquire(env: &RunnerEnvironment) -> laravel::Result<Result<RunnerEnvironment, RunnerError>> {
    if let Err(error) = ensure_enabled() {
        return Ok(Err(error));
    }
    let env = reload(env).await?;
    match env.state {
        EnvState::Ready => Ok(Ok(env)),
        EnvState::Stopped => start(&env).await,
        EnvState::Queued | EnvState::Provisioning | EnvState::Repairing => Ok(Err(RunnerError::Busy)),
        state => Ok(Err(RunnerError::NotReady(state))),
    }
}

/// Starts a stopped environment again from its built recipe.
async fn start(env: &RunnerEnvironment) -> laravel::Result<Result<RunnerEnvironment, RunnerError>> {
    let id = env.id;
    let started = build_lock(id)?
        .get(async || {
            let Some(env) = find(id).await? else {
                return Ok(Err(RunnerError::Fault("The environment is gone.".into())));
            };
            if env.state == EnvState::Ready {
                return Ok(Ok(env));
            }
            let Some(env) = transition(&env, &[EnvState::Stopped], EnvState::Provisioning).await? else {
                return Ok(Err(RunnerError::Busy));
            };
            let Some(recipe) = env.built_recipe() else {
                mark_failed(&env, "There is no recipe to start from.").await?;
                return Ok(Err(RunnerError::NotReady(EnvState::Failed)));
            };
            let engine = engine().await?;
            match up(&*engine, &env, &recipe).await {
                Ok(()) => {
                    let mut env = env;
                    update!(env {
                        state: EnvState::Ready,
                        state_version += 1,
                        started_at: Some(laravel::now()),
                        last_exec_at: Some(laravel::now()),
                        stopped_at: None,
                        last_error: None,
                    })
                    .await?;
                    Ok(Ok(env))
                }
                Err(failure) => {
                    mark_failed(&env, &failure.message).await?;
                    Ok(Err(RunnerError::Fault(failure.message)))
                }
            }
        })
        .await?;
    Ok(started.unwrap_or(Err(RunnerError::Busy)))
}

/// Marks the environment used now, so the idle stop counts from the last command.
pub async fn release(env: &RunnerEnvironment) -> laravel::Result<()> {
    RunnerEnvironment::query()
        .filter(RunnerEnvironment::id.eq(env.id))
        .update()
        .last_exec_at(Some(laravel::now()))
        .await?;
    Ok(())
}

/// An action on an environment, run by [`EnvironmentAction`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Stop,
    Destroy,
    Restart,
}

async fn queue(env: &RunnerEnvironment, action: Action) -> laravel::Result<Result<(), RunnerError>> {
    if let Err(error) = ensure_enabled() {
        return Ok(Err(error));
    }
    let env = reload(env).await?;
    if env.state.is_hands_off() {
        return Ok(Err(RunnerError::Busy));
    }
    let allowed = match action {
        Action::Stop => env.state == EnvState::Ready,
        Action::Destroy => env.state != EnvState::Destroyed,
        Action::Restart => matches!(env.state, EnvState::Ready | EnvState::Stopped),
    };
    if !allowed {
        return Ok(Err(RunnerError::NotReady(env.state)));
    }
    let _ = (EnvironmentAction {
        environment_id: env.id,
        action,
    })
    .dispatch()
    .await?;
    Ok(Ok(()))
}

/// Queues a stop: containers stopped, volumes and workspace kept.
pub async fn stop(env: &RunnerEnvironment) -> laravel::Result<Result<(), RunnerError>> {
    queue(env, Action::Stop).await
}

/// Queues a destroy: containers, volumes, recipe folder and workspace gone.
pub async fn destroy(env: &RunnerEnvironment) -> laravel::Result<Result<(), RunnerError>> {
    queue(env, Action::Destroy).await
}

/// Queues a restart of every container.
pub async fn restart(env: &RunnerEnvironment) -> laravel::Result<Result<(), RunnerError>> {
    queue(env, Action::Restart).await
}

/// Runs an action now, under the build lock. Called by [`EnvironmentAction`] and the reaper.
/// Returns the failure, if any, in words.
pub async fn act(id: u64, action: Action) -> laravel::Result<Result<(), String>> {
    if ensure_enabled().is_err() {
        return Ok(Err("The runner is off.".into()));
    }
    let done = build_lock(id)?
        .get(async || act_locked(id, action).await)
        .await?;
    let Some(done) = done else {
        return Ok(Err("Another step holds the environment.".into()));
    };
    if done.is_ok() && action != Action::Restart {
        admit_next().await?;
    }
    Ok(done)
}

async fn act_locked(id: u64, action: Action) -> laravel::Result<Result<(), String>> {
    let Some(env) = find(id).await? else { return Ok(Ok(())) };
    if env.state.is_hands_off() {
        return Ok(Err("A build or repair is in flight.".into()));
    }
    let engine = engine().await?;
    let dir = recipe_dir(&env.project);
    match action {
        Action::Stop => {
            if env.state != EnvState::Ready {
                return Ok(Ok(()));
            }
            if let Err(error) = engine.compose(&env.project, &dir, &["stop"], UP_TIMEOUT).await {
                return Ok(Err(error.to_string()));
            }
            if let Some(mut env) = transition(&env, &[EnvState::Ready], EnvState::Stopped).await? {
                update!(env {
                    stopped_at: Some(laravel::now()),
                })
                .await?;
            }
            Ok(Ok(()))
        }
        Action::Restart => {
            if env.state != EnvState::Ready {
                return Ok(Ok(()));
            }
            let restarted = match engine.compose(&env.project, &dir, &["restart"], UP_TIMEOUT).await {
                Ok(result) if result.successful() => wait_healthy(&*engine, &env.project).await,
                Ok(result) => Err(Failure::new(Stage::Health, "The restart failed.", result.output())),
                Err(error) => return Ok(Err(error.to_string())),
            };
            match restarted {
                Ok(()) => Ok(Ok(())),
                Err(failure) => {
                    mark_failed(&env, &failure.message).await?;
                    Ok(Err(failure.message))
                }
            }
        }
        Action::Destroy => {
            if env.state == EnvState::Destroyed {
                return Ok(Ok(()));
            }
            let steps = [
                engine.remove_project(&env.project).await,
                engine.purge_dir(&work_root(&env)).await,
                engine.purge_dir(&dir).await,
            ];
            if let Some(Err(error)) = steps.into_iter().find(Result::is_err) {
                return Ok(Err(error.to_string()));
            }
            let mut env = env;
            update!(env {
                state: EnvState::Destroyed,
                state_version += 1,
                slots: None,
                stopped_at: Some(laravel::now()),
            })
            .await?;
            Ok(Ok(()))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn container(service: &str, status: &str, text: &str) -> Container {
        Container {
            name: format!("anaya-r1-app_{service}_1"),
            status: status.into(),
            status_text: text.into(),
            labels: BTreeMap::from([
                ("io.podman.compose.project".to_owned(), "anaya-r1-app".to_owned()),
                ("com.docker.compose.service".to_owned(), service.to_owned()),
            ]),
            ..Default::default()
        }
    }

    #[test]
    fn health_waits_for_starting_and_fails_fast_on_bad_containers() {
        let app = container("app", "running", "Up 3 seconds");
        let db = container("mysql", "running", "Up 3 seconds (starting)");
        assert_eq!(judge(&[app.clone(), db]), None);
        assert_eq!(judge(&[]), None);
        let db = container("mysql", "running", "Up 9 seconds (healthy)");
        assert_eq!(judge(&[app.clone(), db]), Some(Ok(())));
        let sick = container("mysql", "running", "Up 9 seconds (unhealthy)");
        assert!(matches!(judge(&[app.clone(), sick]), Some(Err(bad)) if bad.len() == 1));
        let dead = container("app", "exited", "Exited (1)");
        assert!(matches!(judge(&[dead]), Some(Err(_))));
    }

    #[test]
    fn only_recipe_failures_are_repaired() {
        assert!(Stage::Build.repairable());
        assert!(Stage::Health.repairable());
        assert!(!Stage::Static.repairable());
        assert!(!Stage::Setup.repairable());
    }
}
