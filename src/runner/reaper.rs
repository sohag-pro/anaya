//! The reaper, every ten minutes while the runner is on. Each step is caught on its own and the
//! summary is cached at [`LAST_REAP`].
//!
//! 1. Watch: a health check. Unreachable starts the outage clock; past the alert time the owner
//!    hears once per outage, and once more when the runner is back. While down nothing else runs.
//! 2. Teardown: environments whose repository is turned off, archived or disabled are destroyed
//!    after the grace time.
//! 3. Idle stop: a ready environment with no command for the idle time is stopped.
//! 4. Orphans: see [`orphans`](super::orphans). A known environment is stopped or destroyed
//!    through its own action; an unknown container is removed.
//! 5. Housekeeping: volume, network and dangling image prunes, and environment images no
//!    environment uses past the image time limit. Put off while a build or repair runs.
//! 6. Disk: the owner hears once a day when the runner's disk is past the alert level.

use std::collections::{HashMap, HashSet};

use laravel::cache;
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};

use super::engine::{Container, Engine};
use super::environments::{self, Action};
use super::orphans::{self, Orphan, OwnerState, Reason, Tracked, World};
use super::recipe::IMAGE_PREFIX;
use super::{alerts, config, engine};
use crate::models::{EnvState, Repository, RunnerEnvironment};

pub const LAST_REAP: &str = "runner.last_reap";
pub const DOWN_SINCE: &str = "runner.down_since";
pub const DOWN_ALERTED: &str = "runner.down_alerted";
pub const DISK_ALERTED: &str = "runner.disk_alerted";
/// Seconds each housekeeping call may take.
pub const HOUSEKEEPING_TIMEOUT: u64 = 90;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub at: Option<Timestamp>,
    pub reachable: bool,
    pub torn_down: Vec<String>,
    pub idle_stopped: Vec<String>,
    pub orphans: Vec<String>,
    pub images_removed: Vec<String>,
    pub housekeeping_deferred: bool,
    pub disk_pct: Option<u64>,
    pub errors: Vec<String>,
}

pub async fn last() -> Option<Summary> {
    cache::get::<Summary>(LAST_REAP).await.unwrap_or(None)
}

/// Whether a repository's environments are still wanted. Campaign scopes count as live until
/// Campaigns report their own state.
pub fn owner_state(repository: Option<&Repository>) -> OwnerState {
    match repository {
        None => OwnerState::Missing,
        Some(repository) if repository.enabled && !repository.archived && !repository.disabled => OwnerState::Live,
        Some(_) => OwnerState::Done,
    }
}

pub async fn environments_by_project() -> laravel::Result<HashMap<String, RunnerEnvironment>> {
    Ok(RunnerEnvironment::query()
        .get()
        .await?
        .into_iter()
        .map(|env| (env.project.clone(), env))
        .collect())
}

async fn owners(
    containers: &[Container],
    envs: &HashMap<String, RunnerEnvironment>,
) -> laravel::Result<HashMap<String, OwnerState>> {
    let repositories: HashMap<u64, Repository> = Repository::query()
        .get()
        .await?
        .into_iter()
        .map(|repository| (repository.id, repository))
        .collect();
    let mut owners = HashMap::new();
    let scopes = envs
        .values()
        .map(RunnerEnvironment::scope)
        .chain(containers.iter().filter_map(orphans::label_scope));
    for scope in scopes {
        let state = match scope.split_at(1) {
            ("c", _) => OwnerState::Live,
            ("r", id) => owner_state(id.parse().ok().and_then(|id: u64| repositories.get(&id))),
            _ => OwnerState::Missing,
        };
        owners.insert(scope, state);
    }
    Ok(owners)
}

/// The orphans among `containers`, judged against the database now.
pub async fn find_orphans(containers: &[Container]) -> laravel::Result<Vec<Orphan>> {
    let envs = environments_by_project().await?;
    let owners = owners(containers, &envs).await?;
    let tracked: HashMap<String, Tracked> = envs
        .iter()
        .map(|(project, env)| (project.clone(), Tracked::from(env)))
        .collect();
    let world = World {
        environments: &tracked,
        owners: &owners,
        live_sessions: &HashSet::new(),
        now: laravel::now().timestamp(),
        ttl_hours: config().orphan_ttl_hours,
    };
    Ok(orphans::scan(containers, &world))
}

