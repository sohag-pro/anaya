//! Settings > Runner: the runner host's health, every environment and container, recent runs and
//! the last reap; and the runner panel on a repository. Pages never SSH: they read the telemetry
//! snapshot and queue a probe when it is stale. Every action only queues a job.

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::{Repository, RunnerEnvironment, RunnerRun};
use crate::runner::jobs::{ProbeRunner, ReapRunner, RemoveOrphan};
use crate::runner::{self, RunnerError, reaper, telemetry};

const RUNS: u64 = 25;
const PANEL_RUNS: u64 = 5;

pub fn environment_json(env: &RunnerEnvironment, repository: Option<&Repository>) -> Value {
    let recipe = env.built_recipe();
    json!({
        "id": env.id,
        "repositoryId": env.repository_id,
        "repository": repository.map(Repository::full_name),
        "campaignId": env.campaign_id,
        "project": env.project,
        "state": env.state,
        "stateLabel": env.state.label(),
        "image": env.image,
        "source": recipe.as_ref().map(|recipe| recipe.source),
        "toolchain": recipe.as_ref().map(|recipe| &recipe.toolchain),
        "services": recipe.as_ref().map(|recipe| recipe.services.keys().cloned().collect::<Vec<_>>()).unwrap_or_default(),
        "slots": env.slot_map().keys().cloned().collect::<Vec<_>>(),
        "lastError": env.last_error,
        "repairAttempts": env.repair_attempts,
        "startedAt": env.started_at,
        "stoppedAt": env.stopped_at,
        "lastExecAt": env.last_exec_at,
    })
}

fn run_json(run: &RunnerRun) -> Value {
    json!({
        "id": run.id,
        "environmentId": run.environment_id,
        "repositoryId": run.repository_id,
        "slot": run.slot,
        "command": run.command,
        "purpose": run.purpose,
        "outcome": run.outcome,
        "exitCode": run.exit_code,
        "durationMs": run.duration_ms,
        "outputTail": run.output_tail,
        "error": run.error,
        "startedAt": run.created_at,
        "finishedAt": run.finished_at,
    })
}

/// The snapshot, queueing a fresh probe when it is missing or old.
async fn telemetry_json() -> laravel::Result<Value> {
    let snapshot = telemetry::snapshot().await?;
    if runner::enabled()
        && !snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.fresh(laravel::now().timestamp()))
    {
        let _ = ProbeRunner.dispatch().await?;
    }
    Ok(serde_json::to_value(snapshot)?)
}

/// `GET /settings/runner`.
pub async fn settings() -> laravel::Result<Page> {
    let config = runner::config();
    let telemetry = telemetry_json().await?;
    let repositories: std::collections::HashMap<u64, Repository> = Repository::query()
        .get()
        .await?
        .into_iter()
        .map(|repository| (repository.id, repository))
        .collect();
    let environments = RunnerEnvironment::query()
        .order_by(RunnerEnvironment::project)
        .get()
        .await?
        .iter()
        .map(|env| environment_json(env, repositories.get(&env.repository_id)))
        .collect::<Vec<_>>();
    let runs = RunnerRun::query()
        .order_by(RunnerRun::id.desc())
        .limit(RUNS)
        .get()
        .await?
        .iter()
        .map(|run| {
            let mut value = run_json(run);
            value["repository"] = json!(repositories.get(&run.repository_id).map(Repository::full_name));
            value
        })
        .collect::<Vec<_>>();
    Ok(inertia::render(
        "Settings/Runner",
        props! {
            setup => json!({
                "enabled": config.enabled,
                "configured": config.configured(),
                "missing": config.missing(),
                "host": config.host(),
                "user": config.user,
                "maxRunning": config.max_running,
                "idleStopMinutes": config.idle_stop_minutes,
            }),
            telemetry => telemetry,
            environments => environments,
            runs => runs,
            lastReap => reaper::last().await,
            settings => Value::Object(crate::settings::section("runner").await?),
        },
    ))
}

