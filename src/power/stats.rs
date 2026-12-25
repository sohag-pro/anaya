//! The numbers the Power screen shows: uptime windows, the voltage trend, hourly energy, battery
//! endurance and the outage log.

use laravel::time::{Timestamp, ToSpan};
use serde::Serialize;

use crate::models::{GridOutage, GridReading, GridRollup};

/// Windows shorter than their label by more than this show how long tracking has run.
const TRACKED_SLACK: i64 = 120;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Uptime {
    pub label: &'static str,
    pub pct: Option<f64>,
    pub outages: usize,
    #[serde(rename = "downSeconds")]
    pub down_seconds: i64,
    /// Set when monitoring started inside the window.
    #[serde(rename = "trackedSeconds")]
    pub tracked_seconds: Option<i64>,
}

pub async fn monitoring_start(device: &str) -> laravel::Result<Option<Timestamp>> {
    // Raw readings are pruned after a month and rollups keep going, so take whichever is older.
    let reading = GridReading::query()
        .filter(GridReading::device.eq(device))
        .order_by(GridReading::observed_at)
        .first()
        .await?
        .map(|reading| reading.observed_at);
    let rollup = GridRollup::query()
        .filter(GridRollup::device.eq(device))
        .order_by(GridRollup::minute)
        .first()
        .await?
        .map(|rollup| rollup.minute);
    Ok(match (reading, rollup) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    })
}

/// Pure window math: down seconds inside `[from, to]`, capped at the window.
pub fn window_pct(outages: &[GridOutage], from: i64, to: i64) -> (Option<f64>, i64, usize) {
    let span = to - from;
    if span <= 0 {
        return (None, 0, 0);
    }
    let touching: Vec<&GridOutage> = outages
        .iter()
        .filter(|outage| outage.seconds_within(from, to) > 0)
        .collect();
    let down = touching
        .iter()
        .map(|outage| outage.seconds_within(from, to))
        .sum::<i64>()
        .min(span);
    let pct = (100.0 * (1.0 - down as f64 / span as f64) * 1000.0).round() / 1000.0;
    (Some(pct), down, touching.len())
}

pub async fn uptime(device: &str, seconds: i64, now: Timestamp) -> laravel::Result<Uptime> {
    uptime_labelled(device, "window", seconds, now).await
}

pub async fn uptime_labelled(
    device: &str,
    label: &'static str,
    seconds: i64,
    now: Timestamp,
) -> laravel::Result<Uptime> {
    let Some(start) = monitoring_start(device).await? else {
        return Ok(Uptime {
            label,
            pct: None,
            outages: 0,
            down_seconds: 0,
            tracked_seconds: None,
        });
    };
    let to = now.as_second();
    let from = (to - seconds).max(start.as_second());
    let since = Timestamp::from_second(from).unwrap_or(now);
    let outages = GridOutage::query()
        .filter(GridOutage::device.eq(device))
        .filter(laravel::db::any([
            GridOutage::ended_at.is_null(),
            GridOutage::ended_at.ge(since),
        ]))
        .get()
        .await?;
    let (pct, down_seconds, count) = window_pct(&outages, from, to);
    Ok(Uptime {
        label,
        pct,
        outages: count,
        down_seconds,
        tracked_seconds: (to - from < seconds - TRACKED_SLACK).then_some(to - from),
    })
}

