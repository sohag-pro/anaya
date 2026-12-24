use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// Why an event goes in the next digest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AlertKind {
    Down,
    Degraded,
    /// From one bad status to another.
    Shift,
    /// The whole outage happened between two syncs.
    Blip,
    Up,
}

/// What the Services screen shows for a monitor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MonitorState {
    Offline,
    Degraded,
    Online,
    Paused,
}

impl MonitorState {
    pub fn rank(self) -> u8 {
        match self {
            MonitorState::Offline => 0,
            MonitorState::Degraded => 1,
            MonitorState::Online => 2,
            MonitorState::Paused => 3,
        }
    }
}

#[model]
pub struct UptimeMonitor {
    pub id: u64,
    pub external_id: String,
    pub name: String,
    pub kind: Option<String>,
    pub target: Option<String>,
    pub interval: Option<String>,
    pub status: Option<String>,
    pub operational: bool,
    pub offline: bool,
    pub paused: bool,
    pub status_since: Option<Timestamp>,
    pub last_seen_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl UptimeMonitor {
    pub fn state(&self) -> MonitorState {
        if self.paused {
            MonitorState::Paused
        } else if self.operational {
            MonitorState::Online
        } else if self.offline {
            MonitorState::Offline
        } else {
            MonitorState::Degraded
        }
    }
}

#[model]
pub struct UptimeEvent {
    pub id: u64,
    pub external_id: String,
    pub uptime_monitor_id: u64,
    pub status: String,
    pub operational: bool,
    pub offline: bool,
    pub root_cause: Option<String>,
    pub started_at: Timestamp,
    pub ended_at: Option<Timestamp>,
    pub alert_kind: Option<AlertKind>,
    pub alerted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct UptimeSync {
    pub id: u64,
    pub cursor_ms: Option<i64>,
    pub attempted_at: Option<Timestamp>,
    pub ok_at: Option<Timestamp>,
    pub error: Option<String>,
    pub quiet_from: Option<Timestamp>,
    pub quiet_until: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
