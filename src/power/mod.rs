//! Power: mains watched through a smart plug on raw grid power. The plug goes silent when the grid
//! fails, so silence opens an outage and the first answer closes it. The sidecar only reports;
//! every rule lives here.

use laravel::db;
use laravel::model::{create, update};
use laravel::time::{Timestamp, ToSpan};
use serde::Deserialize;

use crate::config::power::Power;
use crate::models::{GridOutage, GridReading, GridState, GridVoltageEvent, VoltageKind};

pub mod alerts;
pub mod stats;

pub fn config() -> Power {
    let app = laravel::config();
    app.section::<Power>().clone()
}

/// One reading as the sidecar sends it.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Incoming {
    pub ts: String,
    pub seq: Option<i64>,
    pub ok: bool,
    pub voltage: Option<f64>,
    pub current_ma: Option<i64>,
    pub power_w: Option<f64>,
    pub switch: Option<bool>,
    pub fault: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Batch {
    pub device: Option<String>,
    pub readings: Vec<Incoming>,
}

/// An ISO time with an offset. Python's `%z` writes `+0600`, so a colon-less offset is accepted too.
pub fn parse_time(value: &str) -> Option<Timestamp> {
    let value = value.trim();
    if let Ok(at) = value.parse::<Timestamp>() {
        return Some(at);
    }
    let bytes = value.as_bytes();
    if bytes.len() > 5 {
        let (head, offset) = value.split_at(value.len() - 5);
        if (offset.starts_with('+') || offset.starts_with('-')) && offset[1..].chars().all(|c| c.is_ascii_digit()) {
            return format!("{head}{}:{}", &offset[..3], &offset[3..]).parse().ok();
        }
    }
    None
}

/// A reading after parsing, in batch order.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    pub at: Timestamp,
    pub seq: i64,
    pub ok: bool,
    pub voltage: Option<f64>,
    pub current_ma: Option<i64>,
    pub power_w: Option<f64>,
    pub switch: Option<bool>,
    pub fault: Option<i64>,
}

pub fn prepare(readings: &[Incoming]) -> Result<Vec<Reading>, String> {
    let mut out = Vec::with_capacity(readings.len());
    for (index, reading) in readings.iter().enumerate() {
        let at = parse_time(&reading.ts).ok_or_else(|| format!("readings.{index}.ts is not a time with an offset"))?;
        out.push(Reading {
            at,
            seq: reading.seq.unwrap_or(0),
            ok: reading.ok,
            voltage: reading.voltage,
            current_ma: reading.current_ma,
            power_w: reading.power_w,
            switch: reading.switch,
            fault: reading.fault,
        });
    }
    out.sort_by_key(|reading| (reading.at, reading.seq));
    Ok(out)
}

pub async fn state(device: &str) -> laravel::Result<GridState> {
    if let Some(row) = GridState::query().filter(GridState::device.eq(device)).first().await? {
        return Ok(row);
    }
    create!(GridState {
        device: device.to_owned(),
        sentinel_offline: false
    })
    .await
}

pub async fn open_outage(device: &str) -> laravel::Result<Option<GridOutage>> {
    GridOutage::query()
        .filter(GridOutage::device.eq(device))
        .filter(GridOutage::ended_at.is_null())
        .order_by(GridOutage::started_at.desc())
        .first()
        .await
}

async fn open_voltage(device: &str) -> laravel::Result<Option<GridVoltageEvent>> {
    GridVoltageEvent::query()
        .filter(GridVoltageEvent::device.eq(device))
        .filter(GridVoltageEvent::ended_at.is_null())
        .order_by(GridVoltageEvent::started_at.desc())
        .first()
        .await
}

async fn newest(device: &str, ok_only: bool) -> laravel::Result<Option<Timestamp>> {
    let mut query = GridReading::query().filter(GridReading::device.eq(device));
    if ok_only {
        query = query.filter(GridReading::ok.eq(true));
    }
    Ok(query
        .order_by(GridReading::observed_at.desc())
        .first()
        .await?
        .map(|reading| reading.observed_at))
}

