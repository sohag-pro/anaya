//! Uplinks: every default route on the router, checked each minute. A failed check opens an outage;
//! enough failed checks in a row alert; the first good check closes it.

use laravel::db;
use laravel::model::{create, update};
use laravel::time::{Timestamp, ToSpan};
use serde::Serialize;

use super::alerts;
use super::router::{Route, Router, RouterError};
use crate::config::internet::Internet;
use crate::models::{WanCheck, WanOutage};
use crate::push::{self, Notification};

const PINGS: i64 = 3;
/// The latest check counts as current for this long.
pub const FRESH_SECONDS: i64 = 600;

#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub link: String,
    pub up: bool,
    pub active: bool,
    pub route_enabled: bool,
    pub iface_running: bool,
    pub interface: Option<String>,
    pub rtt_ms: Option<f64>,
    pub loss_pct: Option<i16>,
    pub reason: Option<String>,
}

/// What one check of one uplink found.
pub async fn sample(router: &Router, route: &Route, interface: Option<String>, running: Option<bool>) -> Sample {
    let iface_running = running.unwrap_or(true);
    let mut sample = Sample {
        link: route.name.clone(),
        up: false,
        active: route.active,
        route_enabled: !route.disabled,
        iface_running,
        interface: interface.clone(),
        rtt_ms: None,
        loss_pct: None,
        reason: None,
    };
    if !iface_running {
        sample.reason = Some(format!(
            "Link down: {} isn't running",
            interface.as_deref().unwrap_or("the interface")
        ));
        return sample;
    }
    match &route.gateway {
        Some(gateway) => {
            // A failed ping call counts as total loss.
            let ping = router.ping(gateway, interface.as_deref(), PINGS).await.ok();
            sample.loss_pct = Some(ping.as_ref().map_or(100, |ping| ping.loss_pct) as i16);
            sample.rtt_ms = ping.as_ref().and_then(|ping| ping.rtt_ms);
            sample.up = ping.is_some_and(|ping| ping.received > 0);
            if !sample.up {
                sample.reason = Some(format!("The gateway {gateway} doesn't answer"));
            }
        }
        None => {
            sample.up = route.up;
            if !sample.up {
                sample.reason = Some("The route has no next hop".to_owned());
            }
        }
    }
    sample
}

async fn last_interface(link: &str) -> laravel::Result<Option<String>> {
    Ok(WanCheck::query()
        .filter(WanCheck::link.eq(link))
        .filter(WanCheck::interface.is_not_null())
        .order_by(WanCheck::checked_at.desc())
        .first()
        .await?
        .and_then(|check| check.interface))
}

/// Checks every uplink, records the result and opens or closes outages. A router that can't be
/// reached records nothing: Anaya can't tell an uplink failure from its own.
pub async fn check(router: &Router, config: &Internet) -> laravel::Result<Result<Vec<Sample>, RouterError>> {
    let (routes, running) = match tokio::join!(router.routes(), router.interfaces_running()) {
        (Ok(routes), Ok(running)) => (routes, running),
        (Err(error), _) | (_, Err(error)) => return Ok(Err(error)),
    };
    let now = Timestamp::now();
    let mut samples = Vec::with_capacity(routes.len());
    for route in &routes {
        // A dead uplink's route often loses its interface, so remember the last one seen.
        let interface = match &route.interface {
            Some(interface) => Some(interface.clone()),
            None => last_interface(&route.name).await?,
        };
        let state = interface.as_ref().and_then(|name| running.get(name).copied());
        let found = sample(router, route, interface, state).await;
        create!(WanCheck {
            link: found.link.clone(),
            checked_at: now,
            up: found.up,
            active: found.active,
            route_enabled: found.route_enabled,
            iface_running: found.iface_running,
            interface: found.interface.clone(),
            rtt_ms: found.rtt_ms,
            loss_pct: found.loss_pct,
        })
        .await?;
        track(&found, config, now).await?;
        samples.push(found);
    }
    Ok(Ok(samples))
}

async fn open_outage(link: &str) -> laravel::Result<Option<WanOutage>> {
    WanOutage::query()
        .filter(WanOutage::link.eq(link))
        .filter(WanOutage::ended_at.is_null())
        .order_by(WanOutage::started_at.desc())
        .first()
        .await
}

