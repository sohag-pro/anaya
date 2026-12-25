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
    Ok(GridReading::query()
        .filter(GridReading::device.eq(device))
        .order_by(GridReading::observed_at)
        .first()
        .await?
        .map(|reading| reading.observed_at)
        .or(GridRollup::query()
            .filter(GridRollup::device.eq(device))
            .order_by(GridRollup::minute)
            .first()
            .await?
            .map(|rollup| rollup.minute)))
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
