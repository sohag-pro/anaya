use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[model]
pub struct GridReading {
    pub id: u64,
    pub device: String,
    pub observed_at: Timestamp,
    pub received_at: Option<Timestamp>,
    pub ok: bool,
    pub voltage: Option<f64>,
    pub current_ma: Option<i32>,
    pub power_w: Option<f64>,
    pub switch_on: Option<bool>,
    pub fault: Option<i32>,
}

#[model]
pub struct GridRollup {
    pub id: u64,
    pub device: String,
    pub minute: Timestamp,
    pub samples: i32,
    pub ok_samples: i32,
    pub v_min: Option<f64>,
    pub v_avg: Option<f64>,
    pub v_max: Option<f64>,
    pub w_min: Option<f64>,
    pub w_avg: Option<f64>,
    pub w_max: Option<f64>,
    pub a_min: Option<f64>,
    pub a_avg: Option<f64>,
    pub a_max: Option<f64>,
    pub had_outage: bool,
}

#[model]
pub struct GridOutage {
    pub id: u64,
    pub device: String,
    pub started_at: Timestamp,
    pub ended_at: Option<Timestamp>,
    pub duration_seconds: Option<i32>,
    pub stable_before_seconds: Option<i32>,
    pub server_down_at: Option<Timestamp>,
    pub recovered_at: Option<Timestamp>,
    pub ips_runtime_seconds: Option<i32>,
    pub alerted_down_at: Option<Timestamp>,
    pub alerted_up_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl GridOutage {
    /// Seconds of this outage inside `[from, to]`. An open outage runs to `to`.
    pub fn seconds_within(&self, from: i64, to: i64) -> i64 {
        let start = self.started_at.as_second().max(from);
        let end = self.ended_at.map_or(to, |end| end.as_second()).min(to);
        (end - start).max(0)
    }

    /// How long Anaya was dark after the battery ran out.
    pub fn dark_seconds(&self) -> Option<i64> {
        Some(self.recovered_at?.as_second() - self.server_down_at?.as_second())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum VoltageKind {
    Low,
    High,
}

#[model]
pub struct GridVoltageEvent {
    pub id: u64,
    pub device: String,
    pub kind: VoltageKind,
    pub started_at: Timestamp,
    pub ended_at: Option<Timestamp>,
    pub extreme_voltage: f64,
    pub duration_seconds: Option<i32>,
    pub alerted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct GridState {
    pub id: u64,
    pub device: String,
    pub high_water: Option<Timestamp>,
    pub sentinel_offline: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
