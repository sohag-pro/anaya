//! Daily trip summaries: the tracker's own day report when it has one, else a sum over the banked
//! positions.

use laravel::db;
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;
use laravel::time::{Timestamp, ToSpan};
use serde_json::Value;

use super::tracker::{Tracker, first_number};
use crate::config::car::Car;
use crate::models::{Vehicle, VehiclePosition};

/// A gap between two fixes longer than this counts only up to this much.
const GAP_CAP_SECONDS: i64 = 900;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Day {
    pub distance_km: f64,
    pub top_speed: i32,
    pub engine_hours: f64,
    pub moving_seconds: i32,
    pub idle_seconds: i32,
    pub stop_seconds: i32,
}

/// A vendor duration such as "2h 56min 54s", "45min" or "12s", in seconds. Every part is optional.
pub fn parse_duration(text: &str) -> i32 {
    let mut total = 0i64;
    let mut digits = String::new();
    let mut unit = String::new();
    let mut flush = |digits: &mut String, unit: &mut String| {
        let amount: i64 = digits.parse().unwrap_or(0);
        total += amount
            * match unit.trim().to_lowercase().as_str() {
                "d" | "day" | "days" => 86_400,
                "h" | "hr" | "hrs" | "hour" | "hours" => 3_600,
                "m" | "min" | "mins" | "minute" | "minutes" => 60,
                "s" | "sec" | "secs" | "second" | "seconds" => 1,
                _ => 0,
            };
        digits.clear();
        unit.clear();
    };
    for c in text.chars() {
        if c.is_ascii_digit() {
            if !unit.is_empty() {
                flush(&mut digits, &mut unit);
            }
            digits.push(c);
        } else if c.is_alphabetic() {
            unit.push(c);
        } else if !digits.is_empty() && !unit.is_empty() {
            flush(&mut digits, &mut unit);
        }
    }
    if !digits.is_empty() {
        flush(&mut digits, &mut unit);
    }
    total as i32
}

/// The summary out of a day report: `items[0].totals.<metric>.value`.
pub fn from_report(report: &Value) -> Option<Day> {
    let item = report.pointer("/items/0")?;
    if item.get("error").is_some() {
        return None;
    }
    let totals = item.get("totals")?;
    let value = |key: &str| {
        totals
            .get(key)
            .and_then(|metric| metric.get("value"))
            .and_then(|value| match value {
                Value::String(text) => Some(text.clone()),
                Value::Number(number) => Some(number.to_string()),
                _ => None,
            })
            .unwrap_or_default()
    };
    let distance = value("distance");
    if distance.is_empty() {
        return None;
    }
    Some(Day {
        distance_km: first_number(&distance).unwrap_or(0.0),
        top_speed: first_number(&value("speed_max")).unwrap_or(0.0).round() as i32,
        engine_hours: (parse_duration(&value("engine_hours")) as f64 / 3600.0 * 100.0).round() / 100.0,
        moving_seconds: parse_duration(&value("drive_duration")),
        idle_seconds: parse_duration(&value("engine_idle")),
        stop_seconds: parse_duration(&value("stop_duration")),
    })
}

/// The summary from banked fixes. Each fix's state lasts until the next one, gaps capped.
/// The parts of a banked fix the rollup needs.
#[derive(Debug, Clone, Copy)]
pub struct Sample {
    pub second: i64,
    pub speed: i32,
    pub ignition: Option<bool>,
    pub odometer_km: Option<f64>,
}

impl From<&VehiclePosition> for Sample {
    fn from(position: &VehiclePosition) -> Self {
        Sample {
            second: position.recorded_at.as_second(),
            speed: position.speed,
            ignition: position.ignition,
            odometer_km: position.odometer_km,
        }
    }
}

pub fn from_positions(positions: &[Sample], moving_speed: i64) -> Day {
    let mut day = Day::default();
    let threshold = moving_speed.max(1) as i32;
    for pair in positions.windows(2) {
        let (now, next) = (&pair[0], &pair[1]);
        let seconds = (next.second - now.second).clamp(0, GAP_CAP_SECONDS) as i32;
        if now.speed >= threshold {
            day.moving_seconds += seconds;
        } else if now.ignition == Some(true) {
            day.idle_seconds += seconds;
        } else {
            day.stop_seconds += seconds;
        }
    }
    day.top_speed = positions.iter().map(|position| position.speed).max().unwrap_or(0);
    let odometers: Vec<f64> = positions.iter().filter_map(|position| position.odometer_km).collect();
    if let (Some(first), Some(last)) = (odometers.first(), odometers.last())
        && last >= first
    {
        day.distance_km = ((last - first) * 1000.0).round() / 1000.0;
    }
    day.engine_hours = (f64::from(day.moving_seconds + day.idle_seconds) / 3600.0 * 100.0).round() / 100.0;
    day
}

