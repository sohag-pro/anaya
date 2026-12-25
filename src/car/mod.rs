//! Car: the owner's vehicles through their GPS tracker. A roster sync each night, a banked fix every
//! three minutes, daily trip summaries, tracker events turned into alerts, and the papers and
//! maintenance that expire.

use laravel::db;
use laravel::model::{create, update};
use laravel::time::{Timestamp, ToSpan};
use serde::Serialize;
use serde_json::Value;

use crate::config::car::Car;
use crate::models::{Vehicle, VehicleDocument, VehiclePosition};

pub mod alerts;
pub mod papers;
pub mod stats;
pub mod tracker;
pub mod trips;

use tracker::{Fix, Tracker, TrackerError};

pub const NOT_CONFIGURED: &str = "The tracker isn't set up.";
/// A banked fix newer than this still counts as online when the tracker can't be reached.
pub const STALE_MINUTES: i64 = 15;

pub fn config() -> Car {
    let app = laravel::config();
    app.section::<Car>().clone()
}

pub fn tracker() -> Tracker {
    Tracker::new(config())
}

/// Whether the three-minute poll runs and alerts.
pub async fn monitoring() -> laravel::Result<bool> {
    crate::settings::get_bool("car.monitoring").await
}

/// Where a car stands, by the same rule on every screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Moving,
    Idling,
    Parked,
    Offline,
}

pub fn classify(online: bool, speed: i32, ignition: Option<bool>) -> State {
    if !online {
        State::Offline
    } else if speed > 0 {
        State::Moving
    } else if ignition == Some(true) {
        State::Idling
    } else {
        State::Parked
    }
}

impl State {
    pub fn of_fix(fix: &Fix) -> State {
        classify(fix.online, fix.speed, fix.ignition)
    }

    /// The rule applied to the newest banked position, for when the tracker is down.
    pub fn of_position(position: &VehiclePosition, now: Timestamp) -> State {
        let fresh = now.as_second() - position.recorded_at.as_second() < STALE_MINUTES * 60;
        classify(fresh, position.speed, position.ignition)
    }
}

pub async fn latest_position(vehicle_id: u64) -> laravel::Result<Option<VehiclePosition>> {
    VehiclePosition::query()
        .filter(VehiclePosition::vehicle_id.eq(vehicle_id))
        .order_by(VehiclePosition::recorded_at.desc())
        .first()
        .await
}

pub fn find_fix<'a>(fixes: &'a [Fix], vehicle: &Vehicle) -> Option<&'a Fix> {
    fixes.iter().find(|fix| fix.device_id == vehicle.device_id)
}

/// The nightly roster sync. Tracker fields follow the tracker; `active` stays the owner's. Each
/// device's SIM expiry, when the tracker reports one, becomes an automatic document.
pub async fn sync() -> laravel::Result<Result<usize, TrackerError>> {
    let config = config();
    if !config.configured() {
        return Ok(Ok(0));
    }
    let tracker = Tracker::new(config);
    let devices = match tracker.devices().await {
        Ok(devices) => devices,
        Err(error) => return Ok(Err(error)),
    };
    tracker.remember(&devices).await;
    let now = Timestamp::now();
    let mut count = 0;
    for fix in devices.iter().map(Fix::parse).filter(|fix| !fix.device_id.is_empty()) {
        let name = fix.name.clone().unwrap_or_else(|| format!("Device {}", fix.device_id));
        let existing = Vehicle::query()
            .filter(Vehicle::device_id.eq(fix.device_id.clone()))
            .first()
            .await?;
        let vehicle = match existing {
            Some(mut vehicle) => {
                update!(vehicle {
                    name: name,
                    plate: fix.plate.clone(),
                    model: fix.model.clone(),
                    imei: fix.imei.clone(),
                    last_synced_at: Some(now),
                })
                .await?;
                vehicle
            }
            None => {
                create!(Vehicle {
                    device_id: fix.device_id.clone(),
                    name: name,
                    plate: fix.plate.clone(),
                    model: fix.model.clone(),
                    imei: fix.imei.clone(),
                    active: true,
                    last_synced_at: Some(now),
                })
                .await?
            }
        };
        if let Some(expires_on) = fix.sim_expires_on {
            seed_sim(&vehicle, expires_on).await?;
        }
        count += 1;
    }
    Ok(Ok(count))
}

async fn seed_sim(vehicle: &Vehicle, expires_on: laravel::time::civil::Date) -> laravel::Result<()> {
    let existing = VehicleDocument::query()
        .filter(VehicleDocument::vehicle_id.eq(vehicle.id))
        .filter(VehicleDocument::automatic.eq(true))
        .first()
        .await?;
    match existing {
        Some(mut document) if document.expires_on != expires_on => {
            // A renewed SIM starts its reminders again.
            update!(document {
                expires_on: expires_on,
                last_alerted_at: None::<Timestamp>,
            })
            .await?;
        }
        Some(_) => {}
        None => {
            create!(VehicleDocument {
                vehicle_id: vehicle.id,
                kind: "device_sim".to_owned(),
                label: "Tracker SIM".to_owned(),
                expires_on: expires_on,
                remind_days: papers::DEFAULT_REMIND.to_owned(),
                automatic: true,
            })
            .await?;
        }
    }
    Ok(())
}

