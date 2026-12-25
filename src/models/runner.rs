use std::collections::BTreeMap;

use laravel::db::Json;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::runner::recipe::Recipe;

/// Where an environment is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum EnvState {
    /// Never brought up.
    None,
    /// Waiting for a free slot on the runner.
    Queued,
    /// Being built and started.
    Provisioning,
    Ready,
    /// A repair of its recipe is in flight.
    Repairing,
    /// Containers stopped, volumes kept. Starts again on its next command.
    Stopped,
    /// Containers, volumes and workspace gone.
    Destroyed,
    /// Waits for the owner to retry.
    Failed,
}

impl EnvState {
    /// Up and taking commands, or about to be again.
    pub fn is_up(self) -> bool {
        matches!(self, Self::Ready | Self::Repairing)
    }

    /// Counted against the runner's limit of environments up at once.
    pub fn is_active(self) -> bool {
        matches!(self, Self::Provisioning | Self::Ready | Self::Repairing)
    }

    /// A build or a repair is in flight: the reaper never touches its containers.
    pub fn is_hands_off(self) -> bool {
        matches!(self, Self::Queued | Self::Provisioning | Self::Repairing)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "Not built",
            Self::Queued => "Waiting for a slot",
            Self::Provisioning => "Building",
            Self::Ready => "Ready",
            Self::Repairing => "Repairing",
            Self::Stopped => "Stopped",
            Self::Destroyed => "Destroyed",
            Self::Failed => "Failed",
        }
    }
}

/// Where a recipe came from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RecipeSource {
    /// The `.anaya/` committed in the repository.
    Base,
    /// Made from the checkout's stack.
    #[default]
    Generated,
    /// Rewritten by a repair. Kept for this environment and never read again from the repository.
    Repaired,
}

/// How a command on the runner ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RunOutcome {
    /// Still running.
    Running,
    /// Exit code 0.
    Passed,
    /// A non-zero exit code.
    Failed,
    /// The runner failed before the command could finish, such as an unreachable host.
    Error,
}

/// One repository's build environment on the runner: a compose project with an `app` container
/// and its services, built from the repository's `.anaya/` recipe.
#[model(table = "runner_environments")]
pub struct RunnerEnvironment {
    pub id: u64,
    pub repository_id: u64,
    /// The campaign that owns it. None for an environment the owner armed by hand.
    pub campaign_id: Option<u64>,
    /// The repository's slug in the project name and workspace path, such as `example-app`.
    pub repo_key: String,
    /// The compose project and network name: `anaya-{scope}-{key}`.
    pub project: String,
    pub state: EnvState,
    pub env_hash: Option<String>,
    /// The recipe it was built from.
    pub recipe: Option<Json<Recipe>>,
    /// The recipe before the last swap, kept so a failed swap can go back.
    pub previous_recipe: Option<Json<Recipe>>,
    pub image: Option<String>,
    /// Workspace slots synced to the runner: slot name and its runner folder.
    pub slots: Option<Json<BTreeMap<String, String>>>,
    /// The local folder synced into the `main` slot when it is built.
    pub checkout: Option<String>,
    pub last_error: Option<String>,
    #[default]
    pub repair_attempts: i32,
    /// Bumped on every state change. Writes compare it so two workers never both win.
    #[default]
    pub state_version: i64,
    pub started_at: Option<Timestamp>,
    pub stopped_at: Option<Timestamp>,
    pub last_exec_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl RunnerEnvironment {
    /// `c{campaign}` for a campaign's environment, else `r{repository}`.
    pub fn scope(&self) -> String {
        scope(self.campaign_id, self.repository_id)
    }

    pub fn built_recipe(&self) -> Option<Recipe> {
        self.recipe.as_ref().map(|recipe| recipe.0.clone())
    }

    pub fn slot_map(&self) -> BTreeMap<String, String> {
        self.slots.as_ref().map(|slots| slots.0.clone()).unwrap_or_default()
    }

    pub fn is_usable(&self) -> bool {
        self.state == EnvState::Ready
    }
}

pub fn scope(campaign_id: Option<u64>, repository_id: u64) -> String {
    match campaign_id {
        Some(campaign) => format!("c{campaign}"),
        None => format!("r{repository_id}"),
    }
}

/// The repository slug used in names: lowercase letters, digits and dashes, at most 40 long.
pub fn repo_key(name: &str) -> String {
    let mut slug = String::new();
    let mut dash = false;
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
            dash = false;
        } else if !dash && !slug.is_empty() {
            slug.push('-');
            dash = true;
        }
    }
    let slug: String = slug.trim_end_matches('-').chars().take(40).collect();
    let slug = slug.trim_end_matches('-').to_owned();
    if slug.is_empty() { "main".to_owned() } else { slug }
}

/// One command run on the runner, for the Settings screen and the repository's panel.
#[model(table = "runner_runs")]
pub struct RunnerRun {
    pub id: u64,
    pub environment_id: u64,
    pub repository_id: u64,
    pub slot: String,
    /// The argv, joined for reading.
    pub command: String,
    /// Who asked, such as `manual` or `campaign:12`.
    pub purpose: String,
    pub outcome: RunOutcome,
    pub exit_code: Option<i32>,
    pub duration_ms: Option<i64>,
    /// The last lines of the output.
    pub output_tail: Option<String>,
    pub error: Option<String>,
    pub finished_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_name_safe_and_short() {
        assert_eq!(repo_key("Example-App"), "example-app");
        assert_eq!(repo_key("my_repo.js"), "my-repo-js");
        assert_eq!(repo_key("..."), "main");
        assert_eq!(repo_key(&"a".repeat(60)).len(), 40);
    }

    #[test]
    fn scopes_name_the_owner() {
        assert_eq!(scope(Some(22), 7), "c22");
        assert_eq!(scope(None, 7), "r7");
    }
}