async fn track(sample: &Sample, config: &Internet, now: Timestamp) -> laravel::Result<()> {
    let open = open_outage(&sample.link).await?;
    if sample.up {
        if let Some(mut outage) = open {
            let duration = now.as_second() - outage.started_at.as_second();
            update!(outage {
                ended_at: Some(now),
                duration_seconds: Some(duration as i32)
            })
            .await?;
            if outage.alerted_down_at.is_some() && outage.alerted_up_at.is_none() {
                restored(&mut outage).await?;
            }
        }
        return Ok(());
    }
    let mut outage = match open {
        Some(outage) => outage,
        None => {
            create!(WanOutage {
                link: sample.link.clone(),
                started_at: now,
                reason: sample
                    .reason
                    .as_ref()
                    .map(|reason| reason.chars().take(120).collect::<String>()),
            })
            .await?
        }
    };
    if outage.alerted_down_at.is_some() {
        return Ok(());
    }
    let failed = WanCheck::query()
        .filter(WanCheck::link.eq(&sample.link))
        .filter(WanCheck::checked_at.ge(outage.started_at))
        .filter(WanCheck::up.eq(false))
        .count()
        .await?;
    if failed as i64 >= config.alert_after_checks.max(1) {
        down(&mut outage).await?;
    }
    Ok(())
}

async fn other_link_up(link: &str) -> laravel::Result<Option<String>> {
    let since = Timestamp::now() - 3.minutes();
    Ok(WanCheck::query()
        .filter(WanCheck::link.ne(link))
        .filter(WanCheck::up.eq(true))
        .filter(WanCheck::checked_at.ge(since))
        .order_by(WanCheck::checked_at.desc())
        .first()
        .await?
        .map(|check| check.link))
}

async fn notify(notification: &Notification) -> laravel::Result<bool> {
    let Some(user) = alerts::owner().await? else {
        return Ok(false);
    };
    Ok(push::notify(user.id, notification).await > 0)
}

async fn down(outage: &mut WanOutage) -> laravel::Result<()> {
    let backup = other_link_up(&outage.link).await?;
    let mut body = outage
        .reason
        .clone()
        .unwrap_or_else(|| "It stopped answering.".to_owned());
    body.push_str(&match backup {
        Some(other) => format!(". Still online through {other}."),
        None => ". No other uplink is up.".to_owned(),
    });
    let notification = Notification::new(format!("{} is down", outage.link), body, "/internet")
        .tag("internet-wan", format!("{}-down", outage.id))
        .urgent();
    // Mark it either way: the push may fail because the internet is down, and the restore says so.
    let _ = notify(&notification).await?;
    update!(outage {
        alerted_down_at: Some(Timestamp::now())
    })
    .await?;
    Ok(())
}

async fn restored(outage: &mut WanOutage) -> laravel::Result<()> {
    let seconds = outage.duration_seconds.unwrap_or(0) as i64;
    let notification = Notification::new(
        format!("{} is back up", outage.link),
        format!("It was down for {}.", human_duration(seconds)),
        "/internet",
    )
    .tag("internet-wan", format!("{}-up", outage.id));
    if notify(&notification).await? {
        update!(outage {
            alerted_up_at: Some(Timestamp::now())
        })
        .await?;
    }
    Ok(())
}

/// "45 seconds", "12 minutes", "3 hours 5 minutes".
pub fn human_duration(seconds: i64) -> String {
    let plural = |n: i64, unit: &str| {
        if n == 1 {
            format!("1 {unit}")
        } else {
            format!("{n} {unit}s")
        }
    };
    let seconds = seconds.max(0);
    if seconds < 60 {
        return plural(seconds, "second");
    }
    let minutes = (seconds + 30) / 60;
    if minutes < 60 {
        return plural(minutes, "minute");
    }
    let (hours, rest) = (minutes / 60, minutes % 60);
    if hours < 24 {
        return if rest == 0 {
            plural(hours, "hour")
        } else {
            format!("{} {}", plural(hours, "hour"), plural(rest, "minute"))
        };
    }
    let (days, hours) = (hours / 24, hours % 24);
    if hours == 0 {
        plural(days, "day")
    } else {
        format!("{} {}", plural(days, "day"), plural(hours, "hour"))
    }
}

