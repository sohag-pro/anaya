use laravel::crypt::Encrypted;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use super::ReminderStatus;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SyncStatus {
    Ok,
    /// The server answered 304: nothing changed since the last sync.
    Unchanged,
    Error,
}

/// The owner's choice for one event, which wins over the keyword rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Override {
    Armed,
    Muted,
}

#[model]
pub struct DeadlineFeed {
    pub id: u64,
    pub user_id: u64,
    pub name: String,
    #[serde(skip)]
    pub url: Encrypted<String>,
    pub source_timezone: String,
    pub active: bool,
    #[serde(skip)]
    pub http_etag: Option<String>,
    #[serde(skip)]
    pub http_last_modified: Option<String>,
    pub last_synced_at: Option<Timestamp>,
    pub last_sync_status: Option<SyncStatus>,
    pub last_sync_error: Option<String>,
    pub event_count: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct DeadlineEvent {
    pub id: u64,
    pub deadline_feed_id: u64,
    pub uid: String,
    pub summary: String,
    pub description: Option<String>,
    pub location: Option<String>,
    pub starts_at: Timestamp,
    pub ends_at: Option<Timestamp>,
    pub all_day: bool,
    pub due_at: Timestamp,
    pub sequence: i32,
    pub source_last_modified: Option<String>,
    pub is_deadline: bool,
    pub user_override: Option<Override>,
    pub canceled_at: Option<Timestamp>,
    pub raw_hash: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl DeadlineEvent {
    /// The owner's override wins; without one, the keyword rules decide.
    pub fn armed(&self) -> bool {
        match self.user_override {
            Some(Override::Armed) => true,
            Some(Override::Muted) => false,
            None => self.is_deadline,
        }
    }
}

#[model]
pub struct DeadlineReminder {
    pub id: u64,
    pub deadline_event_id: u64,
    pub fire_at: Timestamp,
    /// The rung on the ladder, such as `3d` or `12h`.
    pub lead: String,
    pub channel: String,
    pub status: ReminderStatus,
    pub sent_at: Option<Timestamp>,
    pub error: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