pub async fn reap() -> laravel::Result<Summary> {
    let mut summary = Summary {
        at: Some(laravel::now().timestamp()),
        ..Summary::default()
    };
    if !super::enabled() {
        summary.errors.push("The runner is off.".into());
        return Ok(summary);
    }
    let engine = engine().await?;
    summary.reachable = watch(&*engine).await?;
    if summary.reachable {
        if let Err(error) = teardown(&mut summary).await {
            summary.errors.push(format!("teardown: {error}"));
        }
        if let Err(error) = idle_stop(&mut summary).await {
            summary.errors.push(format!("idle stop: {error}"));
        }
        if let Err(error) = kill_orphans(&*engine, &mut summary).await {
            summary.errors.push(format!("orphans: {error}"));
        }
        if let Err(error) = housekeeping(&*engine, &mut summary).await {
            summary.errors.push(format!("housekeeping: {error}"));
        }
        if let Err(error) = disk(&*engine, &mut summary).await {
            summary.errors.push(format!("disk: {error}"));
        }
    }
    cache::put(LAST_REAP, &summary, 7.days()).await?;
    crate::live::touch(&["runner"]).await;
    Ok(summary)
}

/// Returns whether the runner answered, sending the down and back alerts.
async fn watch(engine: &dyn Engine) -> laravel::Result<bool> {
    let health = engine.health().await;
    let now = laravel::now().timestamp();
    if health.reachable {
        if cache::has(DOWN_ALERTED).await? {
            alerts::runner_back().await;
        }
        cache::forget(DOWN_SINCE).await?;
        cache::forget(DOWN_ALERTED).await?;
        return Ok(true);
    }
    let since = match cache::get::<Timestamp>(DOWN_SINCE).await? {
        Some(since) => since,
        None => {
            cache::put(DOWN_SINCE, now, 30.days()).await?;
            now
        }
    };
    let minutes = (now.as_second() - since.as_second()) / 60;
    if minutes >= config().down_alert_minutes && !cache::has(DOWN_ALERTED).await? {
        cache::put(DOWN_ALERTED, true, 30.days()).await?;
        alerts::runner_down(minutes).await;
    }
    Ok(false)
}

async fn act(summary: &mut Summary, env: &RunnerEnvironment, action: Action) -> laravel::Result<bool> {
    match environments::act(env.id, action).await? {
        Ok(()) => Ok(true),
        Err(why) => {
            summary.errors.push(format!("{}: {why}", env.project));
            Ok(false)
        }
    }
}

async fn teardown(summary: &mut Summary) -> laravel::Result<()> {
    let grace = laravel::now().timestamp() - config().teardown_grace_minutes.max(0).minutes();
    let envs = RunnerEnvironment::query()
        .filter(RunnerEnvironment::state.is_in([EnvState::None, EnvState::Ready, EnvState::Stopped, EnvState::Failed]))
        .filter(RunnerEnvironment::campaign_id.is_null())
        .get()
        .await?;
    for env in envs {
        let repository = Repository::find(env.repository_id).await?;
        let done = owner_state(repository.as_ref()) != OwnerState::Live;
        let settled = repository.is_some_and(|repository| repository.updated_at < grace);
        if done && settled && act(summary, &env, Action::Destroy).await? {
            summary.torn_down.push(env.project.clone());
        }
    }
    Ok(())
}

async fn idle_stop(summary: &mut Summary) -> laravel::Result<()> {
    let cutoff = laravel::now().timestamp() - config().idle_stop_minutes.max(1).minutes();
    let envs = RunnerEnvironment::query()
        .filter(RunnerEnvironment::state.eq(EnvState::Ready))
        .get()
        .await?;
    for env in envs {
        let used = env.last_exec_at.or(env.started_at).unwrap_or(env.updated_at);
        if used < cutoff && act(summary, &env, Action::Stop).await? {
            summary.idle_stopped.push(env.project.clone());
        }
    }
    Ok(())
}