async fn store(device: &str, reading: &Reading, received: Timestamp) -> laravel::Result<()> {
    let (at, ok, voltage, power, switch) = (reading.at, reading.ok, reading.voltage, reading.power_w, reading.switch);
    let current = reading.current_ma.map(|ma| ma as i32);
    let fault = reading.fault.map(|fault| fault as i32);
    // Replays from the sidecar's spool update a row; they never duplicate it.
    db::query!(
        "INSERT INTO grid_readings (device, observed_at, received_at, ok, voltage, current_ma, power_w, switch_on, fault)
         VALUES ({device}, {at}, {received}, {ok}, {voltage}, {current}, {power}, {switch}, {fault})
         ON CONFLICT (device, observed_at) DO UPDATE SET received_at = EXCLUDED.received_at, ok = EXCLUDED.ok,
           voltage = EXCLUDED.voltage, current_ma = EXCLUDED.current_ma, power_w = EXCLUDED.power_w,
           switch_on = EXCLUDED.switch_on, fault = EXCLUDED.fault"
    )
    .insert()
    .await?;
    Ok(())
}

/// Stores a batch and folds the new readings into outages and voltage events. Readings at or
/// before the high-water mark are stored but never fire transitions again.
pub async fn ingest(config: &Power, device: &str, readings: Vec<Reading>) -> laravel::Result<usize> {
    let mut outage = open_outage(device).await?;
    let mut voltage = open_voltage(device).await?;
    let mut last_good = newest(device, true).await?;
    let prior_max = newest(device, false).await?;
    let mut tracker = state(device).await?;
    let floor = match (tracker.high_water, prior_max) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    };
    let received = Timestamp::now();
    for reading in &readings {
        store(device, reading, received).await?;
    }
    let foldable: Vec<&Reading> = readings
        .iter()
        .filter(|reading| floor.is_none_or(|floor| reading.at > floor))
        .collect();

    // A long gap during an outage means the battery ran out and Anaya went dark with it.
    if let (Some(open), Some(first), Some(prior)) = (outage.as_mut(), foldable.first(), prior_max)
        && open.server_down_at.is_none()
        && first.at.as_second() - prior.as_second() >= config.blackout_after()
    {
        let runtime = (prior.as_second() - open.started_at.as_second()).max(0);
        update!(open {
            server_down_at: Some(prior),
            recovered_at: Some(first.at),
            ips_runtime_seconds: Some(runtime as i32),
        })
        .await?;
    }

    for reading in &foldable {
        let t = reading.at;
        if !reading.ok {
            if outage.is_none() {
                let anchor = last_good.unwrap_or(t);
                if t.as_second() - anchor.as_second() >= config.outage_after_seconds {
                    outage = Some(open(device, anchor).await?);
                }
            }
            if let Some(open) = outage.as_mut()
                && open.alerted_down_at.is_none()
                && t.as_second() - open.started_at.as_second() >= config.alert_after_seconds
            {
                update!(open {
                    alerted_down_at: Some(Timestamp::now())
                })
                .await?;
                alerts::outage(open).await?;
            }
            // Voltage means nothing while the plug is silent.
            continue;
        }
        last_good = Some(t);
        if let Some(mut closing) = outage.take() {
            let duration = t.as_second() - closing.started_at.as_second();
            update!(closing {
                ended_at: Some(t),
                duration_seconds: Some(duration as i32)
            })
            .await?;
            if closing.alerted_down_at.is_some() && closing.alerted_up_at.is_none() {
                alerts::restored(&mut closing).await?;
            }
        }
        if let Some(volts) = reading.voltage {
            voltage = track_voltage(config, device, voltage, volts, t).await?;
        }
    }
    if let Some(newest) = foldable.last().map(|reading| reading.at)
        && tracker.high_water.is_none_or(|mark| newest > mark)
    {
        update!(tracker {
            high_water: Some(newest)
        })
        .await?;
    }
    Ok(readings.len())
}