/// Averages a series down to at most `points` buckets, keeping gaps as `None`.
pub fn downsample<T: Copy>(rows: &[(T, Option<f64>)], points: usize) -> Vec<(T, Option<f64>)> {
    if rows.len() <= points || points == 0 {
        return rows.to_vec();
    }
    let size = rows.len().div_ceil(points);
    rows.chunks(size)
        .map(|chunk| {
            let values: Vec<f64> = chunk.iter().filter_map(|(_, value)| *value).collect();
            let avg =
                (!values.is_empty()).then(|| (values.iter().sum::<f64>() / values.len() as f64 * 10.0).round() / 10.0);
            (chunk[0].0, avg)
        })
        .collect()
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Hour {
    /// The hour's start.
    pub at: Timestamp,
    #[serde(rename = "avgW")]
    pub avg_w: Option<f64>,
    pub wh: f64,
    pub outage: bool,
}

/// Sample-weighted average power per clock hour, and the energy it adds up to.
pub fn hourly(rollups: &[GridRollup], now: Timestamp) -> Vec<Hour> {
    let top = now.as_second() - now.as_second().rem_euclid(3600);
    (0..24)
        .rev()
        .map(|back| {
            let start = top - back * 3600;
            let rows: Vec<&GridRollup> = rollups
                .iter()
                .filter(|rollup| (start..start + 3600).contains(&rollup.minute.as_second()))
                .collect();
            let weighted: Vec<(f64, f64)> = rows
                .iter()
                .filter_map(|rollup| Some((rollup.w_avg?, f64::from(rollup.ok_samples.max(1)))))
                .collect();
            let weight: f64 = weighted.iter().map(|(_, samples)| samples).sum();
            let avg_w = (weight > 0.0).then(|| weighted.iter().map(|(w, samples)| w * samples).sum::<f64>() / weight);
            let minutes = rows.iter().filter(|rollup| rollup.w_avg.is_some()).count().min(60) as f64;
            Hour {
                at: Timestamp::from_second(start).unwrap_or(now),
                avg_w: avg_w.map(|w| (w * 10.0).round() / 10.0),
                wh: avg_w.map_or(0.0, |w| (w * minutes / 60.0 * 10.0).round() / 10.0),
                outage: rows.iter().any(|rollup| rollup.had_outage),
            }
        })
        .collect()
}

pub async fn last_day_rollups(device: &str, now: Timestamp) -> laravel::Result<Vec<GridRollup>> {
    let since = now - 24.hours();
    GridRollup::query()
        .filter(GridRollup::device.eq(device))
        .filter(GridRollup::minute.ge(since))
        .order_by(GridRollup::minute)
        .get()
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downsampling_averages_buckets_and_keeps_gaps() {
        let rows: Vec<(i64, Option<f64>)> = (0..10)
            .map(|i| (i, if i < 4 { None } else { Some(i as f64) }))
            .collect();
        let out = downsample(&rows, 5);
        assert_eq!(out.len(), 5);
        assert_eq!(out[0], (0, None));
        assert_eq!(out[2], (4, Some(4.5)));
        assert_eq!(downsample(&rows, 20).len(), 10);
    }
}

/// How many points the voltage chart draws for a day.
const CHART_POINTS: usize = 240;

#[derive(Debug, Clone, Serialize)]
pub struct Point {
    pub t: Timestamp,
    pub v: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Range {
    pub from: Timestamp,
    pub to: Timestamp,
}

#[derive(Debug, Clone, Serialize)]
pub struct Readout {
    pub now: Option<f64>,
    pub lo: Option<f64>,
    pub hi: Option<f64>,
    pub series: Vec<Point>,
}

/// Battery endurance from outages where the battery ran out.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Endurance {
    #[serde(rename = "averageSeconds")]
    pub average_seconds: i64,
    #[serde(rename = "latestSeconds")]
    pub latest_seconds: i64,
    pub samples: usize,
    /// `shorter` once the newest runs fall a tenth below the older ones.
    pub trend: &'static str,
}

/// Newest first, as the outage log stores them.
pub fn endurance(runtimes: &[i64]) -> Option<Endurance> {
    let latest = *runtimes.first()?;
    let average = runtimes.iter().sum::<i64>() / runtimes.len() as i64;
    let trend = if runtimes.len() < 6 {
        "steady"
    } else {
        let recent = &runtimes[..3];
        let older = &runtimes[3..];
        let recent = recent.iter().sum::<i64>() as f64 / recent.len() as f64;
        let older = older.iter().sum::<i64>() as f64 / older.len() as f64;
        if recent < older * 0.9 {
            "shorter"
        } else if recent > older * 1.1 {
            "longer"
        } else {
            "steady"
        }
    };
    Some(Endurance {
        average_seconds: average,
        latest_seconds: latest,
        samples: runtimes.len(),
        trend,
    })
}

fn series(rollups: &[GridRollup], value: impl Fn(&GridRollup) -> Option<f64>, points: usize) -> Vec<Point> {
    let rows: Vec<(Timestamp, Option<f64>)> = rollups.iter().map(|rollup| (rollup.minute, value(rollup))).collect();
    downsample(&rows, points)
        .into_iter()
        .map(|(t, v)| Point { t, v })
        .collect()
}

fn fold(values: impl Iterator<Item = Option<f64>>, pick: fn(f64, f64) -> f64) -> Option<f64> {
    values.flatten().reduce(pick)
}

fn outage_json(outage: &GridOutage) -> serde_json::Value {
    serde_json::json!({
        "id": outage.id,
        "startedAt": outage.started_at,
        "endedAt": outage.ended_at,
        "durationSeconds": outage.duration_seconds,
        "stableBeforeSeconds": outage.stable_before_seconds,
        "ipsRuntimeSeconds": outage.ips_runtime_seconds,
        "darkSeconds": outage.dark_seconds(),
    })
}

/// Everything the Power screen shows, for one plug.
pub async fn page(config: &crate::config::power::Power, now: Timestamp) -> laravel::Result<serde_json::Value> {
    use crate::models::{GridState, GridVoltageEvent};

    let device = config.device.as_str();
    let latest = GridReading::query()
        .filter(GridReading::device.eq(device))
        .order_by(GridReading::observed_at.desc())
        .first()
        .await?;
    let latest_ok = GridReading::query()
        .filter(GridReading::device.eq(device))
        .filter(GridReading::ok.eq(true))
        .order_by(GridReading::observed_at.desc())
        .first()
        .await?;
    let open = super::open_outage(device).await?;
    let offline = GridState::query()
        .filter(GridState::device.eq(device))
        .first()
        .await?
        .is_some_and(|state| state.sentinel_offline)
        || super::sentinel_stale(config, device, now).await?;
    let last_end = GridOutage::query()
        .filter(GridOutage::device.eq(device))
        .filter(GridOutage::ended_at.is_not_null())
        .order_by(GridOutage::ended_at.desc())
        .first()
        .await?
        .and_then(|outage| outage.ended_at);
    let start = monitoring_start(device).await?;

    let state = match (&open, &latest) {
        (Some(outage), _) => serde_json::json!({ "kind": "outage", "since": outage.started_at }),
        (None, None) => serde_json::json!({ "kind": "waiting" }),
        (None, Some(reading)) if offline => serde_json::json!({ "kind": "offline", "since": reading.received_at }),
        (None, Some(_)) => serde_json::json!({ "kind": "online", "since": last_end.or(start) }),
    };

    let rollups = last_day_rollups(device, now).await?;
    let hours = hourly(&rollups, now);
    let kwh = (hours.iter().map(|hour| hour.wh).sum::<f64>() / 10.0).round() / 100.0;
    let peak_w = fold(rollups.iter().map(|rollup| rollup.w_max), f64::max);
    let voltage = Readout {
        now: latest_ok.as_ref().and_then(|reading| reading.voltage),
        lo: fold(rollups.iter().map(|rollup| rollup.v_min), f64::min),
        hi: fold(rollups.iter().map(|rollup| rollup.v_max), f64::max),
        series: series(&rollups, |rollup| rollup.v_avg, CHART_POINTS),
    };
    let power = Readout {
        now: latest_ok.as_ref().and_then(|reading| reading.power_w),
        lo: fold(rollups.iter().map(|rollup| rollup.w_min), f64::min),
        hi: peak_w,
        series: series(&rollups, |rollup| rollup.w_avg, 48),
    };
    let current = Readout {
        now: latest_ok.as_ref().and_then(|reading| reading.current_ma.map(f64::from)),
        lo: fold(rollups.iter().map(|rollup| rollup.a_min), f64::min),
        hi: fold(rollups.iter().map(|rollup| rollup.a_max), f64::max),
        series: series(&rollups, |rollup| rollup.a_avg, 48),
    };

    let since = now - 24.hours();
    let ranges: Vec<Range> = GridOutage::query()
        .filter(GridOutage::device.eq(device))
        .filter(laravel::db::any([
            GridOutage::ended_at.is_null(),
            GridOutage::ended_at.ge(since),
        ]))
        .order_by(GridOutage::started_at)
        .get()
        .await?
        .iter()
        .map(|outage| Range {
            from: outage.started_at.max(since),
            to: outage.ended_at.unwrap_or(now),
        })
        .collect();

    let mut uptime = Vec::new();
    for (label, seconds) in [
        ("24 hours", 86_400),
        ("7 days", 7 * 86_400),
        ("30 days", 30 * 86_400),
        ("1 year", 365 * 86_400),
    ] {
        uptime.push(uptime_labelled(device, label, seconds, now).await?);
    }

    let events: Vec<serde_json::Value> = GridVoltageEvent::query()
        .filter(GridVoltageEvent::device.eq(device))
        .order_by(GridVoltageEvent::started_at.desc())
        .limit(12)
        .get()
        .await?
        .iter()
        .map(|event| {
            serde_json::json!({
                "id": event.id,
                "kind": event.kind,
                "startedAt": event.started_at,
                "endedAt": event.ended_at,
                "extremeVoltage": event.extreme_voltage,
                "durationSeconds": event.duration_seconds,
            })
        })
        .collect();

    let drained: Vec<i64> = GridOutage::query()
        .filter(GridOutage::device.eq(device))
        .filter(GridOutage::ips_runtime_seconds.is_not_null())
        .order_by(GridOutage::started_at.desc())
        .limit(20)
        .get()
        .await?
        .iter()
        .filter_map(|outage| outage.ips_runtime_seconds.map(i64::from))
        .collect();

    let log: Vec<serde_json::Value> = GridOutage::query()
        .filter(GridOutage::device.eq(device))
        .order_by(GridOutage::started_at.desc())
        .limit(60)
        .get()
        .await?
        .iter()
        .map(outage_json)
        .collect();

    Ok(serde_json::json!({
        "state": state,
        "lastReadingAt": latest.as_ref().map(|reading| reading.observed_at),
        "readouts": { "voltage": voltage, "power": power, "current": current },
        "band": { "low": config.volt_low, "high": config.volt_high },
        "ranges": ranges,
        "hours": hours,
        "energy": { "kwh": kwh, "peakW": peak_w },
        "uptime": uptime,
        "voltageEvents": events,
        "endurance": endurance(&drained),
        "outages": log,
    }))
}

#[cfg(test)]
mod page_tests {
    use super::endurance;

    #[test]
    fn endurance_spots_a_weakening_battery() {
        assert_eq!(endurance(&[]), None);
        let steady = endurance(&[600, 610, 590]).unwrap();
        assert_eq!(steady.trend, "steady");
        assert_eq!(steady.average_seconds, 600);
        let weaker = endurance(&[400, 420, 410, 600, 620, 610]).unwrap();
        assert_eq!(weaker.trend, "shorter");
        assert_eq!(weaker.latest_seconds, 400);
    }
}
