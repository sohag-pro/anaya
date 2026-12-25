use laravel::db::Json;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Where a campaign is. Every move is a compare-and-set on the status, so a click racing a job
/// never both win.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CampaignStatus {
    /// A proposal: nothing is spent until the owner engages it.
    AwaitingApproval,
    /// Engaged, waiting for the PM to start.
    Intake,
    /// The PM reads the issue and asks the owner what it needs.
    Interviewing,
    /// The lead reviews the PM's plan.
    PlanReview,
    /// The PM rewrites the plan after the lead's review.
    Refining,
    /// The plan waits for the owner's go.
    AwaitingPlanApproval,
    /// Engineers build the tasks.
    Running,
    /// Every task merged; the umbrella pull request is being opened.
    Merging,
    /// Reviews reads the whole umbrella pull request.
    BranchReview,
    /// The umbrella pull request waits for the owner.
    ReadyForReview,
    Paused,
    Completed,
    Aborted,
    Failed,
    /// The umbrella pull request was closed without merging.
    Closed,
    /// There was nothing to change.
    NoChanges,
    /// A newer campaign took over the issue.
    Superseded,
}

impl CampaignStatus {
    pub const ALL: [CampaignStatus; 17] = [
        CampaignStatus::AwaitingApproval,
        CampaignStatus::Intake,
        CampaignStatus::Interviewing,
        CampaignStatus::PlanReview,
        CampaignStatus::Refining,
        CampaignStatus::AwaitingPlanApproval,
        CampaignStatus::Running,
        CampaignStatus::Merging,
        CampaignStatus::BranchReview,
        CampaignStatus::ReadyForReview,
        CampaignStatus::Paused,
        CampaignStatus::Completed,
        CampaignStatus::Aborted,
        CampaignStatus::Failed,
        CampaignStatus::Closed,
        CampaignStatus::NoChanges,
        CampaignStatus::Superseded,
    ];

    pub const OPEN: &'static [CampaignStatus] = &[
        CampaignStatus::AwaitingApproval,
        CampaignStatus::Intake,
        CampaignStatus::Interviewing,
        CampaignStatus::PlanReview,
        CampaignStatus::Refining,
        CampaignStatus::AwaitingPlanApproval,
        CampaignStatus::Running,
        CampaignStatus::Merging,
        CampaignStatus::BranchReview,
        CampaignStatus::ReadyForReview,
        CampaignStatus::Paused,
    ];

    pub const PLANNING: &'static [CampaignStatus] = &[
        CampaignStatus::Intake,
        CampaignStatus::Interviewing,
        CampaignStatus::PlanReview,
        CampaignStatus::Refining,
    ];

    /// May be paused, and resumed back to where it was.
    pub const HOLDABLE: &'static [CampaignStatus] = &[
        CampaignStatus::Intake,
        CampaignStatus::Interviewing,
        CampaignStatus::PlanReview,
        CampaignStatus::Refining,
        CampaignStatus::AwaitingPlanApproval,
        CampaignStatus::Running,
        CampaignStatus::BranchReview,
    ];

    /// Engaged and not yet finished: work Anaya does on its own.
    pub const ENGAGED: &'static [CampaignStatus] = &[
        CampaignStatus::Intake,
        CampaignStatus::Interviewing,
        CampaignStatus::PlanReview,
        CampaignStatus::Refining,
        CampaignStatus::AwaitingPlanApproval,
        CampaignStatus::Running,
        CampaignStatus::Merging,
        CampaignStatus::BranchReview,
        CampaignStatus::ReadyForReview,
        CampaignStatus::Paused,
    ];

    pub fn is_open(self) -> bool {
        Self::OPEN.contains(&self)
    }

    pub fn is_terminal(self) -> bool {
        !self.is_open()
    }

    pub fn key(self) -> &'static str {
        match self {
            CampaignStatus::AwaitingApproval => "awaiting_approval",
            CampaignStatus::Intake => "intake",
            CampaignStatus::Interviewing => "interviewing",
            CampaignStatus::PlanReview => "plan_review",
            CampaignStatus::Refining => "refining",
            CampaignStatus::AwaitingPlanApproval => "awaiting_plan_approval",
            CampaignStatus::Running => "running",
            CampaignStatus::Merging => "merging",
            CampaignStatus::BranchReview => "branch_review",
            CampaignStatus::ReadyForReview => "ready_for_review",
            CampaignStatus::Paused => "paused",
            CampaignStatus::Completed => "completed",
            CampaignStatus::Aborted => "aborted",
            CampaignStatus::Failed => "failed",
            CampaignStatus::Closed => "closed",
            CampaignStatus::NoChanges => "no_changes",
            CampaignStatus::Superseded => "superseded",
        }
    }

    pub fn parse(key: &str) -> Option<CampaignStatus> {
        Self::ALL.into_iter().find(|status| status.key() == key)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CampaignSource {
    Owner,
    IssueWatch,
}

/// One task as the PM planned it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlannedTask {
    pub title: String,
    #[serde(default)]
    pub kind: TaskKind,
    #[serde(default)]
    pub stack: String,
    pub what: String,
    pub why: String,
    pub how: String,
    #[serde(default)]
    pub scope: Vec<String>,
    /// Numbers of earlier tasks, counted from 1.
    #[serde(default)]
    pub depends_on: Vec<u32>,
}

