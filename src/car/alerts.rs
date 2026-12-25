//! Car alerts: overspeed and geofence events, papers and services falling due, and a morning brief.
//! Each alert claims a unique key before it is sent, so repeat polls never send it twice.

use laravel::db;
use laravel::model::update;
use laravel::time::{Timestamp, ToSpan};

use super::papers::{self, Standing};
use crate::config::car::Car;
use crate::models::{Priority, Vehicle, VehicleDocument, VehicleEvent, VehicleService, VehicleTrip};
use crate::push::{self, Notification};

async fn owner() -> laravel::Result<Option<u64>> {
    Ok(crate::internet::alerts::owner().await?.map(|user| user.id))
}

async fn enabled(kind: &str) -> laravel::Result<bool> {
    crate::settings::get_bool(&format!("car.alert_{kind}")).await
}

/// Claims an alert key. False when it was already sent.
pub async fn claim(vehicle: &Vehicle, kind: &str, key: &str) -> laravel::Result<bool> {
    let vehicle_id = vehicle.id as i64;
    let now = Timestamp::now();
    let written = db::query!(
        "INSERT INTO vehicle_alerts (vehicle_id, kind, dedupe_key, sent_at)
         VALUES ({vehicle_id}, {kind}, {key}, {now})
         ON CONFLICT (dedupe_key) DO NOTHING"
    )
    .insert()
    .await?
    .rows_affected();
    Ok(written > 0)
}

async fn send(vehicle: &Vehicle, kind: &str, key: &str, title: String, body: String) -> laravel::Result<bool> {
    let Some(user_id) = owner().await? else {
        return Ok(false);
    };
    if !claim(vehicle, kind, key).await? {
        return Ok(false);
    }
    let notification =
        Notification::new(title, body, format!("/car/{}", vehicle.id)).tag(&format!("car-{kind}"), vehicle.id);
    push::notify(user_id, &notification).await;
    Ok(true)
}

fn slug(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

/// What a geofence event means, from the end of its type.
fn direction(kind: &str) -> &'static str {
    if kind.ends_with("out") {
        "left"
    } else if kind.ends_with("in") {
        "entered"
    } else {
        "crossed"
    }
}

pub fn is_overspeed(kind: &str) -> bool {
    kind == "overspeed"
}

pub fn is_geofence(kind: &str) -> bool {
    kind.starts_with("geofence") || kind.starts_with("zone_")
}

/// The dedupe key for an event: events in the same window count once.
pub fn event_key(vehicle_id: u64, kind: &str, zone: Option<&str>, second: i64, window: i64) -> String {
    let bucket = second.div_euclid(window.max(60));
    if is_overspeed(kind) {
        format!("osp:{vehicle_id}:{bucket}")
    } else {
        let zone = slug(zone.unwrap_or("zone"));
        let dir = match direction(kind) {
            "left" => "out",
            "entered" => "in",
            _ => "x",
        };
        format!("geo:{vehicle_id}:{zone}:{dir}:{bucket}")
    }
}

/// Alerts for this car's overspeed and geofence events from the last scan window.
pub async fn from_events(vehicle: &Vehicle, config: &Car) -> laravel::Result<usize> {
    let since = Timestamp::now() - config.event_scan_hours.max(1).hours();
    let events = VehicleEvent::query()
        .filter(VehicleEvent::vehicle_id.eq(vehicle.id))
        .filter(VehicleEvent::occurred_at.ge(since))
        .order_by(VehicleEvent::occurred_at)
        .get()
        .await?;
    let zone = crate::settings::timezone().await?;
    let (overspeed, geofence) = (enabled("overspeed").await?, enabled("geofence").await?);
    let mut sent = 0;
    for event in events {
        let at = event
            .occurred_at
            .to_zoned_datetime(zone.clone())
            .strftime("%-I:%M %p")
            .to_string();
        let (kind, title, body) = if is_overspeed(&event.kind) && overspeed {
            let body = match event.speed {
                Some(speed) => format!("{speed} km/h at {at}"),
                None => event.detail.clone().unwrap_or_else(|| format!("at {at}")),
            };
            ("overspeed", format!("{} is speeding", vehicle.name), body)
        } else if is_geofence(&event.kind) && geofence {
            let place = event.zone.clone().unwrap_or_else(|| "a zone".into());
            let mut body = format!("{} {place} at {at}", capitalise(direction(&event.kind)));
            if let Some(speed) = event.speed.filter(|speed| *speed > 0) {
                body.push_str(&format!(" · {speed} km/h"));
            }
            ("geofence", vehicle.name.clone(), body)
        } else {
            continue;
        };
        if send(
            vehicle,
            kind,
            &event_key(
                vehicle.id,
                &event.kind,
                event.zone.as_deref(),
                event.occurred_at.as_second(),
                config.event_window_seconds,
            ),
            title,
            body,
        )
        .await?
        {
            sent += 1;
        }
    }
    Ok(sent)
}

