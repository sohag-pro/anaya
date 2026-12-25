//! Sample Power data for development and screenshots: `anaya db:seed power`. A month of minute
//! rollups with an evening load swing, a few outages (one that drained the battery), two voltage
//! events and the last few minutes of raw readings.

use laravel::db::{self, seeder};
use laravel::model::create;
use laravel::time::{Timestamp, ToSpan};

use crate::models::{GridOutage, GridVoltageEvent, VoltageKind};

const DEVICE: &str = "smart-plug-ac";

#[seeder]
pub async fn power() -> laravel::Result<()> {
    let now = Timestamp::now();
    let since = now - (30 * 24).hours();
    db::query!(
        "INSERT INTO grid_rollups (device, minute, samples, ok_samples, v_min, v_avg, v_max, w_min, w_avg, w_max,
           a_min, a_avg, a_max, had_outage)
         SELECT {DEVICE}, m, 12, 12,
           v - 1.5, v, v + 1.5,
           w * 0.9, w, w * 1.2,
           w / v * 900, w / v * 1000, w / v * 1200,
           false
         FROM (
           SELECT m,
             round((229 + 6 * sin(extract(epoch FROM m) / 5400.0) + random() * 2)::numeric, 1)::float8 AS v,
             round((60 + 140 * greatest(0, sin((extract(hour FROM m) - 13) / 24.0 * 2 * pi())) + random() * 25)::numeric, 1)::float8 AS w
           FROM generate_series(date_trunc('minute', {since}::timestamptz), date_trunc('minute', {now}::timestamptz) - interval '1 minute', interval '1 minute') AS m
         ) AS samples
         ON CONFLICT (device, minute) DO NOTHING"
    )
    .insert()
    .await?;

    for back in (0..240).rev() {
        let at = now - (back * 5).seconds();
        let volts = 230.0 + ((back % 7) as f64) * 0.4;
        db::query!(
            "INSERT INTO grid_readings (device, observed_at, received_at, ok, voltage, current_ma, power_w, switch_on)
             VALUES ({DEVICE}, {at}, {at}, true, {volts}, 410, 94.5, true)
             ON CONFLICT DO NOTHING"
        )
        .insert()
        .await?;
    }

    // (hours ago, minutes long, battery held minutes, dark minutes)
    let outages: [(i64, i64, Option<i64>, Option<i64>); 5] = [
        (5, 4, None, None),
        (52, 38, Some(24), Some(14)),
        (130, 2, None, None),
        (300, 71, Some(27), Some(44)),
        (610, 12, None, None),
    ];
    for (ago, length, held, dark) in outages {
        let start = now - ago.hours();
        let end = start + length.minutes();
        let down = held.map(|held| start + held.minutes());
        let mut outage = create!(GridOutage {
            device: DEVICE.to_owned(),
            started_at: start,
            stable_before_seconds: Some(3 * 24 * 3600),
        })
        .await?;
        laravel::model::update!(outage {
            ended_at: Some(end),
            duration_seconds: Some((length * 60) as i32),
            server_down_at: down,
            recovered_at: dark.and(down).map(|down| down + dark.unwrap_or(0).minutes()),
            ips_runtime_seconds: held.map(|held| (held * 60) as i32),
            alerted_down_at: Some(start + 20.seconds()),
            alerted_up_at: Some(end),
        })
        .await?;
        db::query!(
            "UPDATE grid_rollups SET had_outage = true, ok_samples = 0, v_min = NULL, v_avg = NULL, v_max = NULL,
               w_min = NULL, w_avg = NULL, w_max = NULL, a_min = NULL, a_avg = NULL, a_max = NULL
             WHERE device = {DEVICE} AND minute >= date_trunc('minute', {start}::timestamptz) AND minute < {end}"
        )
        .insert()
        .await?;
    }

    for (ago, kind, extreme, minutes) in [(9, VoltageKind::High, 257.4, 6), (77, VoltageKind::Low, 193.8, 11)] {
        let start = now - ago.hours();
        let mut event = create!(GridVoltageEvent {
            device: DEVICE.to_owned(),
            kind: kind,
            started_at: start,
            extreme_voltage: extreme,
        })
        .await?;
        laravel::model::update!(event {
            ended_at: Some(start + minutes.minutes()),
            duration_seconds: Some(minutes * 60),
            alerted_at: Some(start),
        })
        .await?;
    }
    Ok(())
}