/// The PM's plan, as the owner approves it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub summary: String,
    pub tasks: Vec<PlannedTask>,
    /// What the owner decided in the interview, kept for re-engaging.
    #[serde(default)]
    pub decisions: Vec<String>,
    /// The lead's notes from the last review.
    #[serde(default)]
    pub notes: Vec<String>,
}

#[model]
pub struct Campaign {
    pub id: u64,
    pub repository_id: u64,
    pub user_id: Option<u64>,
    pub source: CampaignSource,
    pub issue_url: String,
    pub issue_number: i32,
    #[default]
    pub issue_title: String,
    pub issue_body: Option<String>,
    pub issue_labels: Option<Json<Vec<String>>>,
    pub base_branch: String,
    pub feature_branch: String,
    pub status: CampaignStatus,
    pub paused_from: Option<CampaignStatus>,
    #[default]
    pub calls_cap: i32,
    #[default]
    pub calls_used: i32,
    #[default]
    pub forecast_usd: f64,
    pub plan: Option<Json<Plan>>,
    #[default]
    pub interview_round: i32,
    #[default]
    pub plan_review_round: i32,
    pub umbrella_pr_url: Option<String>,
    pub umbrella_pr_number: Option<i32>,
    pub review_id: Option<u64>,
    #[default]
    pub feedback_rounds: i32,
    pub feedback_checked_at: Option<Timestamp>,
    pub last_error: Option<String>,
    pub reengaged_from_id: Option<u64>,
    pub reengaged_as_id: Option<u64>,
    pub limit_until: Option<Timestamp>,
    #[default]
    pub overrun_noticed: bool,
    pub engaged_at: Option<Timestamp>,
    pub approved_at: Option<Timestamp>,
    pub finished_at: Option<Timestamp>,
    pub inbox_dismissed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Campaign {
    /// The short name the screens use, such as C-12.
    pub fn label(&self) -> String {
        format!("C-{}", self.id)
    }

    /// The reference Claude calls carry, so spend adds up per campaign.
    pub fn reference(&self) -> String {
        format!("campaign:{}", self.id)
    }

    pub fn url(&self) -> String {
        format!("/campaigns/{}", self.id)
    }

    pub fn current_plan(&self) -> Option<&Plan> {
        self.plan.as_ref().map(|plan| &plan.0)
    }
}

/// Where a task is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CampaignTaskStatus {
    Queued,
    InProgress,
    /// QA is checking the lane's result.
    Qa,
    /// QA sent it back to a lane.
    NeedsRevision,
    /// An engineer asked a question or the environment broke.
    Blocked,
    /// A card waits on the owner.
    Held,
    Merged,
    Failed,
    /// An investigation that reported what it found.
    Concluded,
}

