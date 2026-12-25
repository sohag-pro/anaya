//! The Services screen: a read-only glance at the OneUptime monitors. Changes happen in OneUptime.

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::{MonitorState, UptimeEvent, UptimeMonitor};
use crate::uptime::{self, client};

const RECENT_LIMIT: u64 = 15;
const DETAIL_EVENTS: u64 = 20;

/// "Every minute", "Every 5 minutes", or a plain fallback for any other schedule.
pub fn interval_label(cron: Option<&str>) -> Option<String> {
    let cron = cron?.trim();
    let mut parts = cron.split_whitespace();
    let minute = parts.next()?;
    if parts.any(|part| part != "*") {
        return Some("On a custom schedule".to_owned());
    }
    match minute {
        "*" => Some("Every minute".to_owned()),
        step if step.starts_with("*/") => match step[2..].parse::<u32>() {
            Ok(1) => Some("Every minute".to_owned()),
            Ok(n) => Some(format!("Every {n} minutes")),
            Err(_) => Some("On a custom schedule".to_owned()),
        },
        _ => Some("On a custom schedule".to_owned()),
    }
}

async fn present(monitor: &UptimeMonitor) -> laravel::Result<Value> {
    Ok(json!({
        "id": monitor.id,
        "name": monitor.name,
        "state": monitor.state(),
        "status": monitor.status,
        "target": monitor.target,
        "domain": uptime::domain(monitor),
        "interval": interval_label(monitor.interval.as_deref()),
        "downSince": uptime::down_since(monitor).await?,
        "statusSince": monitor.status_since,
        "uptime24h": uptime::uptime(monitor.id, 24).await?.pct,
    }))
}

fn event_json(event: &UptimeEvent, name: Option<&str>) -> Value {
    json!({
        "id": event.id,
        "monitor": name,
        "status": event.status,
        "operational": event.operational,
        "offline": event.offline,
        "cause": uptime::cause(event.root_cause.as_deref()),
        "startedAt": event.started_at,
        "endedAt": event.ended_at,
        "reported": event.alerted_at.is_some(),
    })
}

async fn detail(id: u64) -> laravel::Result<Value> {
    let Some(monitor) = UptimeMonitor::find(id).await? else {
        laravel::abort!(404);
    };
    let tz = crate::settings::timezone().await?;
    let mut windows = Vec::new();
    for (label, hours) in [("24 hours", 24), ("7 days", 168), ("30 days", 720), ("90 days", 2160)] {
        let window = uptime::uptime(monitor.id, hours).await?;
        windows.push(
            json!({ "label": label, "pct": window.pct, "outages": window.outages, "downSeconds": window.down_seconds }),
        );
    }
    let days: Vec<Value> = uptime::daily(monitor.id, 90, &tz)
        .await?
        .into_iter()
        .map(|day| json!({ "date": day.date, "pct": day.pct, "outages": day.outages, "downSeconds": day.down_seconds, "offline": day.offline }))
        .collect();
    let events: Vec<Value> = UptimeEvent::query()
        .filter(UptimeEvent::uptime_monitor_id.eq(monitor.id))
        .order_by(UptimeEvent::started_at.desc())
        .limit(DETAIL_EVENTS)
        .get()
        .await?
        .iter()
        .map(|event| event_json(event, None))
        .collect();
    Ok(json!({
        "monitor": present(&monitor).await?,
        "kind": monitor.kind,
        "link": client::monitor_link(&uptime::config(), &monitor.external_id),
        "windows": windows,
        "days": days,
        "events": events,
    }))
}

#[laravel::query]
pub struct ServiceFilters {
    monitor: Option<u64>,
}

pub async fn index(Query(filters): Query<ServiceFilters>) -> laravel::Result<Page> {
    let config = uptime::config();
    let state = uptime::state().await?;
    let now = laravel::now().timestamp();
    let board = uptime::board().await?;
    let mut monitors = Vec::with_capacity(board.len());
    for monitor in &board {
        monitors.push(present(monitor).await?);
    }
    let count = |wanted: MonitorState| board.iter().filter(|monitor| monitor.state() == wanted).count();
    let stale = state
        .ok_at
        .is_none_or(|ok| now.duration_since(ok).as_secs() > uptime::STALE_SECONDS);

    let recent_rows = UptimeEvent::query()
        .order_by(UptimeEvent::started_at.desc())
        .limit(RECENT_LIMIT)
        .get()
        .await?;
    let mut recent = Vec::with_capacity(recent_rows.len());
    for event in &recent_rows {
        let name = board
            .iter()
            .find(|monitor| monitor.id == event.uptime_monitor_id)
            .map(|monitor| monitor.name.clone());
        recent.push(event_json(event, name.as_deref()));
    }
    let detail = match filters.monitor {
        Some(id) => Some(detail(id).await?),
        None => None,
    };

    Ok(inertia::render(
        "Services/Index",
        props! {
            configured => config.configured(),
            oneuptime => config.configured().then(|| config.base()),
            sync => json!({
                "okAt": state.ok_at,
                "attemptedAt": state.attempted_at,
                "error": state.error,
                "stale": config.configured() && stale,
            }),
            counts => json!({
                "offline": count(MonitorState::Offline),
                "degraded": count(MonitorState::Degraded),
                "online": count(MonitorState::Online),
                "paused": count(MonitorState::Paused),
            }),
            monitors => monitors,
            recent => recent,
            detail => detail,
            timezone => crate::settings::get_str("general.timezone").await?,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedules_read_as_plain_words() {
        assert_eq!(interval_label(Some("* * * * *")).as_deref(), Some("Every minute"));
        assert_eq!(interval_label(Some("*/5 * * * *")).as_deref(), Some("Every 5 minutes"));
        assert_eq!(
            interval_label(Some("0 3 * * *")).as_deref(),
            Some("On a custom schedule")
        );
        assert_eq!(interval_label(None), None);
    }
}