async fn open(device: &str, anchor: Timestamp) -> laravel::Result<GridOutage> {
    // How long the grid held: from the previous outage's end, or the first reading ever.
    let previous = GridOutage::query()
        .filter(GridOutage::device.eq(device))
        .filter(GridOutage::ended_at.is_not_null())
        .order_by(GridOutage::ended_at.desc())
        .first()
        .await?
        .and_then(|outage| outage.ended_at);
    let since = match previous {
        Some(end) => Some(end),
        None => GridReading::query()
            .filter(GridReading::device.eq(device))
            .order_by(GridReading::observed_at)
            .first()
            .await?
            .map(|reading| reading.observed_at),
    };
    create!(GridOutage {
        device: device.to_owned(),
        started_at: anchor,
        stable_before_seconds: since.map(|since| (anchor.as_second() - since.as_second()).max(0) as i32),
    })
    .await
}

/// Opens, extends or clears a voltage event. Clearing needs the voltage back inside the band by the
/// hysteresis margin, so a voltage hovering at a threshold doesn't flap.
async fn track_voltage(
    config: &Power,
    device: &str,
    event: Option<GridVoltageEvent>,
    volts: f64,
    t: Timestamp,
) -> laravel::Result<Option<GridVoltageEvent>> {
    let (low, high, margin) = (
        config.volt_low as f64,
        config.volt_high as f64,
        config.volt_hysteresis as f64,
    );
    match event {
        Some(mut open) => {
            let cleared = match open.kind {
                VoltageKind::Low => volts >= low + margin,
                VoltageKind::High => volts <= high - margin,
            };
            if cleared {
                let duration = t.as_second() - open.started_at.as_second();
                update!(open {
                    ended_at: Some(t),
                    duration_seconds: Some(duration as i32)
                })
                .await?;
                return Ok(None);
            }
            let extreme = match open.kind {
                VoltageKind::Low => open.extreme_voltage.min(volts),
                VoltageKind::High => open.extreme_voltage.max(volts),
            };
            if extreme != open.extreme_voltage {
                update!(open {
                    extreme_voltage: extreme
                })
                .await?;
            }
            Ok(Some(open))
        }
        None => {
            let kind = if volts < low {
                VoltageKind::Low
            } else if volts > high {
                VoltageKind::High
            } else {
                return Ok(None);
            };
            let mut event = create!(GridVoltageEvent {
                device: device.to_owned(),
                kind: kind,
                started_at: t,
                extreme_voltage: volts,
            })
            .await?;
            update!(event {
                alerted_at: Some(Timestamp::now())
            })
            .await?;
            alerts::voltage(&event).await?;
            Ok(Some(event))
        }
    }
}

/// Folds finished minutes into rollups, in one statement. Minutes that already have a rollup stay.
pub async fn rollup(device: &str) -> laravel::Result<u64> {
    let now = Timestamp::now();
    let cutoff = Timestamp::from_second(now.as_second() - now.as_second().rem_euclid(60)).unwrap_or(now);
    let since = cutoff - (24 * 7).hours();
    let written = db::query!(
        "INSERT INTO grid_rollups (device, minute, samples, ok_samples, v_min, v_avg, v_max, w_min, w_avg, w_max, a_min, a_avg, a_max, had_outage)
         SELECT device, date_trunc('minute', observed_at), count(*), count(*) FILTER (WHERE ok),
           min(voltage) FILTER (WHERE ok), round(avg(voltage) FILTER (WHERE ok)::numeric, 1)::float8, max(voltage) FILTER (WHERE ok),
           min(power_w) FILTER (WHERE ok), round(avg(power_w) FILTER (WHERE ok)::numeric, 1)::float8, max(power_w) FILTER (WHERE ok),
           min(current_ma) FILTER (WHERE ok), round(avg(current_ma) FILTER (WHERE ok)::numeric, 1)::float8, max(current_ma) FILTER (WHERE ok),
           bool_or(NOT ok)
         FROM grid_readings
         WHERE device = {device} AND observed_at < {cutoff} AND observed_at >= {since}
         GROUP BY device, date_trunc('minute', observed_at)
         ON CONFLICT (device, minute) DO NOTHING"
    )
    .insert()
    .await?;
    Ok(written.rows_affected())
}

