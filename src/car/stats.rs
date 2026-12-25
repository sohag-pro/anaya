//! Props for the Car screens. The live read comes from the tracker cache; when the tracker is down
//! the newest banked fix stands in.

use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

use super::papers::{self, Standing};
use super::tracker::Fix;
use super::{State, find_fix, latest_position};
use crate::models::{Vehicle, VehicleDocument, VehicleEvent, VehiclePosition, VehicleService, VehicleTrip};

const TRIP_DAYS: i64 = 30;
const EVENTS: u64 = 12;

/// Where one car is now, from the live read or the bank.
pub fn live(vehicle: &Vehicle, fix: Option<&Fix>, banked: Option<&VehiclePosition>, now: Timestamp) -> Value {
    if let Some(fix) = fix.filter(|fix| fix.lat.is_some()) {
        return json!({
            "source": "live",
            "state": State::of_fix(fix),
            "lat": fix.lat,
            "lng": fix.lng,
            "speed": fix.speed,
            "course": fix.course,
            "ignition": fix.ignition,
            "battery": fix.battery,
            "charging": fix.charging,
            "gsm": fix.gsm,
            "satellites": fix.satellites,
            "odometerKm": fix.odometer_km,
            "engineLocked": fix.engine_locked,
            "fixAt": fix.recorded_at.or(vehicle.last_fix_at),
            "stoppedFor": fix.stopped_for,
            "tail": fix.tail.iter().map(|(lat, lng)| [lat, lng]).collect::<Vec<_>>(),
        });
    }
    match banked {
        Some(position) => json!({
            "source": "banked",
            "state": State::of_position(position, now),
            "lat": position.lat,
            "lng": position.lng,
            "speed": position.speed,
            "course": position.course,
            "ignition": position.ignition,
            "battery": position.battery,
            "charging": Value::Null,
            "gsm": position.gsm,
            "satellites": position.satellites,
            "odometerKm": position.odometer_km,
            "engineLocked": Value::Null,
            "fixAt": position.recorded_at,
            "stoppedFor": Value::Null,
            "tail": Vec::<[f64; 2]>::new(),
        }),
        None => json!({ "source": Value::Null, "state": State::Offline }),
    }
}

pub fn vehicle_json(vehicle: &Vehicle) -> Value {
    json!({
        "id": vehicle.id,
        "name": vehicle.name,
        "plate": vehicle.plate,
        "model": vehicle.model,
        "active": vehicle.active,
        "lastSyncedAt": vehicle.last_synced_at,
    })
}

/// Every car with where it is, for the list and the overview map.
pub async fn fleet(fixes: &[Fix]) -> laravel::Result<Vec<Value>> {
    let now = Timestamp::now();
    let mut vehicles = Vehicle::query().order_by(Vehicle::name).get().await?;
    vehicles.sort_by_key(|vehicle| !vehicle.active);
    let mut out = Vec::with_capacity(vehicles.len());
    for vehicle in &vehicles {
        let banked = latest_position(vehicle.id).await?;
        let mut row = vehicle_json(vehicle);
        row["live"] = live(vehicle, find_fix(fixes, vehicle), banked.as_ref(), now);
        out.push(row);
    }
    Ok(out)
}

fn document_json(document: &VehicleDocument, today: Date) -> Value {
    json!({
        "id": document.id,
        "kind": document.kind,
        "kindLabel": papers::document_kind(&document.kind).unwrap_or("Other"),
        "label": document.label,
        "issuedOn": document.issued_on,
        "expiresOn": document.expires_on,
        "days": papers::days_between(today, document.expires_on),
        "standing": papers::document_standing(document.expires_on, today),
        "remindDays": papers::parse_remind(&document.remind_days),
        "automatic": document.automatic,
    })
}

