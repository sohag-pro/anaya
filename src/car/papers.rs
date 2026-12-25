//! Papers and maintenance: documents that expire, services that fall due, and the daily watch that
//! turns them into reminders and tasks.

use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;
use laravel::time::{Timestamp, ToSpan};
use serde::Serialize;

use crate::models::{Vehicle, VehicleDocument, VehicleService};

pub const DEFAULT_REMIND: &str = "30,15,7,1";
/// Papers within this many days count as expiring soon on the screen.
pub const SOON_DAYS: i64 = 30;
/// Papers within this many days count toward the sidebar badge.
pub const BADGE_DAYS: i64 = 7;
/// A service this close by distance counts as due soon.
pub const SOON_KM: f64 = 500.0;

pub const DOCUMENT_KINDS: &[(&str, &str)] = &[
    ("tax_token", "Tax token"),
    ("fitness", "Fitness certificate"),
    ("insurance", "Insurance"),
    ("route_permit", "Route permit"),
    ("registration", "Registration"),
    ("device_sim", "Tracker SIM"),
    ("custom", "Other"),
];

/// Kilometres and days from one service to the next.
pub type Interval = Option<(f64, i64)>;

/// Kinds of maintenance, with the distance and days until the next one.
pub const SERVICE_KINDS: &[(&str, &str, Interval)] = &[
    ("engine_oil", "Engine oil", Some((5000.0, 180))),
    ("gear_oil", "Gear oil", Some((40000.0, 730))),
    ("brake_oil", "Brake fluid", Some((40000.0, 730))),
    ("brake_service", "Brake service", Some((20000.0, 365))),
    ("other", "Other", None),
];

pub fn document_kind(kind: &str) -> Option<&'static str> {
    DOCUMENT_KINDS
        .iter()
        .find(|(key, _)| *key == kind)
        .map(|(_, label)| *label)
}

pub fn service_kind(kind: &str) -> Option<(&'static str, Interval)> {
    SERVICE_KINDS
        .iter()
        .find(|(key, _, _)| *key == kind)
        .map(|(_, label, interval)| (*label, *interval))
}