async fn kill_orphans(engine: &dyn Engine, summary: &mut Summary) -> laravel::Result<()> {
    let containers = match engine.list().await {
        Ok(containers) => containers,
        Err(error) => {
            summary.errors.push(format!("orphans: {error}"));
            return Ok(());
        }
    };
    let found = find_orphans(&containers).await?;
    let mut handled = HashSet::new();
    for orphan in found {
        let removed = match orphan.environment_id {
            Some(id) => {
                if !handled.insert(id) {
                    continue;
                }
                let Some(env) = RunnerEnvironment::find(id).await? else {
                    continue;
                };
                let action = if orphan.reason == Reason::IdleTtl {
                    Action::Stop
                } else {
                    Action::Destroy
                };
                act(summary, &env, action).await?
            }
            None => remove_container(engine, &orphan.container, summary).await,
        };
        if removed {
            summary
                .orphans
                .push(format!("{} ({})", orphan.container.name, orphan.reason.label()));
        }
    }
    Ok(())
}

async fn remove_container(engine: &dyn Engine, container: &Container, summary: &mut Summary) -> bool {
    match engine.remove(&container.id).await {
        Ok(()) => true,
        Err(error) => {
            summary.errors.push(format!("{}: {error}", container.name));
            false
        }
    }
}

/// Removes one container when a fresh scan still calls it an orphan with no environment.
pub async fn remove_orphan(container_id: &str) -> laravel::Result<Result<(), String>> {
    let engine = engine().await?;
    let containers = match engine.list().await {
        Ok(containers) => containers,
        Err(error) => return Ok(Err(error.to_string())),
    };
    let orphan = find_orphans(&containers)
        .await?
        .into_iter()
        .find(|orphan| orphan.container.id == container_id);
    match orphan {
        None => Ok(Err("It is no longer an orphan.".into())),
        Some(orphan) => match orphan.environment_id {
            Some(id) => {
                let action = if orphan.reason == Reason::IdleTtl {
                    Action::Stop
                } else {
                    Action::Destroy
                };
                environments::act(id, action).await
            }
            None => Ok(engine.remove(container_id).await.map_err(|error| error.to_string())),
        },
    }
}

async fn housekeeping(engine: &dyn Engine, summary: &mut Summary) -> laravel::Result<()> {
    let busy = RunnerEnvironment::query()
        .filter(RunnerEnvironment::state.is_in([EnvState::Queued, EnvState::Provisioning, EnvState::Repairing]))
        .count()
        .await?;
    if busy > 0 {
        summary.housekeeping_deferred = true;
        return Ok(());
    }
    for (step, result) in [
        ("volumes", engine.prune_volumes(HOUSEKEEPING_TIMEOUT).await),
        ("networks", engine.prune_networks(HOUSEKEEPING_TIMEOUT).await),
        ("images", engine.prune_images(HOUSEKEEPING_TIMEOUT).await),
    ] {
        if let Err(error) = result {
            summary.errors.push(format!("prune {step}: {error}"));
        }
    }
    let in_use: HashSet<String> = RunnerEnvironment::query()
        .filter(RunnerEnvironment::state.ne(EnvState::Destroyed))
        .get()
        .await?
        .into_iter()
        .filter_map(|env| env.image)
        .collect();
    let cutoff = laravel::now().timestamp() - (config().image_ttl_days.max(1) * 24).hours();
    let images = match engine.images(HOUSEKEEPING_TIMEOUT).await {
        Ok(images) => images,
        Err(error) => {
            summary.errors.push(format!("images: {error}"));
            return Ok(());
        }
    };
    for image in images {
        let Some(tag) = image.tags.iter().find(|tag| tag.starts_with(IMAGE_PREFIX)) else {
            continue;
        };
        let stale = image.containers == 0
            && image.created_at.is_some_and(|created| created < cutoff)
            && !image.tags.iter().any(|tag| in_use.contains(tag));
        if !stale {
            continue;
        }
        match engine.remove_image(tag, HOUSEKEEPING_TIMEOUT).await {
            Ok(()) => summary.images_removed.push(tag.clone()),
            Err(error) => summary.errors.push(format!("{tag}: {error}")),
        }
    }
    Ok(())
}

async fn disk(engine: &dyn Engine, summary: &mut Summary) -> laravel::Result<()> {
    let disk = match engine.disk_usage().await {
        Ok(disk) => disk,
        Err(error) => {
            summary.errors.push(format!("disk: {error}"));
            return Ok(());
        }
    };
    summary.disk_pct = Some(disk.pct);
    if disk.pct >= config().disk_alert_pct && !cache::has(DISK_ALERTED).await? {
        cache::put(DISK_ALERTED, true, 1.days()).await?;
        alerts::disk_full(disk.pct).await;
    }
    Ok(())
}