fn service_json(service: &VehicleService, today: Date, odometer: Option<f64>) -> Value {
    json!({
        "id": service.id,
        "kind": service.kind,
        "kindLabel": papers::service_kind(&service.kind).map_or("Other", |(label, _)| label),
        "performedOn": service.performed_on,
        "odometerKm": service.odometer_km,
        "nextDueOn": service.next_due_on,
        "nextDueKm": service.next_due_km,
        "days": service.next_due_on.map(|due| papers::days_between(today, due)),
        "kmLeft": service.next_due_km.zip(odometer).map(|(due, now)| (due - now).round()),
        "standing": papers::service_standing(service, today, odometer),
        "notes": service.notes,
    })
}

fn standing_rank(value: &Value) -> u8 {
    match value["standing"].as_str() {
        Some("overdue") => 0,
        Some("soon") => 1,
        Some("fine") => 2,
        _ => 3,
    }
}

fn event_label(kind: &str) -> String {
    if kind == "overspeed" {
        return "Speeding".into();
    }
    if super::alerts::is_geofence(kind) {
        return if kind.ends_with("out") {
            "Left a zone".into()
        } else if kind.ends_with("in") {
            "Entered a zone".into()
        } else {
            "Crossed a zone".into()
        };
    }
    let words = kind.replace('_', " ");
    let mut chars = words.chars();
    chars
        .next()
        .map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// The detail screen for one car.
pub async fn detail(vehicle: &Vehicle, fixes: &[Fix]) -> laravel::Result<Value> {
    let now = Timestamp::now();
    let zone = crate::settings::timezone().await?;
    let today = papers::today(&zone);
    let banked = latest_position(vehicle.id).await?;
    let live = live(vehicle, find_fix(fixes, vehicle), banked.as_ref(), now);
    let odometer = live["odometerKm"].as_f64();

    let mut documents: Vec<Value> = VehicleDocument::query()
        .filter(VehicleDocument::vehicle_id.eq(vehicle.id))
        .order_by(VehicleDocument::expires_on)
        .get()
        .await?
        .iter()
        .map(|document| document_json(document, today))
        .collect();
    documents.sort_by_key(standing_rank);

    let mut services: Vec<Value> = VehicleService::query()
        .filter(VehicleService::vehicle_id.eq(vehicle.id))
        .order_by(VehicleService::performed_on.desc())
        .get()
        .await?
        .iter()
        .map(|service| service_json(service, today, odometer))
        .collect();
    services.sort_by_key(standing_rank);

    let since = today.checked_sub(TRIP_DAYS.days()).unwrap_or(today);
    let trips: Vec<Value> = VehicleTrip::query()
        .filter(VehicleTrip::vehicle_id.eq(vehicle.id))
        .filter(VehicleTrip::day.ge(since))
        .order_by(VehicleTrip::day.desc())
        .get()
        .await?
        .iter()
        .map(|trip| {
            json!({
                "day": trip.day,
                "distanceKm": trip.distance_km,
                "topSpeed": trip.top_speed,
                "engineHours": trip.engine_hours,
                "movingSeconds": trip.moving_seconds,
                "idleSeconds": trip.idle_seconds,
                "stopSeconds": trip.stop_seconds,
            })
        })
        .collect();

    let events: Vec<Value> = VehicleEvent::query()
        .filter(VehicleEvent::vehicle_id.eq(vehicle.id))
        .order_by(VehicleEvent::occurred_at.desc())
        .limit(EVENTS)
        .get()
        .await?
        .iter()
        .map(|event| {
            json!({
                "id": event.id,
                "kind": event.kind,
                "label": event_label(&event.kind),
                "at": event.occurred_at,
                "speed": event.speed,
                "zone": event.zone,
                "detail": event.detail,
            })
        })
        .collect();

    let attention = documents
        .iter()
        .chain(services.iter())
        .filter(|row| row["standing"] == json!(Standing::Overdue))
        .count();

    Ok(json!({
        "vehicle": vehicle_json(vehicle),
        "live": live,
        "documents": documents,
        "services": services,
        "trips": trips,
        "events": events,
        "overdue": attention,
        "today": today,
    }))
}