/// The sidecar counts as offline when nothing has been received for a while. Receipt time, not the
/// sidecar's clock, decides this. Never offline before the first reading.
pub async fn sentinel_stale(config: &Power, device: &str, now: Timestamp) -> laravel::Result<bool> {
    let newest = GridReading::query()
        .filter(GridReading::device.eq(device))
        .filter(GridReading::received_at.is_not_null())
        .order_by(GridReading::received_at.desc())
        .first()
        .await?
        .and_then(|reading| reading.received_at);
    Ok(newest.is_some_and(|at| now.as_second() - at.as_second() >= config.stale_after_seconds))
}

/// Flags the sidecar going quiet once per episode, and clears the flag when readings resume.
pub async fn watchdog() -> laravel::Result<()> {
    let config = config();
    if !config.configured() {
        return Ok(());
    }
    let mut tracker = state(&config.device).await?;
    let stale = sentinel_stale(&config, &config.device, Timestamp::now()).await?;
    if stale && !tracker.sentinel_offline {
        update!(tracker { sentinel_offline: true }).await?;
        if config.alert_sentinel {
            alerts::sentinel_offline(&config.device).await?;
        }
    } else if !stale && tracker.sentinel_offline {
        update!(tracker {
            sentinel_offline: false
        })
        .await?;
    }
    Ok(())
}

/// Drops raw readings and rollups past their retention. Outages and voltage events stay.
pub async fn prune() -> laravel::Result<()> {
    let config = config();
    let now = Timestamp::now();
    let raw = now - (config.raw_retain_days.max(1) * 24).hours();
    let rollups = now - (config.rollup_retain_days.max(1) * 24).hours();
    GridReading::query()
        .filter(GridReading::observed_at.lt(raw))
        .delete()
        .await?;
    crate::models::GridRollup::query()
        .filter(crate::models::GridRollup::minute.lt(rollups))
        .delete()
        .await?;
    Ok(())
}

/// The sidebar count: one while the grid is out.
pub async fn badge() -> laravel::Result<u64> {
    let config = config();
    if !config.configured() {
        return Ok(0);
    }
    Ok(u64::from(open_outage(&config.device).await?.is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_parse_with_either_offset_style() {
        let colon = parse_time("2026-12-25T10:00:00+06:00").unwrap();
        let bare = parse_time("2026-12-25T10:00:00+0600").unwrap();
        assert_eq!(colon, bare);
        assert_eq!(
            colon.as_second(),
            parse_time("2026-12-25T04:00:00Z").unwrap().as_second()
        );
        assert_eq!(parse_time("yesterday"), None);
    }

    #[test]
    fn batches_sort_by_time_even_when_the_sequence_restarts() {
        let incoming = |ts: &str, seq: i64| Incoming {
            ts: ts.to_owned(),
            seq: Some(seq),
            ok: true,
            voltage: None,
            current_ma: None,
            power_w: None,
            switch: None,
            fault: None,
        };
        // A restarted sidecar counts from 1 again, so its sequence can't order a batch on its own.
        let sorted = prepare(&[
            incoming("2026-12-25T10:00:04Z", 1),
            incoming("2026-12-25T10:00:02Z", 90),
        ])
        .unwrap();
        assert_eq!(sorted[0].seq, 90);
        assert!(prepare(&[incoming("soon", 1)]).is_err());
    }
}
