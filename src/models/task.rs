use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    /// Found in some text and waiting for the owner to approve it.
    Proposed,
    /// The extractor asked a question before it can propose anything.
    NeedsClarification,
    Todo,
    Doing,
    Snoozed,
    Done,
    Discarded,
}

impl TaskStatus {
    pub const INBOX: [TaskStatus; 2] = [TaskStatus::Proposed, TaskStatus::NeedsClarification];
    pub const ACTIVE: [TaskStatus; 3] = [TaskStatus::Todo, TaskStatus::Doing, TaskStatus::Snoozed];
    pub const CLOSED: [TaskStatus; 2] = [TaskStatus::Done, TaskStatus::Discarded];

    pub fn is_active(self) -> bool {
        Self::ACTIVE.contains(&self)
    }

    pub fn is_closed(self) -> bool {
        Self::CLOSED.contains(&self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    /// Urgent: today.
    P0,
    /// A hard deadline within two days.
    P1,
    P2,
    /// Nice to have.
    P3,
}

impl Priority {
    pub fn label(self) -> &'static str {
        match self {
            Priority::P0 => "Urgent",
            Priority::P1 => "High",
            Priority::P2 => "Normal",
            Priority::P3 => "Low",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TaskSource {
    Manual,
    Note,
    Chat,
    Person,
    Email,
}

#[model]
pub struct Task {
    pub id: u64,
    pub user_id: u64,
    pub title: String,
    pub notes: Option<String>,
    pub due_at: Option<Timestamp>,
    pub priority: Priority,
    pub status: TaskStatus,
    pub source_type: TaskSource,
    pub source_id: Option<i64>,
    pub completed_at: Option<Timestamp>,
    pub overdue_nags: i32,
    pub last_overdue_nag_at: Option<Timestamp>,
    /// The model's question, while the task needs clarification.
    pub question: Option<String>,
    /// The text tasks were found in, kept so a clarification can read it again.
    pub source_text: Option<String>,
    pub clarify_rounds: i16,
    pub confidence: Option<f64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ReminderStatus {
    Pending,
    Sent,
    Cancelled,
    Failed,
}

#[model]
pub struct TaskReminder {
    pub id: u64,
    pub task_id: u64,
    pub fire_at: Timestamp,
    /// How it reaches the owner. Only `push` for now; WhatsApp joins when it lands.
    pub channel: String,
    pub status: ReminderStatus,
    pub sent_at: Option<Timestamp>,
    pub error: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
