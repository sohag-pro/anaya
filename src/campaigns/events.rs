//! The campaign ledger's events, typed. Each is stored as its kind and its fields, and read back
//! into the same type, so the activity log never parses free text.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::CampaignEvent;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
pub enum Event {
    Proposed,
    Engaged,
    Moved {
        from: String,
        to: String,
    },
    Asked {
        questions: usize,
    },
    Answered {
        card: u64,
        by: String,
    },
    PlanWritten {
        tasks: usize,
        round: i32,
    },
    PlanReviewed {
        approved: bool,
        notes: usize,
    },
    PlanRejected {
        reason: String,
    },
    PlanApproved,
    Held,
    Paused {
        reason: String,
    },
    Resumed,
    LimitPaused {
        until: Option<String>,
    },
    LaneStarted {
        number: i32,
        attempt: i32,
    },
    LaneAsked {
        number: i32,
    },
    LaneFinished {
        number: i32,
        files: usize,
        cost_usd: f64,
    },
    LaneFailed {
        number: i32,
        reason: String,
    },
    QaPassed {
        number: i32,
        mode: String,
    },
    QaFailed {
        number: i32,
        reason: String,
    },
    Merged {
        number: i32,
        sha: String,
    },
    TaskDown {
        number: i32,
        reason: String,
    },
    TaskRequeued {
        number: i32,
        reason: String,
    },
    Concluded {
        number: i32,
    },
    EnvRepaired {
        action: String,
    },
    CardOpened {
        card: u64,
        kind: String,
    },
    CardReminded {
        card: u64,
    },
    CardExpired {
        card: u64,
    },
    PullOpened {
        url: String,
    },
    ReviewStarted {
        review: u64,
    },
    ReviewDone {
        review: u64,
    },
    FeedbackCollected {
        round: i32,
        items: usize,
    },
    FeedbackTriaged {
        round: i32,
        code: usize,
        explain: usize,
        skip: usize,
    },
    FeedbackLanded {
        round: i32,
    },
    Commented {
        milestone: String,
    },
    CommentFailed {
        milestone: String,
    },
    ChangeRequested {
        actions: usize,
        applied: bool,
    },
    CapRaised {
        by: i32,
        cap: i32,
    },
    Overrun {
        spend_usd: f64,
        forecast_usd: f64,
    },
    Reengaged {
        campaign: u64,
    },
    Stopped {
        reason: String,
    },
    Finished {
        status: String,
    },
    LessonsLearned {
        count: usize,
    },
}

impl Event {
    /// The kind and the fields, for the row.
    pub fn split(&self) -> (String, Option<Value>) {
        let value = serde_json::to_value(self).unwrap_or(Value::Null);
        let kind = value
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_owned();
        (kind, value.get("data").cloned())
    }

    /// Reads a row back. Rows of kinds this build no longer knows read as None.
    pub fn read(row: &CampaignEvent) -> Option<Event> {
        Self::from_parts(&row.kind, row.data.as_ref().map(|data| &data.0))
    }

    pub fn from_parts(kind: &str, data: Option<&Value>) -> Option<Event> {
        let mut value = serde_json::json!({ "kind": kind });
        if let Some(data) = data {
            value["data"] = data.clone();
        }
        serde_json::from_value(value).ok()
    }