/// Sums up one day for one car and saves it, replacing an earlier summary.
pub async fn roll_up(vehicle: &Vehicle, day: Date, zone: &TimeZone, config: &Car) -> laravel::Result<Day> {
    let report = if config.configured() {
        Tracker::new(config.clone())
            .day_report(&vehicle.device_id, day)
            .await
            .ok()
            .and_then(|report| from_report(&report))
    } else {
        None
    };
    let (summary, source) = match report {
        Some(summary) => (summary, "report"),
        None => {
            let start = day
                .at(0, 0, 0, 0)
                .to_zoned_datetime(zone.clone())
                .map(|zoned| zoned.timestamp())
                .unwrap_or_else(|_| Timestamp::now());
            let positions = VehiclePosition::query()
                .filter(VehiclePosition::vehicle_id.eq(vehicle.id))
                .filter(VehiclePosition::recorded_at.ge(start))
                .filter(VehiclePosition::recorded_at.lt(start + 24.hours()))
                .order_by(VehiclePosition::recorded_at)
                .get()
                .await?;
            (
                from_positions(
                    &positions.iter().map(Sample::from).collect::<Vec<_>>(),
                    config.moving_speed_kmh,
                ),
                "positions",
            )
        }
    };
    let vehicle_id = vehicle.id as i64;
    let now = Timestamp::now();
    let Day {
        distance_km,
        top_speed,
        engine_hours,
        moving_seconds,
        idle_seconds,
        stop_seconds,
    } = summary.clone();
    db::query!(
        "INSERT INTO vehicle_trips
            (vehicle_id, day, distance_km, top_speed, engine_hours, moving_seconds, idle_seconds, stop_seconds, source, created_at, updated_at)
         VALUES ({vehicle_id}, {day}, {distance_km}, {top_speed}, {engine_hours}, {moving_seconds}, {idle_seconds}, {stop_seconds}, {source}, {now}, {now})
         ON CONFLICT (vehicle_id, day) DO UPDATE SET distance_km = EXCLUDED.distance_km, top_speed = EXCLUDED.top_speed,
            engine_hours = EXCLUDED.engine_hours, moving_seconds = EXCLUDED.moving_seconds, idle_seconds = EXCLUDED.idle_seconds,
            stop_seconds = EXCLUDED.stop_seconds, source = EXCLUDED.source, updated_at = EXCLUDED.updated_at"
    )
    .insert()
    .await?;
    Ok(summary)
}

/// The nightly rollup: yesterday for every active car, then retention.
pub async fn nightly() -> laravel::Result<usize> {
    let config = super::config();
    let zone = crate::settings::timezone().await?;
    let today = super::papers::today(&zone);
    let yesterday = today.yesterday().unwrap_or(today);
    let vehicles = Vehicle::query().filter(Vehicle::active.eq(true)).get().await?;
    for vehicle in &vehicles {
        roll_up(vehicle, yesterday, &zone, &config).await?;
    }
    super::prune().await?;
    Ok(vehicles.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn durations_read_any_part() {
        assert_eq!(parse_duration("2h 56min 54s"), 2 * 3600 + 56 * 60 + 54);
        assert_eq!(parse_duration("45min"), 2700);
        assert_eq!(parse_duration("12s"), 12);
        assert_eq!(parse_duration("1d 2h"), 93_600);
        assert_eq!(parse_duration("-"), 0);
    }

    #[test]
    fn a_day_report_reads_its_totals() {
        let report = json!({"items": [{"totals": {
            "distance": {"value": "38.08 Km"},
            "speed_max": {"value": "72 kph"},
            "engine_hours": {"value": "1h 30min"},
            "drive_duration": {"value": "1h 10min"},
            "engine_idle": {"value": "20min"},
            "stop_duration": {"value": "22h 30min"}
        }}]});
        let day = from_report(&report).unwrap();
        assert_eq!(day.distance_km, 38.08);
        assert_eq!(day.top_speed, 72);
        assert_eq!(day.engine_hours, 1.5);
        assert_eq!(day.moving_seconds, 4200);
        assert_eq!(day.idle_seconds, 1200);
        assert!(from_report(&json!({"items": [{"error": "Nothing has been found"}]})).is_none());
    }

    fn position(second: i64, speed: i32, ignition: Option<bool>, odometer: Option<f64>) -> Sample {
        Sample {
            second,
            speed,
            ignition,
            odometer_km: odometer,
        }
    }

    #[test]
    fn positions_sum_into_a_day() {
        let positions = [
            position(0, 40, Some(true), Some(100.0)),
            position(180, 0, Some(true), Some(102.0)),
            position(360, 0, Some(false), None),
            // A long gap counts only 15 minutes.
            position(3960, 2, Some(false), Some(103.5)),
        ];
        let day = from_positions(&positions, 3);
        assert_eq!(day.moving_seconds, 180);
        assert_eq!(day.idle_seconds, 180);
        assert_eq!(day.stop_seconds, 900);
        assert_eq!(day.top_speed, 40);
        assert_eq!(day.distance_km, 3.5);
        assert_eq!(day.engine_hours, 0.1);
    }
}
