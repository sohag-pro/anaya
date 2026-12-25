use laravel::model::model;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

#[model]
pub struct Vehicle {
    pub id: u64,
    pub device_id: String,
    pub imei: Option<String>,
    pub name: String,
    pub plate: Option<String>,
    pub model: Option<String>,
    pub active: bool,
    pub last_synced_at: Option<Timestamp>,
    pub last_fix_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct VehiclePosition {
    pub id: u64,
    pub vehicle_id: u64,
    pub recorded_at: Timestamp,
    pub lat: f64,
    pub lng: f64,
    pub speed: i32,
    pub course: i32,
    pub ignition: Option<bool>,
    pub odometer_km: Option<f64>,
    pub engine_hours: Option<f64>,
    pub battery: Option<i32>,
    pub gsm: Option<i32>,
    pub satellites: Option<i32>,
}

#[model]
pub struct VehicleTrip {
    pub id: u64,
    pub vehicle_id: u64,
    pub day: Date,
    pub distance_km: f64,
    pub top_speed: i32,
    pub engine_hours: f64,
    pub moving_seconds: i32,
    pub idle_seconds: i32,
    pub stop_seconds: i32,
    /// `report` when the tracker summed the day, `positions` when Anaya did.
    pub source: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct VehicleEvent {
    pub id: u64,
    pub vehicle_id: u64,
    pub kind: String,
    pub occurred_at: Timestamp,
    pub detail: Option<String>,
    pub speed: Option<i32>,
    pub zone: Option<String>,
}

#[model]
pub struct VehicleDocument {
    pub id: u64,
    pub vehicle_id: u64,
    pub kind: String,
    pub label: String,
    pub issued_on: Option<Date>,
    pub expires_on: Date,
    pub remind_days: String,
    pub automatic: bool,
    pub last_alerted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct VehicleService {
    pub id: u64,
    pub vehicle_id: u64,
    pub kind: String,
    pub performed_on: Date,
    pub odometer_km: Option<f64>,
    pub next_due_on: Option<Date>,
    pub next_due_km: Option<f64>,
    pub notes: Option<String>,
    pub last_alerted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct VehicleAlert {
    pub id: u64,
    pub vehicle_id: u64,
    pub kind: String,
    pub dedupe_key: String,
    pub sent_at: Option<Timestamp>,
}