/// Reminder days from what the owner typed: numbers from 0 to 365 split by spaces, commas or
/// semicolons, largest first. Nothing usable falls back to the default.
pub fn parse_remind(text: &str) -> Vec<i64> {
    let mut days: Vec<i64> = text
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .filter(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
        .filter_map(|part| part.parse().ok())
        .filter(|day| (0..=365).contains(day))
        .collect();
    days.sort_unstable_by(|a, b| b.cmp(a));
    days.dedup();
    if days.is_empty() {
        return parse_remind(DEFAULT_REMIND);
    }
    days
}

pub fn remind_text(days: &[i64]) -> String {
    days.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
}

pub fn days_between(from: Date, to: Date) -> i64 {
    from.until(to).map(|span| span.get_days() as i64).unwrap_or(0)
}

pub fn today(zone: &TimeZone) -> Date {
    Timestamp::now().to_zoned_datetime(zone.clone()).date()
}

fn start_of(day: Date, zone: &TimeZone) -> Timestamp {
    day.at(0, 0, 0, 0)
        .to_zoned_datetime(zone.clone())
        .map(|zoned| zoned.timestamp())
        .unwrap_or_else(|_| Timestamp::now())
}

/// Which reminder band a date is in today: `Some(None)` when it is past, `Some(Some(band))` inside
/// a band, `None` before the widest band.
pub fn band(days_until: i64, bands: &[i64]) -> Option<Option<i64>> {
    if days_until < 0 {
        return Some(None);
    }
    bands.iter().copied().filter(|band| *band >= days_until).min().map(Some)
}

/// When the current band began, if it began after the last alert. Each row alerts once per tighter
/// band and once more when it goes past.
pub fn due_alert(
    expires_on: Date,
    bands: &[i64],
    last_alerted_at: Option<Timestamp>,
    zone: &TimeZone,
) -> Option<Option<i64>> {
    let today = today(zone);
    let days_until = days_between(today, expires_on);
    let band = band(days_until, bands)?;
    let entry_day = match band {
        None => expires_on,
        Some(band) => expires_on.checked_sub(band.days()).unwrap_or(expires_on),
    };
    let entry = start_of(entry_day, zone);
    match last_alerted_at {
        Some(last) if last >= entry => None,
        _ => Some(band),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Standing {
    Overdue,
    Soon,
    Fine,
    /// A service with no next date or distance.
    Unscheduled,
}

pub fn document_standing(expires_on: Date, today: Date) -> Standing {
    let days = days_between(today, expires_on);
    if days < 0 {
        Standing::Overdue
    } else if days <= SOON_DAYS {
        Standing::Soon
    } else {
        Standing::Fine
    }
}

pub fn service_standing(service: &VehicleService, today: Date, odometer_km: Option<f64>) -> Standing {
    let days = service.next_due_on.map(|due| days_between(today, due));
    let km_left = service.next_due_km.zip(odometer_km).map(|(due, now)| due - now);
    if days.is_none() && km_left.is_none() && service.next_due_km.is_none() {
        return Standing::Unscheduled;
    }
    if days.is_some_and(|days| days < 0) || km_left.is_some_and(|km| km < 0.0) {
        Standing::Overdue
    } else if days.is_some_and(|days| days <= SOON_DAYS) || km_left.is_some_and(|km| km <= SOON_KM) {
        Standing::Soon
    } else {
        Standing::Fine
    }
}

/// The next due date and distance for a service done on `performed_on` at `odometer_km`.
pub fn next_due(kind: &str, performed_on: Date, odometer_km: Option<f64>) -> (Option<Date>, Option<f64>) {
    let Some((_, Some((km, days)))) = service_kind(kind) else {
        return (None, None);
    };
    (
        performed_on.checked_add(days.days()).ok(),
        odometer_km.map(|odometer| odometer + km),
    )
}

/// Papers past or within a week, and services past due, across active cars.
pub async fn attention_count() -> laravel::Result<u64> {
    let zone = crate::settings::timezone().await?;
    let today = today(&zone);
    let active: Vec<u64> = Vehicle::query()
        .filter(Vehicle::active.eq(true))
        .get()
        .await?
        .iter()
        .map(|vehicle| vehicle.id)
        .collect();
    if active.is_empty() {
        return Ok(0);
    }
    let horizon = today.checked_add(BADGE_DAYS.days()).unwrap_or(today);
    let papers = VehicleDocument::query()
        .filter(VehicleDocument::vehicle_id.is_in(active.clone()))
        .filter(VehicleDocument::expires_on.le(horizon))
        .count()
        .await?;
    let services = VehicleService::query()
        .filter(VehicleService::vehicle_id.is_in(active))
        .filter(VehicleService::next_due_on.lt(today))
        .count()
        .await?;
    Ok(papers + services)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> Date {
        text.parse().unwrap()
    }

    #[test]
    fn reminder_days_read_loosely() {
        assert_eq!(parse_remind("7, 30;1  15 30"), vec![30, 15, 7, 1]);
        assert_eq!(parse_remind("400 -3 x"), vec![30, 15, 7, 1]);
        assert_eq!(parse_remind(""), vec![30, 15, 7, 1]);
        assert_eq!(parse_remind("0 60"), vec![60, 0]);
    }

    #[test]
    fn the_band_is_the_tightest_that_covers_today() {
        let bands = [30, 15, 7, 1];
        assert_eq!(band(40, &bands), None);
        assert_eq!(band(30, &bands), Some(Some(30)));
        assert_eq!(band(10, &bands), Some(Some(15)));
        assert_eq!(band(0, &bands), Some(Some(1)));
        assert_eq!(band(-2, &bands), Some(None));
    }

    #[test]
    fn a_band_alerts_once() {
        let zone = TimeZone::UTC;
        let expires = today(&zone).checked_add(10.days()).unwrap();
        let bands = [30, 15, 7, 1];
        assert_eq!(due_alert(expires, &bands, None, &zone), Some(Some(15)));
        let alerted = Timestamp::now();
        assert_eq!(due_alert(expires, &bands, Some(alerted), &zone), None);
        // An alert from before this band began does not count.
        let old = Timestamp::now() - (20 * 24).hours();
        assert_eq!(due_alert(expires, &bands, Some(old), &zone), Some(Some(15)));
    }

    #[test]
    fn services_fall_due_by_date_or_distance() {
        let (due, km) = next_due("engine_oil", day("2026-06-01"), Some(40_000.0));
        assert_eq!(due, Some(day("2026-11-28")));
        assert_eq!(km, Some(45_000.0));
        assert_eq!(next_due("other", day("2026-06-01"), Some(1.0)), (None, None));
    }
}