    /// The group the activity log filters by.
    pub fn group(&self) -> &'static str {
        match self {
            Event::Proposed | Event::Engaged | Event::Moved { .. } | Event::Finished { .. } | Event::Stopped { .. } => {
                "status"
            }
            Event::Asked { .. }
            | Event::Answered { .. }
            | Event::PlanWritten { .. }
            | Event::PlanReviewed { .. }
            | Event::PlanRejected { .. }
            | Event::PlanApproved
            | Event::Held
            | Event::ChangeRequested { .. } => "plan",
            Event::LaneStarted { .. }
            | Event::LaneAsked { .. }
            | Event::LaneFinished { .. }
            | Event::LaneFailed { .. }
            | Event::QaPassed { .. }
            | Event::QaFailed { .. }
            | Event::Merged { .. }
            | Event::TaskDown { .. }
            | Event::TaskRequeued { .. }
            | Event::Concluded { .. }
            | Event::EnvRepaired { .. } => "build",
            Event::PullOpened { .. }
            | Event::ReviewStarted { .. }
            | Event::ReviewDone { .. }
            | Event::FeedbackCollected { .. }
            | Event::FeedbackTriaged { .. }
            | Event::FeedbackLanded { .. }
            | Event::Commented { .. }
            | Event::CommentFailed { .. } => "github",
            Event::CardOpened { .. } | Event::CardReminded { .. } | Event::CardExpired { .. } => "cards",
            Event::Paused { .. }
            | Event::Resumed
            | Event::LimitPaused { .. }
            | Event::CapRaised { .. }
            | Event::Overrun { .. }
            | Event::Reengaged { .. }
            | Event::LessonsLearned { .. } => "budget",
        }
    }

    /// Whether the log shows it as a problem.
    pub fn is_problem(&self) -> bool {
        matches!(
            self,
            Event::PlanRejected { .. }
                | Event::LaneFailed { .. }
                | Event::QaFailed { .. }
                | Event::TaskDown { .. }
                | Event::CommentFailed { .. }
                | Event::Overrun { .. }
                | Event::Stopped { .. }
        )
    }

    /// One plain sentence for the activity log.
    pub fn describe(&self) -> String {
        match self {
            Event::Proposed => "The issue watcher proposed this campaign.".into(),
            Event::Engaged => "You engaged the campaign.".into(),
            Event::Moved { to, .. } => format!("Moved to {}.", status_words(to)),
            Event::Asked { questions } => format!("The PM asked {}.", plural(*questions, "question", "questions")),
            Event::Answered { by, .. } => format!("A card was answered by {by}."),
            Event::PlanWritten { tasks, round } => {
                format!(
                    "The PM wrote a plan with {} (round {round}).",
                    plural(*tasks, "task", "tasks")
                )
            }
            Event::PlanReviewed { approved: true, .. } => "The lead approved the plan.".into(),
            Event::PlanReviewed { notes, .. } => {
                format!("The lead sent the plan back with {}.", plural(*notes, "note", "notes"))
            }
            Event::PlanRejected { reason } => format!("The plan was refused: {reason}"),
            Event::PlanApproved => "You approved the plan. The build starts.".into(),
            Event::Held => "You held the plan.".into(),
            Event::Paused { reason } => format!("Paused: {reason}"),
            Event::Resumed => "Resumed.".into(),
            Event::LimitPaused { .. } => "Claude's plan limit is near, so the campaign waits for it to reset.".into(),
            Event::LaneStarted { number, attempt } => format!("Task {number} went to an engineer (run {attempt})."),
            Event::LaneAsked { number } => format!("The engineer on task {number} asked a question."),
            Event::LaneFinished { number, files, .. } => {
                format!(
                    "Task {number} came back with {} changed.",
                    plural(*files, "file", "files")
                )
            }
            Event::LaneFailed { number, reason } => format!("Task {number}: {reason}"),
            Event::QaPassed { number, mode } => format!("QA passed task {number} ({mode} tests)."),
            Event::QaFailed { number, reason } => format!("QA sent task {number} back: {reason}"),
            Event::Merged { number, sha } => format!("Task {number} merged at {}.", short(sha)),
            Event::TaskDown { number, reason } => format!("Task {number} is down: {reason}"),
            Event::TaskRequeued { number, reason } => format!("Task {number} goes again: {reason}"),
            Event::Concluded { number } => format!("Task {number} reported what it found."),
            Event::EnvRepaired { action } => format!("DevOps repaired the environment: {action}."),
            Event::CardOpened { kind, .. } => format!("A card waits for you: {}.", card_words(kind)),
            Event::CardReminded { .. } => "A card has waited a day, so you were reminded.".into(),
            Event::CardExpired { .. } => "A card waited two days, so the campaign paused.".into(),
            Event::PullOpened { url } => format!("Opened the pull request {url}."),
            Event::ReviewStarted { review } => format!("Reviews started review {review} of the whole branch."),
            Event::ReviewDone { .. } => "The branch review finished.".into(),
            Event::FeedbackCollected { round, items } => {
                format!(
                    "Round {round}: {} from reviewers.",
                    plural(*items, "new comment", "new comments")
                )
            }
            Event::FeedbackTriaged {
                round,
                code,
                explain,
                skip,
            } => format!("Round {round}: {code} to fix, {explain} to answer, {skip} to skip."),
            Event::FeedbackLanded { round } => format!("Round {round} landed on the pull request."),
            Event::Commented { milestone } => format!("Commented on the issue: {}.", milestone.replace('_', " ")),
            Event::CommentFailed { milestone } => {
                format!("Couldn't comment on the issue ({}).", milestone.replace('_', " "))
            }
            Event::ChangeRequested { actions, applied } => {
                let changes = plural(*actions, "change", "changes");
                if *applied {
                    format!("Applied {changes} you asked for.")
                } else {
                    format!("{changes} you asked for wait for your confirmation.")
                }
            }
            Event::CapRaised { by, cap } => format!("You raised the call cap by {by} to {cap}."),
            Event::Overrun {
                spend_usd,
                forecast_usd,
            } => {
                format!("Spend reached ${spend_usd:.2}, past 1.5 times the ${forecast_usd:.2} forecast.")
            }
            Event::Reengaged { campaign } => format!("Re-engaged as C-{campaign}."),
            Event::Stopped { reason } => format!("Stopped: {reason}"),
            Event::Finished { status } => format!("Finished: {}.", status_words(status)),
            Event::LessonsLearned { count } => {
                format!("Learned {} about the repository.", plural(*count, "lesson", "lessons"))
            }
        }
    }
}