/// Drops checks older than the retention window. Outages stay.
pub async fn prune(config: &Internet) -> laravel::Result<u64> {
    let cutoff = Timestamp::now() - (config.retain_days.max(1) * 24).hours();
    WanCheck::query().filter(WanCheck::checked_at.lt(cutoff)).delete().await
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Window {
    pub label: &'static str,
    pub pct: Option<f64>,
    pub outages: i64,
    #[serde(rename = "downSeconds")]
    pub down_seconds: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Day {
    pub date: String,
    pub pct: Option<f64>,
    pub outages: i64,
}

/// Uptime over the last `hours`, from the share of good checks.
pub async fn window(link: &str, label: &'static str, hours: i64) -> laravel::Result<Window> {
    let since = Timestamp::now() - hours.hours();
    let row = db::query!(
        "SELECT count(*) AS total, count(*) FILTER (WHERE up) AS good FROM wan_checks WHERE link = {link} AND checked_at >= {since}"
    )
    .select_one()
    .await?;
    let (total, good): (i64, i64) = match row {
        Some(row) => (row.try_get("total")?, row.try_get("good")?),
        None => (0, 0),
    };
    let outages = WanOutage::query()
        .filter(WanOutage::link.eq(link))
        .filter(WanOutage::started_at.ge(since))
        .get()
        .await?;
    let now = Timestamp::now().as_second();
    let down_seconds = outages
        .iter()
        .map(|outage| outage.ended_at.map_or(now, |end| end.as_second()) - outage.started_at.as_second())
        .sum();
    Ok(Window {
        label,
        pct: (total > 0).then(|| (10_000.0 * good as f64 / total as f64).round() / 100.0),
        outages: outages.len() as i64,
        down_seconds,
    })
}

/// One entry per day for the last `days` days in the owner's timezone, oldest first.
pub async fn daily(link: &str, days: i64, timezone: &str) -> laravel::Result<Vec<Day>> {
    let tz = laravel::time::tz::TimeZone::get(timezone).unwrap_or(laravel::time::tz::TimeZone::UTC);
    let today = Timestamp::now().to_zoned_datetime(tz.clone()).date();
    let first = today.checked_sub((days - 1).days()).unwrap_or(today);
    let since = first
        .at(0, 0, 0, 0)
        .to_zoned_datetime(tz.clone())
        .map(|zoned| zoned.timestamp())
        .unwrap_or(Timestamp::now());
    let rows = db::query!(
        "SELECT to_char(checked_at AT TIME ZONE {timezone}, 'YYYY-MM-DD') AS day, count(*) AS total, count(*) FILTER (WHERE up) AS good
         FROM wan_checks WHERE link = {link} AND checked_at >= {since} GROUP BY 1"
    )
    .select()
    .await?;
    let outage_rows = db::query!(
        "SELECT to_char(started_at AT TIME ZONE {timezone}, 'YYYY-MM-DD') AS day, count(*) AS outages
         FROM wan_outages WHERE link = {link} AND started_at >= {since} GROUP BY 1"
    )
    .select()
    .await?;
    let mut checks = std::collections::HashMap::new();
    for row in rows {
        let day: String = row.try_get("day")?;
        let (total, good): (i64, i64) = (row.try_get("total")?, row.try_get("good")?);
        checks.insert(day, (total, good));
    }
    let mut outages = std::collections::HashMap::new();
    for row in outage_rows {
        let day: String = row.try_get("day")?;
        outages.insert(day, row.try_get::<i64>("outages")?);
    }
    let mut out = Vec::with_capacity(days as usize);
    let mut date = first;
    loop {
        let key = date.to_string();
        let pct = checks
            .get(&key)
            .filter(|(total, _)| *total > 0)
            .map(|(total, good)| (10_000.0 * *good as f64 / *total as f64).round() / 100.0);
        out.push(Day {
            outages: outages.get(&key).copied().unwrap_or(0),
            date: key,
            pct,
        });
        match date.tomorrow() {
            Ok(next) if next <= today => date = next,
            _ => break,
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_read_plainly() {
        assert_eq!(human_duration(45), "45 seconds");
        assert_eq!(human_duration(60), "1 minute");
        assert_eq!(human_duration(3 * 3600 + 5 * 60), "3 hours 5 minutes");
        assert_eq!(human_duration(2 * 86_400), "2 days");
    }
}
