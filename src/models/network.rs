use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// Where a LAN device stands. The router's hotspot binding is the source of truth.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum DeviceStatus {
    /// Seen, but not yet allowed or blocked.
    New,
    /// Allowed: the hotspot lets it through.
    Known,
    Blocked,
}

/// Whether a new device has been reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AlertDelivery {
    Pending,
    Sent,
    Digested,
    /// Seeded by the first sweep, or already allowed or blocked on the router.
    Skipped,
}

#[model]
pub struct NetworkDevice {
    pub id: u64,
    pub user_id: Option<u64>,
    pub mac: String,
    pub vendor: Option<String>,
    pub ip: Option<String>,
    pub host_name: Option<String>,
    pub label: Option<String>,
    pub port: Option<String>,
    pub status: DeviceStatus,
    pub approved_at: Option<Timestamp>,
    pub blocked_at: Option<Timestamp>,
    pub speed_down_kbps: Option<i32>,
    pub speed_up_kbps: Option<i32>,
    pub first_seen_at: Timestamp,
    pub last_seen_at: Timestamp,
    pub alert_delivery: AlertDelivery,
    pub alerted_at: Option<Timestamp>,
    pub lease_ref: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl NetworkDevice {
    /// The operator's name, else what the device calls itself, else its maker.
    pub fn display_name(&self) -> String {
        [&self.label, &self.host_name, &self.vendor]
            .into_iter()
            .flatten()
            .find(|name| !name.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| "Unknown device".to_owned())
    }
}

#[model]
pub struct WanCheck {
    pub id: u64,
    pub link: String,
    pub checked_at: Timestamp,
    pub up: bool,
    pub active: bool,
    pub route_enabled: bool,
    pub iface_running: bool,
    pub interface: Option<String>,
    pub rtt_ms: Option<f64>,
    pub loss_pct: Option<i16>,
}

#[model]
pub struct WanOutage {
    pub id: u64,
    pub link: String,
    pub started_at: Timestamp,
    pub ended_at: Option<Timestamp>,
    pub duration_seconds: Option<i32>,
    pub reason: Option<String>,
    pub alerted_down_at: Option<Timestamp>,
    pub alerted_up_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct WanSpeedTest {
    pub id: u64,
    pub link: Option<String>,
    pub tested_at: Timestamp,
    pub trigger: String,
    pub down_mbps: Option<f64>,
    pub up_mbps: Option<f64>,
    pub ping_ms: Option<f64>,
    pub jitter_ms: Option<f64>,
    pub bytes_down: i64,
    pub bytes_up: i64,
    pub load_kbps: Option<i32>,
    pub server: Option<String>,
    pub error: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
