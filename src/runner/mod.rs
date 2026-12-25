//! The Runner: repository build environments on a separate host, run with rootful Podman over SSH.
//!
//! Every repository Anaya works on gets a build environment there: a compose project with an
//! `app` container and the services its tests need, built from the repository's `.anaya/`
//! recipe (committed, or generated from its stack). Commands from Anaya never run on the app's
//! own host: the workspace is synced up, the argv runs in `app`, and the changes are synced back.
//!
//! # Public API
//!
//! Campaigns, Reviews and the repository screen use only these:
//!
//! - [`environment_for`] finds or makes the environment row for a repository and, for a
//!   campaign, that campaign. It never talks to the runner.
//! - [`arm`] queues a build. It returns at once; the build runs in a job, waits its turn when
//!   [`RUNNER_MAX_RUNNING`](crate::config::runner::Runner::max_running) environments are already
//!   up, and repairs the recipe up to three times with Claude when the build or health check fails.
//! - [`acquire`] gets an environment ready for commands: a ready one as is, a stopped one started
//!   again. A build in flight is [`RunnerError::Busy`]; an environment never built, destroyed or
//!   failed is [`RunnerError::NotReady`], and the caller arms it.
//! - [`run`] syncs a local folder into a workspace slot, runs the argv in `app` and syncs the slot
//!   back down when the environment stayed ready throughout. Each call is recorded as a
//!   [`RunnerRun`](crate::models::RunnerRun). A failing command is an `Ok` with its exit code; an
//!   `Err` means the runner itself failed.
//! - [`release`] marks the environment used now, so the idle stop counts from the last command.
//! - [`stop`], [`destroy`] and [`restart`] queue those actions on the environment.
//!
//! ```ignore
//! let env = runner::environment_for(None, &repository).await?;
//! let env = runner::acquire(&env).await?;
//! let outcome = runner::run(&env, &runner::Command::new("main", checkout, ["php", "artisan", "test"])).await?;
//! runner::release(&env).await?;
//! ```
//!
//! # Off by default
//!
//! With `RUNNER_ENABLED` off, or no host and key set, nothing is sent to the runner and every
//! action is refused with [`RunnerError::Disabled`]. Web requests never SSH: the Settings screen
//! reads a telemetry snapshot a queued probe refreshes.

pub mod alerts;
pub mod anaya_override;
pub mod engine;
pub mod environments;
pub mod executor;
pub mod fake;
pub mod generator;
pub mod jobs;
pub mod orphans;
pub mod reaper;
pub mod recipe;
pub mod repair;
pub mod ssh;
pub mod telemetry;
pub mod toolchain;
pub mod validator;

pub use engine::{Engine, EngineError, EngineResult, ExecResult};
pub use environments::{acquire, arm, destroy, environment_for, release, restart, stop};
pub use executor::{Command, run, run_output};

use crate::config::runner::Runner;
use crate::models::{EnvState, RunnerEnvironment};

/// Where recipes live on the runner, one folder per compose project.
pub const RECIPE_ROOT: &str = "/srv/runner/env";
/// Where workspaces live on the runner: `{scope}/{repo key}/{slot}`.
pub const WORK_ROOT: &str = "/srv/runner/work";
/// Where the engineer agent kit lives on the runner, one folder per pinned CLI version.
pub const AGENT_ROOT: &str = "/srv/runner/agent";
/// Where a session copies the kit into an environment's `app` container, fresh each time.
pub const AGENT_IN_CONTAINER: &str = "/anaya-agent";
/// The service every command runs in.
pub const APP_SERVICE: &str = "app";
/// The slot a repository's own checkout is synced into.
pub const MAIN_SLOT: &str = "main";
/// The topics a runner write touches.
pub const TOPICS: &[&str] = &["runner", "repositories"];

/// Why the Runner refused or failed. Every message is safe to show the owner.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RunnerError {
    #[error("The runner is off. Set RUNNER_ENABLED, RUNNER_HOST and RUNNER_KEY on the server.")]
    Disabled,
    #[error("The runner can't be reached: {0}")]
    Unreachable(String),
    #[error("The runner timed out: {0}")]
    TimedOut(String),
    /// Carries the environment's state.
    #[error("The environment isn't ready: {}.", .0.label().to_lowercase())]
    NotReady(EnvState),
    #[error("The environment is busy with another step. Try again shortly.")]
    Busy,
    #[error("The recipe was refused: {0}")]
    InvalidRecipe(String),
    #[error("{0}")]
    Fault(String),
}

impl From<EngineError> for RunnerError {
    fn from(error: EngineError) -> Self {
        match error {
            EngineError::Unreachable(why) => Self::Unreachable(why),
            EngineError::TimedOut(why) => Self::TimedOut(why),
            EngineError::Failed(why) | EngineError::Refused(why) => Self::Fault(why),
        }
    }
}

pub fn config() -> Runner {
    laravel::config().section::<Runner>().clone()
}

/// Whether the runner may be used: on, with a host and a key.
pub fn enabled() -> bool {
    let config = config();
    config.enabled && config.configured()
}

pub fn ensure_enabled() -> Result<(), RunnerError> {
    if enabled() { Ok(()) } else { Err(RunnerError::Disabled) }
}

/// The engine the app is bound to: Podman over SSH, or a fake in tests.
pub async fn engine() -> laravel::Result<laravel::container::Inject<dyn Engine>> {
    laravel::resolve::<dyn Engine>().await
}

/// The runner folder of the agent kit for one CLI version.
pub fn agent_dir(version: &str) -> String {
    format!("{AGENT_ROOT}/claude-{version}")
}

pub fn recipe_dir(project: &str) -> String {
    format!("{RECIPE_ROOT}/{project}")
}

/// The folder mounted at `/work` in every container of the environment.
pub fn work_root(env: &RunnerEnvironment) -> String {
    format!("{WORK_ROOT}/{}/{}", env.scope(), env.repo_key)
}

pub fn slot_dir(env: &RunnerEnvironment, slot: &str) -> String {
    format!("{}/{slot}", work_root(env))
}

/// The compose project and network name.
pub fn project_name(scope: &str, repo_key: &str) -> String {
    format!("anaya-{scope}-{repo_key}")
}

/// A slot name is a folder name on the runner: lowercase letters, digits and dashes.
pub fn valid_slot(slot: &str) -> bool {
    !slot.is_empty()
        && slot.len() <= 40
        && slot
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !slot.starts_with('-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_names_are_plain_folders() {
        assert!(valid_slot("main"));
        assert!(valid_slot("lane-2"));
        assert!(!valid_slot(""));
        assert!(!valid_slot("../etc"));
        assert!(!valid_slot("-x"));
        assert!(!valid_slot("Main"));
    }

    #[test]
    fn engine_failures_map_to_runner_errors() {
        assert_eq!(
            RunnerError::from(EngineError::Unreachable("no route".into())),
            RunnerError::Unreachable("no route".into())
        );
        assert_eq!(
            RunnerError::NotReady(EnvState::Failed).to_string(),
            "The environment isn't ready: failed."
        );
        assert_eq!(project_name("r7", "example-app"), "anaya-r7-example-app");
    }
}