fn plural(count: usize, one: &str, many: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {many}")
    }
}

fn short(sha: &str) -> String {
    sha.chars().take(7).collect()
}

fn status_words(key: &str) -> String {
    match key {
        "awaiting_approval" => "waiting to be engaged".into(),
        "awaiting_plan_approval" => "waiting for your approval".into(),
        "plan_review" => "the lead's review".into(),
        "branch_review" => "the branch review".into(),
        "ready_for_review" => "ready for your review".into(),
        "no_changes" => "nothing to change".into(),
        other => other.replace('_', " "),
    }
}

fn card_words(kind: &str) -> String {
    match kind {
        "plan_approval" => "approve the plan".into(),
        "change_confirm" => "confirm a change".into(),
        "task_stuck" => "a task is stuck".into(),
        "untested" => "tests could not run".into(),
        "ci_approval" => "approve a CI change".into(),
        "env_fault" => "the environment is down".into(),
        "partial_delivery" => "deliver part of the work".into(),
        "budget" => "the call cap is used up".into(),
        "pr_ready" => "the pull request is ready".into(),
        other => other.replace('_', " "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_round_trip_through_a_row() {
        let event = Event::Merged {
            number: 2,
            sha: "abcdef123".into(),
        };
        let (kind, data) = event.split();
        assert_eq!(kind, "merged");
        let read = Event::from_parts(&kind, data.as_ref()).unwrap();
        assert_eq!(read, event);
        assert_eq!(read.describe(), "Task 2 merged at abcdef1.");
    }

    #[test]
    fn unit_events_have_no_fields() {
        assert_eq!(Event::Engaged.split(), ("engaged".to_owned(), None));
        assert_eq!(Event::Engaged.group(), "status");
    }
}
