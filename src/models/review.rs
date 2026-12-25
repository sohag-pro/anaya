use laravel::db::Json;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::reviews::context::Context;
use crate::reviews::findings::{Confidence, Severity};

/// Where a review is. Every move is a conditional update, so two workers or a click racing a job
/// never both win.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ReviewStatus {
    Queued,
    /// Reading the pull request from GitHub.
    Fetching,
    /// Waiting for the owner to approve the spend.
    AwaitingApproval,
    /// Waiting for Claude's plan window to free up before triage.
    Waiting,
    Triaging,
    /// The specialists are running.
    Reviewing,
    /// Merging findings and writing the summary.
    Summarizing,
    /// Done, waiting for the owner to post it.
    Ready,
    Posting,
    Posted,
    Failed,
    Aborted,
    Discarded,
}

impl ReviewStatus {
    pub const ALL: [ReviewStatus; 13] = [
        ReviewStatus::Queued,
        ReviewStatus::Fetching,
        ReviewStatus::AwaitingApproval,
        ReviewStatus::Waiting,
        ReviewStatus::Triaging,
        ReviewStatus::Reviewing,
        ReviewStatus::Summarizing,
        ReviewStatus::Ready,
        ReviewStatus::Posting,
        ReviewStatus::Posted,
        ReviewStatus::Failed,
        ReviewStatus::Aborted,
        ReviewStatus::Discarded,
    ];

    /// Still moving on its own.
    pub const ACTIVE: &'static [ReviewStatus] = &[
        ReviewStatus::Queued,
        ReviewStatus::Fetching,
        ReviewStatus::Waiting,
        ReviewStatus::Triaging,
        ReviewStatus::Reviewing,
        ReviewStatus::Summarizing,
        ReviewStatus::Posting,
    ];

    /// Waiting on the owner.
    pub const NEEDS_YOU: &'static [ReviewStatus] = &[ReviewStatus::AwaitingApproval, ReviewStatus::Ready];

    /// May be stopped by the owner.
    pub const ABORTABLE: &'static [ReviewStatus] = &[
        ReviewStatus::Queued,
        ReviewStatus::Fetching,
        ReviewStatus::AwaitingApproval,
        ReviewStatus::Waiting,
        ReviewStatus::Triaging,
        ReviewStatus::Reviewing,
    ];

    /// May be thrown away.
    pub const DISCARDABLE: &'static [ReviewStatus] = &[
        ReviewStatus::AwaitingApproval,
        ReviewStatus::Ready,
        ReviewStatus::Failed,
        ReviewStatus::Aborted,
    ];

    pub fn key(self) -> &'static str {
        match self {
            ReviewStatus::Queued => "queued",
            ReviewStatus::Fetching => "fetching",
            ReviewStatus::AwaitingApproval => "awaiting_approval",
            ReviewStatus::Waiting => "waiting",
            ReviewStatus::Triaging => "triaging",
            ReviewStatus::Reviewing => "reviewing",
            ReviewStatus::Summarizing => "summarizing",
            ReviewStatus::Ready => "ready",
            ReviewStatus::Posting => "posting",
            ReviewStatus::Posted => "posted",
            ReviewStatus::Failed => "failed",
            ReviewStatus::Aborted => "aborted",
            ReviewStatus::Discarded => "discarded",
        }
    }
}

/// One status change, kept on the review.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stage {
    pub status: ReviewStatus,
    pub at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// What triage decided.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Triage {
    pub summary: String,
    pub selected: Vec<String>,
    #[serde(default)]
    pub reasons: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub confidence: Option<String>,
    /// Triage failed or was off, so every enabled specialist ran.
    #[serde(default)]
    pub fallback: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ReviewSource {
    Manual,
    Auto,
}