/// What a repository's page shows about its environment.
pub async fn panel(repository: &Repository) -> laravel::Result<Value> {
    let env = RunnerEnvironment::query()
        .filter(RunnerEnvironment::repository_id.eq(repository.id))
        .filter(RunnerEnvironment::campaign_id.is_null())
        .first()
        .await?;
    let runs = match &env {
        Some(env) => RunnerRun::query()
            .filter(RunnerRun::environment_id.eq(env.id))
            .order_by(RunnerRun::id.desc())
            .limit(PANEL_RUNS)
            .get()
            .await?
            .iter()
            .map(run_json)
            .collect(),
        None => Vec::new(),
    };
    Ok(json!({
        "enabled": runner::enabled(),
        "environment": env.as_ref().map(|env| environment_json(env, Some(repository))),
        "runs": runs,
    }))
}

fn answer(result: Result<(), RunnerError>, done: &str) -> Redirect {
    match result {
        Ok(()) => Redirect::back().with("status", done.to_owned()),
        Err(error) => Redirect::back().with("error", error.to_string()),
    }
}

/// `POST /settings/runner/probe`.
pub async fn probe() -> laravel::Result<Redirect> {
    if !runner::enabled() {
        return Ok(answer(Err(RunnerError::Disabled), ""));
    }
    let message = match ProbeRunner.dispatch().await? {
        Some(_) => "Checking the runner. This page updates in a moment.",
        None => "A check is already running.",
    };
    Ok(Redirect::back().with("status", message))
}

/// `POST /settings/runner/reap`.
pub async fn reap() -> laravel::Result<Redirect> {
    if !runner::enabled() {
        return Ok(answer(Err(RunnerError::Disabled), ""));
    }
    let message = match ReapRunner.dispatch().await? {
        Some(_) => "Reaping. The summary updates when it is done.",
        None => "A reap is already running.",
    };
    Ok(Redirect::back().with("status", message))
}

async fn environment(id: u64) -> laravel::Result<RunnerEnvironment> {
    match RunnerEnvironment::find(id).await? {
        Some(env) => Ok(env),
        None => laravel::abort!(404),
    }
}

/// `POST /runner/environments/{id}/arm`: builds again from the checkout.
pub async fn arm(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let env = environment(id).await?;
    let armed = runner::arm(&env, None).await?.map(|_| ());
    Ok(answer(armed, "Build queued."))
}

/// `POST /runner/environments/{id}/stop`.
pub async fn stop(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let env = environment(id).await?;
    Ok(answer(runner::stop(&env).await?, "Stop queued."))
}

/// `POST /runner/environments/{id}/restart`.
pub async fn restart(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let env = environment(id).await?;
    Ok(answer(runner::restart(&env).await?, "Restart queued."))
}

/// `POST /runner/environments/{id}/destroy`.
pub async fn destroy(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let env = environment(id).await?;
    Ok(answer(runner::destroy(&env).await?, "Destroy queued."))
}

/// `POST /repositories/{id}/runner`: makes the repository's environment and builds it.
pub async fn arm_repository(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let Some(repository) = Repository::find(id).await? else {
        laravel::abort!(404)
    };
    let env = runner::environment_for(None, &repository).await?;
    let armed = runner::arm(&env, None).await?.map(|_| ());
    Ok(answer(armed, "Build queued. It takes a few minutes the first time."))
}

/// `POST /settings/runner/orphans/{container}`: removes one orphan from the last snapshot.
pub async fn remove_orphan(Params(container): Params<String>) -> laravel::Result<Redirect> {
    if !runner::enabled() {
        return Ok(answer(Err(RunnerError::Disabled), ""));
    }
    let known = telemetry::snapshot().await?.is_some_and(|snapshot| {
        snapshot
            .containers
            .iter()
            .any(|row| row.id == container && row.orphan.is_some())
    });
    if !known {
        return Ok(Redirect::back().with("error", "That container isn't an orphan in the last check."));
    }
    let _ = (RemoveOrphan {
        container_id: container,
    })
    .dispatch()
    .await?;
    Ok(Redirect::back().with("status", "Removal queued."))
}