/// Banks one fix. A repeat of the same fix is ignored.
pub async fn bank(vehicle: &mut Vehicle, fix: &Fix) -> laravel::Result<bool> {
    let (Some(lat), Some(lng)) = (fix.lat, fix.lng) else {
        return Ok(false);
    };
    let recorded_at = fix.recorded_at.unwrap_or_else(Timestamp::now);
    let vehicle_id = vehicle.id as i64;
    let (speed, course) = (fix.speed, fix.course);
    let (ignition, odometer, hours) = (fix.ignition, fix.odometer_km, fix.engine_hours);
    let (battery, gsm, satellites) = (fix.battery, fix.gsm, fix.satellites);
    let written = db::query!(
        "INSERT INTO vehicle_positions
            (vehicle_id, recorded_at, lat, lng, speed, course, ignition, odometer_km, engine_hours, battery, gsm, satellites)
         VALUES ({vehicle_id}, {recorded_at}, {lat}, {lng}, {speed}, {course}, {ignition}, {odometer}, {hours}, {battery}, {gsm}, {satellites})
         ON CONFLICT (vehicle_id, recorded_at) DO NOTHING"
    )
    .insert()
    .await?
    .rows_affected();
    if vehicle.last_fix_at.is_none_or(|last| last < recorded_at) {
        update!(vehicle {
            last_fix_at: Some(recorded_at)
        })
        .await?;
    }
    Ok(written > 0)
}

/// The three-minute poll: one vendor read banks a fix for every active car, then the recent events
/// are stored and turned into alerts. Off when the tracker isn't set up or monitoring is off.
pub async fn tick() -> laravel::Result<Result<usize, TrackerError>> {
    let config = config();
    if !config.configured() || !monitoring().await? {
        return Ok(Ok(0));
    }
    let tracker = Tracker::new(config.clone());
    let devices = match tracker.devices().await {
        Ok(devices) => devices,
        Err(error) => return Ok(Err(error)),
    };
    tracker.remember(&devices).await;
    let fixes: Vec<Fix> = devices.iter().map(Fix::parse).collect();
    let vehicles = Vehicle::query().filter(Vehicle::active.eq(true)).get().await?;
    let mut banked = 0;
    for mut vehicle in vehicles.iter().cloned() {
        if let Some(fix) = find_fix(&fixes, &vehicle) {
            if bank(&mut vehicle, fix).await? {
                banked += 1;
            }
            update!(vehicle {
                last_synced_at: Some(Timestamp::now())
            })
            .await?;
        }
    }
    // Events are an extra: a failed read never undoes the fixes.
    if let Ok(events) = tracker.events().await {
        let zone = crate::settings::timezone().await?;
        for vehicle in &vehicles {
            store_events(vehicle, &events, &zone).await?;
            alerts::from_events(vehicle, &config).await?;
        }
    }
    Ok(Ok(banked))
}

/// Saves this vehicle's events from a vendor read. Repeats are ignored.
pub async fn store_events(
    vehicle: &Vehicle,
    events: &[Value],
    zone: &laravel::time::tz::TimeZone,
) -> laravel::Result<usize> {
    let mut stored = 0;
    for event in events {
        let device = event.get("device_id").map(|id| match id {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        });
        if device.as_deref() != Some(vehicle.device_id.as_str()) {
            continue;
        }
        let Some(occurred_at) = event
            .get("time")
            .and_then(Value::as_str)
            .and_then(|time| tracker::event_time(time, zone))
        else {
            continue;
        };
        let kind = event
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .chars()
            .take(64)
            .collect::<String>();
        let pick = |key: &str| {
            event
                .get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        };
        let detail = pick("detail").or_else(|| pick("message"));
        let zone_name = event
            .pointer("/geofence/name")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| kind.starts_with("zone").then(|| detail.clone()).flatten());
        let speed = tracker::number(event, "speed").map(|speed| speed.round() as i32);
        let vehicle_id = vehicle.id as i64;
        stored += db::query!(
            "INSERT INTO vehicle_events (vehicle_id, kind, occurred_at, detail, speed, zone)
             VALUES ({vehicle_id}, {kind}, {occurred_at}, {detail}, {speed}, {zone_name})
             ON CONFLICT (vehicle_id, kind, occurred_at) DO NOTHING"
        )
        .insert()
        .await?
        .rows_affected();
    }
    Ok(stored as usize)
}

/// Drops old positions, events and alert records.
pub async fn prune() -> laravel::Result<()> {
    use crate::models::{VehicleAlert, VehicleEvent};
    let config = config();
    let now = Timestamp::now();
    VehiclePosition::query()
        .filter(VehiclePosition::recorded_at.lt(now - (config.positions_retain_days.max(1) * 24).hours()))
        .delete()
        .await?;
    VehicleEvent::query()
        .filter(VehicleEvent::occurred_at.lt(now - (config.events_retain_days.max(1) * 24).hours()))
        .delete()
        .await?;
    VehicleAlert::query()
        .filter(VehicleAlert::sent_at.lt(now - (config.events_retain_days.max(1) * 24).hours()))
        .delete()
        .await?;
    Ok(())
}

/// The sidebar count: papers and services overdue or within their last reminder band.
pub async fn badge() -> laravel::Result<u64> {
    papers::attention_count().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_four_states() {
        assert_eq!(classify(false, 50, Some(true)), State::Offline);
        assert_eq!(classify(true, 12, Some(false)), State::Moving);
        assert_eq!(classify(true, 0, Some(true)), State::Idling);
        assert_eq!(classify(true, 0, None), State::Parked);
    }
}