#[model]
pub struct Review {
    pub id: u64,
    pub repository_id: Option<u64>,
    pub user_id: Option<u64>,
    pub repo: String,
    pub number: i32,
    pub url: String,
    #[default]
    pub title: String,
    pub author: Option<String>,
    #[default]
    pub base_ref: String,
    #[default]
    pub head_ref: String,
    pub head_sha: Option<String>,
    #[default]
    pub additions: i32,
    #[default]
    pub deletions: i32,
    #[default]
    pub changed_files: i32,
    pub status: ReviewStatus,
    pub source: ReviewSource,
    #[serde(skip)]
    pub context: Option<Json<Context>>,
    pub triage: Option<Json<Triage>>,
    pub summary: Option<String>,
    pub error: Option<String>,
    pub timeline: Option<Json<Vec<Stage>>>,
    pub posted_review_id: Option<i64>,
    pub posted_url: Option<String>,
    pub approved_at: Option<Timestamp>,
    pub posted_at: Option<Timestamp>,
    pub held_until: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Review {
    pub fn reference(&self) -> String {
        format!("review:{}", self.id)
    }

    pub fn label(&self) -> String {
        format!("{}#{}", self.repo, self.number)
    }
}

/// Which agent a run is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    Triage,
    Specialist,
    Summary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ReviewRunStatus {
    Queued,
    Running,
    /// Waiting for Claude's plan window to free up.
    Held,
    Succeeded,
    /// Some shards failed.
    Partial,
    Failed,
    /// Triage didn't pick it.
    Skipped,
    Aborted,
}

impl ReviewRunStatus {
    /// Finished, one way or another.
    pub const DONE: &'static [ReviewRunStatus] = &[
        ReviewRunStatus::Succeeded,
        ReviewRunStatus::Partial,
        ReviewRunStatus::Failed,
        ReviewRunStatus::Skipped,
        ReviewRunStatus::Aborted,
    ];

    pub fn is_done(self) -> bool {
        Self::DONE.contains(&self)
    }
}

#[model]
pub struct ReviewRun {
    pub id: u64,
    pub review_id: u64,
    pub specialist: String,
    pub kind: AgentKind,
    pub status: ReviewRunStatus,
    pub model: Option<String>,
    pub prompt_version_id: Option<u64>,
    #[default]
    pub shard_count: i32,
    #[default]
    pub shards_done: i32,
    #[default]
    pub shards_failed: i32,
    #[default]
    pub attempts: i32,
    #[default]
    pub input_tokens: i64,
    #[default]
    pub output_tokens: i64,
    #[default]
    pub cache_read_tokens: i64,
    #[default]
    pub cost_usd: f64,
    #[default]
    pub finding_count: i32,
    pub error: Option<String>,
    #[serde(skip)]
    pub raw_response: Option<String>,
    pub started_at: Option<Timestamp>,
    pub finished_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ReviewFinding {
    pub id: u64,
    pub review_id: u64,
    pub specialists: Json<Vec<String>>,
    pub severity: Severity,
    pub file: String,
    pub line_start: Option<i32>,
    pub line_end: Option<i32>,
    pub title: String,
    pub message: String,
    pub confidence: Confidence,
    pub dedup_hash: String,
    #[default]
    pub included: bool,
    #[default]
    pub nogo: bool,
    #[default]
    pub touched: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// One agent a review can use.
#[model]
pub struct Specialist {
    pub id: u64,
    pub key: String,
    pub name: String,
    pub description: String,
    pub kind: AgentKind,
    pub default_model: String,
    pub model_override: Option<String>,
    pub whole_pr: bool,
    pub always_run: bool,
    pub enabled: bool,
    #[default]
    pub position: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Specialist {
    /// The model it runs on: the owner's override, else the default.
    pub fn model_key(&self) -> &str {
        self.model_override.as_deref().unwrap_or(&self.default_model)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PromptSource {
    /// The prompt Anaya ships with.
    Shipped,
    /// Written on the Prompts screen.
    Manual,
}

#[model]
pub struct PromptVersion {
    pub id: u64,
    pub specialist_id: u64,
    pub version: i32,
    pub body: String,
    pub active: bool,
    pub source: PromptSource,
    pub notes: Option<String>,
    pub activated_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct PromptEvent {
    pub id: u64,
    pub specialist_id: u64,
    pub prompt_version_id: Option<u64>,
    pub event: String,
    pub detail: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