impl CampaignTaskStatus {
    /// Using one of the lanes.
    pub const BUSY: &'static [CampaignTaskStatus] = &[
        CampaignTaskStatus::InProgress,
        CampaignTaskStatus::Qa,
        CampaignTaskStatus::NeedsRevision,
    ];

    /// Not finished: in a lane, waiting for one, or waiting on someone.
    pub const LIVE: &'static [CampaignTaskStatus] = &[
        CampaignTaskStatus::Queued,
        CampaignTaskStatus::InProgress,
        CampaignTaskStatus::Qa,
        CampaignTaskStatus::NeedsRevision,
        CampaignTaskStatus::Blocked,
        CampaignTaskStatus::Held,
    ];

    pub const DONE: &'static [CampaignTaskStatus] = &[
        CampaignTaskStatus::Merged,
        CampaignTaskStatus::Concluded,
        CampaignTaskStatus::Failed,
    ];

    pub fn is_done(self) -> bool {
        Self::DONE.contains(&self)
    }

    /// Delivered: merged, or an investigation that concluded.
    pub fn is_shipped(self) -> bool {
        matches!(self, CampaignTaskStatus::Merged | CampaignTaskStatus::Concluded)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TaskKind {
    #[default]
    Build,
    Investigation,
}

/// What a task is for, in three parts. The version rises with each rewrite.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Brief {
    pub what: String,
    pub why: String,
    pub how: String,
}

/// How much of the test suite a lane ran.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TestMode {
    /// The whole suite.
    Full,
    /// The tests that cover the changed files.
    Related,
    /// It only compiled.
    Compile,
    /// Nothing ran.
    #[default]
    None,
}

/// What a lane's tests did. `known` lists tests that already fail on the feature branch, which are
/// never blamed on the task.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tests {
    pub mode: TestMode,
    #[serde(default)]
    pub failed: Vec<String>,
    #[serde(default)]
    pub known: Vec<String>,
}

/// What a lane brought back for a task.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LaneResult {
    pub files: Vec<String>,
    pub tests: Tests,
    pub summary: String,
}

/// A note the next lane run reads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Annotation {
    /// answer, guidance, qa or intel.
    pub kind: String,
    pub text: String,
    pub at: Timestamp,
}

#[model]
pub struct CampaignTask {
    pub id: u64,
    pub campaign_id: u64,
    pub number: i32,
    pub title: String,
    #[default]
    pub kind: TaskKind,
    #[default]
    pub stack: String,
    pub brief: Json<Brief>,
    #[default]
    pub brief_version: i32,
    pub scope: Json<Vec<String>>,
    pub depends_on: Json<Vec<i32>>,
    pub status: CampaignTaskStatus,
    #[default]
    pub attempts: i32,
    #[default]
    pub max_attempts: i32,
    #[default]
    pub qa_attempts: i32,
    #[default]
    pub cost_usd: f64,
    pub engineer_branch: Option<String>,
    pub engineer_pr_number: Option<i32>,
    pub head_sha: Option<String>,
    pub merge_sha: Option<String>,
    pub annotations: Option<Json<Vec<Annotation>>>,
    pub result: Option<Json<LaneResult>>,
    pub last_report: Option<String>,
    pub last_error: Option<String>,
    pub feedback_round: Option<i32>,
    #[serde(skip)]
    pub owner_token: Option<String>,
    pub lease_until: Option<Timestamp>,
    #[default]
    pub resumes: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl CampaignTask {
    pub fn label(&self) -> String {
        format!("Task {}", self.number)
    }

    pub fn notes(&self) -> Vec<Annotation> {
        self.annotations.as_ref().map(|json| json.0.clone()).unwrap_or_default()
    }
}

/// What a card is. A message is a plain chat line; the rest wait on the owner while open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CardKind {
    Message,
    /// The PM, or an engineer through the PM, asks the owner something.
    Question,
    /// Proceed or hold, pinned in the chat.
    PlanApproval,
    /// A change request would raise the forecast past the confirm ratio.
    ChangeConfirm,
    /// A proposal from the issue watcher, waiting to be engaged.
    Proposal,
    TaskStuck,
    /// The tests could not run for a task.
    Untested,
    /// A task changed CI files, which only the owner may approve.
    CiApproval,
    EnvFault,
    PartialDelivery,
    /// The campaign used every call it may make.
    Budget,
    /// The umbrella pull request waits for the owner.
    PrReady,
    Failed,
}