fn capitalise(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

pub fn days_phrase(days: i64) -> String {
    match days {
        ..0 if days == -1 => "1 day ago".into(),
        ..0 => format!("{} days ago", -days),
        0 => "today".into(),
        1 => "tomorrow".into(),
        days => format!("in {days} days"),
    }
}

/// The daily watch over papers and services. Each band alerts once; the first alert for a paper
/// also opens a task to renew it.
pub async fn watch() -> laravel::Result<usize> {
    let Some(user_id) = owner().await? else { return Ok(0) };
    let zone = crate::settings::timezone().await?;
    let today = papers::today(&zone);
    let config = super::config();
    let vehicles = Vehicle::query().filter(Vehicle::active.eq(true)).get().await?;
    let (papers_on, services_on) = (enabled("papers").await?, enabled("service").await?);
    let mut sent = 0;
    for vehicle in &vehicles {
        let documents = VehicleDocument::query()
            .filter(VehicleDocument::vehicle_id.eq(vehicle.id))
            .get()
            .await?;
        for mut document in documents {
            let bands = papers::parse_remind(&document.remind_days);
            let Some(band) = papers::due_alert(document.expires_on, &bands, document.last_alerted_at, &zone) else {
                continue;
            };
            let days = papers::days_between(today, document.expires_on);
            let when = if days < 0 {
                format!("expired {}", days_phrase(days))
            } else {
                format!("expires {}", days_phrase(days))
            };
            let task_key = format!("task:doc:{}:{}", document.id, document.expires_on);
            if claim(vehicle, "task", &task_key).await? {
                let due = document
                    .expires_on
                    .at(9, 0, 0, 0)
                    .to_zoned_datetime(zone.clone())
                    .ok()
                    .map(|zoned| zoned.timestamp());
                crate::tasks::create(
                    user_id,
                    crate::tasks::Draft {
                        title: format!("Renew {} for {}", document.label, vehicle.name),
                        notes: None,
                        due_at: due,
                        priority: Priority::P2,
                    },
                )
                .await?;
            }
            if papers_on {
                let key = format!(
                    "doc:{}:{}:{}",
                    document.id,
                    document.expires_on,
                    band.map_or("over".to_owned(), |band| band.to_string())
                );
                if send(
                    vehicle,
                    "papers",
                    &key,
                    format!("{} {when}", document.label),
                    vehicle.name.clone(),
                )
                .await?
                {
                    sent += 1;
                }
            }
            update!(document {
                last_alerted_at: Some(Timestamp::now())
            })
            .await?;
        }

        let odometer = super::latest_position(vehicle.id)
            .await?
            .and_then(|position| position.odometer_km);
        let services = VehicleService::query()
            .filter(VehicleService::vehicle_id.eq(vehicle.id))
            .get()
            .await?;
        for mut service in services {
            let label = papers::service_kind(&service.kind).map_or("Service", |(label, _)| label);
            let by_date = service.next_due_on.and_then(|due| {
                papers::due_alert(due, &[config.service_lead_days.max(0)], service.last_alerted_at, &zone)
            });
            let by_distance = service
                .next_due_km
                .zip(odometer)
                .map(|(due, now)| due - now)
                .filter(|left| *left <= papers::SOON_KM);
            let (key, body) = if let Some(band) = by_date {
                let days = papers::days_between(today, service.next_due_on.unwrap_or(today));
                (
                    format!(
                        "svc:{}:{}:{}",
                        service.id,
                        service.next_due_on.unwrap_or(today),
                        band.map_or("over", |_| "lead")
                    ),
                    if days < 0 {
                        format!("Overdue since {}", days_phrase(days))
                    } else {
                        format!("Due {}", days_phrase(days))
                    },
                )
            } else if let Some(left) = by_distance {
                (
                    format!("svc:{}:km:{}", service.id, if left < 0.0 { "over" } else { "soon" }),
                    if left < 0.0 {
                        format!("Overdue by {:.0} km", -left)
                    } else {
                        format!("Due in {left:.0} km")
                    },
                )
            } else {
                continue;
            };
            if services_on && send(vehicle, "service", &key, format!("{label} · {}", vehicle.name), body).await? {
                sent += 1;
            }
            update!(service {
                last_alerted_at: Some(Timestamp::now())
            })
            .await?;
        }
    }
    Ok(sent)
}

/// The morning brief, one push per car at the chosen hour: yesterday's driving and papers coming up.
pub async fn brief() -> laravel::Result<usize> {
    if !crate::settings::get_bool("car.brief").await? {
        return Ok(0);
    }
    let zone = crate::settings::timezone().await?;
    let local = Timestamp::now().to_zoned_datetime(zone.clone());
    if i64::from(local.hour()) != crate::settings::get_int("car.brief_hour").await? {
        return Ok(0);
    }
    let Some(user_id) = owner().await? else { return Ok(0) };
    let today = local.date();
    let yesterday = today.yesterday().unwrap_or(today);
    let mut sent = 0;
    for vehicle in Vehicle::query().filter(Vehicle::active.eq(true)).get().await? {
        let key = format!("brief:{}:{today}", vehicle.id);
        let mut lines = Vec::new();
        if let Some(trip) = VehicleTrip::query()
            .filter(VehicleTrip::vehicle_id.eq(vehicle.id))
            .filter(VehicleTrip::day.eq(yesterday))
            .first()
            .await?
            .filter(|trip| trip.distance_km > 0.0)
        {
            lines.push(format!(
                "Yesterday {} km, top speed {} km/h",
                trim(trip.distance_km),
                trip.top_speed
            ));
        }
        let soon = VehicleDocument::query()
            .filter(VehicleDocument::vehicle_id.eq(vehicle.id))
            .filter(VehicleDocument::expires_on.le(today.checked_add(30.days()).unwrap_or(today)))
            .get()
            .await?;
        let expiring = soon
            .iter()
            .filter(|document| papers::document_standing(document.expires_on, today) != Standing::Fine)
            .count();
        if expiring > 0 {
            lines.push(if expiring == 1 {
                "1 paper expires within 30 days".to_owned()
            } else {
                format!("{expiring} papers expire within 30 days")
            });
        }
        if lines.is_empty() || !claim(&vehicle, "brief", &key).await? {
            continue;
        }
        let notification = Notification::new(
            format!("{} this morning", vehicle.name),
            lines.join("\n"),
            format!("/car/{}", vehicle.id),
        )
        .tag("car-brief", vehicle.id);
        if push::notify(user_id, &notification).await > 0 {
            sent += 1;
        }
    }
    Ok(sent)
}

/// A distance without trailing zeros: 38.1, 12.
pub fn trim(value: f64) -> String {
    let text = format!("{value:.1}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_in_one_window_share_a_key() {
        let first = event_key(4, "overspeed", None, 600, 300);
        let same = event_key(4, "overspeed", None, 899, 300);
        let next = event_key(4, "overspeed", None, 900, 300);
        assert_eq!(first, "osp:4:2");
        assert_eq!(first, same);
        assert_ne!(first, next);
        assert_eq!(
            event_key(4, "geofence_out", Some("Home Base"), 600, 300),
            "geo:4:home-base:out:2"
        );
        // The window never drops below a minute.
        assert_eq!(event_key(4, "overspeed", None, 120, 1), "osp:4:2");
    }

    #[test]
    fn day_phrases() {
        assert_eq!(days_phrase(0), "today");
        assert_eq!(days_phrase(1), "tomorrow");
        assert_eq!(days_phrase(5), "in 5 days");
        assert_eq!(days_phrase(-1), "1 day ago");
        assert_eq!(days_phrase(-3), "3 days ago");
        assert_eq!(trim(38.0), "38");
        assert_eq!(trim(38.08), "38.1");
    }
}
