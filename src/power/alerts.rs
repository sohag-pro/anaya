//! Push alerts for Power. An outage often takes the internet down too, so a failed push for an
//! outage is not retried; the restore message says how long it lasted.

use laravel::model::update;
use laravel::time::Timestamp;

use super::stats;
use crate::internet::alerts::owner;
use crate::internet::wan::human_duration;
use crate::models::{GridOutage, GridVoltageEvent, VoltageKind};
use crate::push::{self, Notification};

async fn clock(at: Timestamp) -> laravel::Result<String> {
    let tz = crate::settings::timezone().await?;
    Ok(at.to_zoned_datetime(tz).strftime("%-I:%M %p").to_string())
}

async fn send(notification: &Notification) -> laravel::Result<bool> {
    let Some(user) = owner().await? else { return Ok(false) };
    Ok(push::notify(user.id, notification).await > 0)
}

pub async fn outage(outage: &GridOutage) -> laravel::Result<bool> {
    if outage.ended_at.is_some() {
        return Ok(false);
    }
    let mut body = format!("Since {}.", clock(outage.started_at).await?);
    if let Some(stable) = outage.stable_before_seconds {
        body.push_str(&format!(
            " The grid had held for {}.",
            human_duration(i64::from(stable))
        ));
    }
    send(
        &Notification::new("Power is out", body, "/power")
            .tag("power-outage", outage.id)
            .urgent(),
    )
    .await
}

pub async fn restored(outage: &mut GridOutage) -> laravel::Result<bool> {
    let (Some(end), Some(duration)) = (outage.ended_at, outage.duration_seconds) else {
        return Ok(false);
    };
    let mut body = format!(
        "Out for {}, {} to {}.",
        human_duration(i64::from(duration)),
        clock(outage.started_at).await?,
        clock(end).await?
    );
    if let (Some(runtime), Some(dark)) = (outage.ips_runtime_seconds, outage.dark_seconds()) {
        body.push_str(&format!(
            " The battery held {}, then Anaya was dark for {}.",
            human_duration(i64::from(runtime)),
            human_duration(dark)
        ));
    }
    if let Some(pct) = stats::uptime(&outage.device, 24 * 3600, Timestamp::now()).await?.pct {
        body.push_str(&format!(" {pct}% up in the last 24 hours."));
    }
    let sent = send(&Notification::new("Power is back", body, "/power").tag("power-restored", outage.id)).await?;
    if sent {
        update!(outage {
            alerted_up_at: Some(Timestamp::now())
        })
        .await?;
    }
    Ok(sent)
}

pub async fn voltage(event: &GridVoltageEvent) -> laravel::Result<bool> {
    let word = match event.kind {
        VoltageKind::Low => "Low",
        VoltageKind::High => "High",
    };
    let title = format!("{word} voltage: {:.0} V", event.extreme_voltage);
    let body = format!("Since {}.", clock(event.started_at).await?);
    send(&Notification::new(title, body, "/power").tag("power-voltage", event.id)).await
}

pub async fn sentinel_offline(device: &str) -> laravel::Result<bool> {
    let _ = device;
    send(
        &Notification::new(
            "Power readings stopped",
            "The plug sidecar went quiet. That isn't necessarily an outage.",
            "/power",
        )
        .tag("power-sentinel", "offline"),
    )
    .await
}