impl CardKind {
    /// Cards the Inbox groups as questions.
    pub fn is_question(self) -> bool {
        matches!(self, CardKind::Question)
    }

    /// Cards the Inbox groups as approvals.
    pub fn is_approval(self) -> bool {
        matches!(
            self,
            CardKind::PlanApproval | CardKind::ChangeConfirm | CardKind::Proposal | CardKind::CiApproval
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CardStatus {
    /// A plain chat message.
    Info,
    Open,
    Answered,
    Withdrawn,
}

/// Who wrote a chat message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Member {
    Owner,
    Pm,
    Lead,
    Engineer,
    Qa,
    Devops,
    System,
}

impl Member {
    pub fn label(self) -> &'static str {
        match self {
            Member::Owner => "You",
            Member::Pm => "PM",
            Member::Lead => "Lead",
            Member::Engineer => "Engineer",
            Member::Qa => "QA",
            Member::Devops => "DevOps",
            Member::System => "Anaya",
        }
    }
}

/// One button on a card. `text` asks for words with the tap, at least `min` characters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CardOption {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<u32>,
    #[serde(default)]
    pub destructive: bool,
}

impl CardOption {
    pub fn new(id: &str, label: &str) -> Self {
        Self {
            id: id.to_owned(),
            label: label.to_owned(),
            text: None,
            destructive: false,
        }
    }

    pub fn with_text(mut self, min: u32) -> Self {
        self.text = Some(min);
        self
    }

    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }
}

#[model]
pub struct CampaignCard {
    pub id: u64,
    pub campaign_id: u64,
    pub task_id: Option<u64>,
    pub kind: CardKind,
    pub author: Member,
    pub body: String,
    pub options: Option<Json<Vec<CardOption>>>,
    pub recommended: Option<String>,
    pub status: CardStatus,
    pub answer: Option<String>,
    pub answered_with: Option<String>,
    pub answered_at: Option<Timestamp>,
    #[default]
    pub pinned: bool,
    #[default]
    pub blocking: bool,
    #[default]
    pub pushed: bool,
    pub reminded_at: Option<Timestamp>,
    pub meta: Option<Json<Value>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl CampaignCard {
    pub fn choices(&self) -> Vec<CardOption> {
        self.options.as_ref().map(|json| json.0.clone()).unwrap_or_default()
    }

    pub fn option(&self, id: &str) -> Option<CardOption> {
        self.choices().into_iter().find(|option| option.id == id)
    }

    pub fn is_open(&self) -> bool {
        self.status == CardStatus::Open
    }

    pub fn meta_value(&self, key: &str) -> Option<&Value> {
        self.meta.as_ref().and_then(|meta| meta.0.get(key))
    }
}

#[model]
pub struct CampaignEvent {
    pub id: u64,
    pub campaign_id: u64,
    pub task_id: Option<u64>,
    pub actor: Member,
    pub kind: String,
    pub data: Option<Json<Value>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackSource {
    Review,
    Thread,
    Comment,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackStatus {
    New,
    Fixing,
    Answered,
    Fixed,
    Skipped,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Disposition {
    Code,
    Explain,
    Skip,
}

#[model(table = "campaign_feedback")]
pub struct CampaignFeedback {
    pub id: u64,
    pub campaign_id: u64,
    pub round: i32,
    pub source: FeedbackSource,
    pub github_id: String,
    pub thread_id: Option<String>,
    pub author: Option<String>,
    pub body: String,
    pub path: Option<String>,
    pub line: Option<i32>,
    pub url: Option<String>,
    pub status: FeedbackStatus,
    pub disposition: Option<Disposition>,
    pub reply: Option<String>,
    pub task_id: Option<u64>,
    pub replied_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
