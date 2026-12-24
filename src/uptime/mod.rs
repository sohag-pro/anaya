//! Services: a mirror of the owner's OneUptime monitors and their status timeline. Every minute
//! the sync copies both, and flags each new status period for the next digest. Nothing is sent
//! per event, and a monitor seen for the first time is recorded without any flags.

use std::collections::{HashMap, HashSet};

use laravel::model::{create, update};
use laravel::time::tz::TimeZone;
use laravel::time::{Timestamp, ToSpan};

use crate::config::uptime::Uptime;
use crate::models::{AlertKind, MonitorState, UptimeEvent, UptimeMonitor, UptimeSync};

pub mod client;
pub mod digest;

pub const NOT_CONFIGURED: &str = "OneUptime isn't set up.";
const ERROR_MAX: usize = 240;
const CAUSE_MAX: usize = 2_000;
/// Re-read rows changed this long before the cursor, so one updated in the same millisecond is not lost.
const CURSOR_OVERLAP_MINUTES: i64 = 2;
/// A monitor drops off the board when the last sync that saw it is this much older than the newest.
const BOARD_MINUTES: i64 = 5;
/// After this long without a good sync, the screen says the data may be out of date.
pub const STALE_SECONDS: i64 = 180;

pub fn config() -> Uptime {
    let app = laravel::config();
    app.section::<Uptime>().clone()
}

/// The single row that remembers the sync, made on first use.
pub async fn state() -> laravel::Result<UptimeSync> {
    if let Some(row) = UptimeSync::query().order_by(UptimeSync::id).first().await? {
        return Ok(row);
    }
    create!(UptimeSync {}).await
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    pub monitors: usize,
    pub events: usize,
    pub flagged: usize,
}

fn clip(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// Copies monitors and timeline rows from OneUptime. The inner error is a OneUptime failure,
/// already saved for the screen; the outer one is a database failure.
pub async fn sync() -> laravel::Result<Result<Counts, String>> {
    let config = config();
    if !config.configured() {
        return Ok(Err(NOT_CONFIGURED.to_owned()));
    }
    let mut state = state().await?;
    let now = laravel::now().timestamp();
    let since = state
        .cursor_ms
        .and_then(|ms| Timestamp::from_millisecond(ms).ok())
        .map(|cursor| cursor - CURSOR_OVERLAP_MINUTES.minutes());
    let fetched = match client::monitors(&config).await {
        Ok(monitors) => match client::timeline(&config, since).await {
            Ok(events) => Ok((monitors, events)),
            Err(error) => Err(error),
        },
        Err(error) => Err(error),
    };
    let (monitors, events) = match fetched {
        Ok(fetched) => fetched,
        Err(error) => {
            update!(state {
                attempted_at: Some(now),
                error: Some(clip(&error, ERROR_MAX)),
            })
            .await?;
            return Ok(Err(error));
        }
    };

    // Monitors that already have history may raise flags; new ones are baselined quietly.
    let mut tracked: HashSet<u64> = HashSet::new();
    let mut by_external: HashMap<String, UptimeMonitor> = HashMap::new();
    for incoming in &monitors {
        let existing = UptimeMonitor::query()
            .filter(UptimeMonitor::external_id.eq(incoming.id.clone()))
            .first()
            .await?;
        let row = match existing {
            Some(mut row) => {
                update!(row {
                    name: incoming.name.clone(),
                    kind: incoming.kind.clone(),
                    target: incoming.target.clone(),
                    interval: incoming.interval.clone(),
                    status: incoming.status.clone(),
                    operational: incoming.operational,
                    offline: incoming.offline,
                    paused: incoming.paused,
                    last_seen_at: now,
                })
                .await?;
                row
            }
            None => {
                create!(UptimeMonitor {
                    external_id: incoming.id.clone(),
                    name: incoming.name.clone(),
                    kind: incoming.kind.clone(),
                    target: incoming.target.clone(),
                    interval: incoming.interval.clone(),
                    status: incoming.status.clone(),
                    operational: incoming.operational,
                    offline: incoming.offline,
                    paused: incoming.paused,
                    last_seen_at: now,
                })
                .await?
            }
        };
        if UptimeEvent::query()
            .filter(UptimeEvent::uptime_monitor_id.eq(row.id))
            .count()
            .await?
            > 0
        {
            tracked.insert(row.id);
        }
        by_external.insert(incoming.id.clone(), row);
    }
    // Deleted in OneUptime means gone here, history too. Never on an empty list, so a hiccup can't wipe the board.
    if !by_external.is_empty() {
        let keep: Vec<String> = by_external.keys().cloned().collect();
        for gone in UptimeMonitor::query()
            .filter(UptimeMonitor::external_id.is_not_in(keep))
            .get()
            .await?
        {
            gone.delete().await?;
        }
    }

    let mut cursor = state.cursor_ms.unwrap_or(0);
    let mut fresh: Vec<UptimeEvent> = Vec::new();
    for incoming in &events {
        cursor = cursor.max(incoming.updated_at.as_millisecond());
        let monitor_id = match by_external.get(&incoming.monitor_id) {
            Some(monitor) => monitor.id,
            None => match UptimeMonitor::query()
                .filter(UptimeMonitor::external_id.eq(incoming.monitor_id.clone()))
                .first()
                .await?
            {
                Some(monitor) => monitor.id,
                None => continue,
            },
        };
        let cause = incoming.root_cause.as_deref().map(|cause| clip(cause, CAUSE_MAX));
        let existing = UptimeEvent::query()
            .filter(UptimeEvent::external_id.eq(incoming.id.clone()))
            .first()
            .await?;
        match existing {
            Some(mut row) => {
                update!(row {
                    uptime_monitor_id: monitor_id,
                    status: incoming.status.clone(),
                    operational: incoming.operational,
                    offline: incoming.offline,
                    root_cause: cause,
                    started_at: incoming.started_at,
                    ended_at: incoming.ended_at,
                })
                .await?;
            }
            None => {
                let row = create!(UptimeEvent {
                    external_id: incoming.id.clone(),
                    uptime_monitor_id: monitor_id,
                    status: incoming.status.clone(),
                    operational: incoming.operational,
                    offline: incoming.offline,
                    root_cause: cause,
                    started_at: incoming.started_at,
                    ended_at: incoming.ended_at,
                })
                .await?;
                if tracked.contains(&monitor_id) {
                    fresh.push(row);
                }
            }
        }
    }

    for monitor in by_external.values_mut() {
        let open = UptimeEvent::query()
            .filter(UptimeEvent::uptime_monitor_id.eq(monitor.id))
            .filter(UptimeEvent::ended_at.is_null())
            .order_by(UptimeEvent::started_at.desc())
            .first()
            .await?;
        let latest = match open {
            Some(open) => Some(open),
            None => {
                UptimeEvent::query()
                    .filter(UptimeEvent::uptime_monitor_id.eq(monitor.id))
                    .order_by(UptimeEvent::started_at.desc())
                    .first()
                    .await?
            }
        };
        if let Some(latest) = latest
            && monitor.status_since != Some(latest.started_at)
        {
            update!(monitor {
                status_since: Some(latest.started_at)
            })
            .await?;
        }
    }

    fresh.sort_by_key(|event| event.started_at);
    let mut flagged = 0;
    for mut event in fresh {
        if let Some(kind) = classify(&event, &config, &state).await? {
            update!(event { alert_kind: Some(kind) }).await?;
            flagged += 1;
        }
    }

    update!(state {
        cursor_ms: (cursor > 0).then_some(cursor),
        attempted_at: Some(now),
        ok_at: Some(now),
        error: None::<String>,
    })
    .await?;
    Ok(Ok(Counts {
        monitors: monitors.len(),
        events: events.len(),
        flagged,
    }))
}

fn host(url: &str) -> Option<String> {
    url::Url::parse(url).ok()?.host_str().map(str::to_ascii_lowercase)
}

/// Does this monitor watch Anaya itself?
pub fn watches_self(monitor: &UptimeMonitor) -> bool {
    let own = host(&laravel::url::to("/"));
    let watched = monitor.target.as_deref().and_then(host);
    own.is_some() && own == watched
}

/// Whether a brand-new status period belongs in the next digest, and why.
async fn classify(event: &UptimeEvent, config: &Uptime, state: &UptimeSync) -> laravel::Result<Option<AlertKind>> {
    let Some(monitor) = UptimeMonitor::find(event.uptime_monitor_id).await? else {
        return Ok(None);
    };
    // During a deploy Anaya's own monitor goes 503 by design: record it, don't report it.
    if watches_self(&monitor)
        && let (Some(from), Some(until)) = (state.quiet_from, state.quiet_until)
        && event.started_at >= from
        && event.started_at <= until
    {
        return Ok(None);
    }
    let earlier = || {
        UptimeEvent::query()
            .filter(UptimeEvent::uptime_monitor_id.eq(event.uptime_monitor_id))
            .filter(UptimeEvent::started_at.lt(event.started_at))
            .filter(UptimeEvent::id.ne(event.id))
    };
    let previous = earlier().order_by(UptimeEvent::started_at.desc()).first().await?;

    if event.operational {
        let Some(previous) = previous else { return Ok(None) };
        if previous.operational {
            return Ok(None);
        }
        // Back up is worth saying only when the outage itself was reported; a blip already told it all.
        let last_up = earlier()
            .filter(UptimeEvent::operational.eq(true))
            .order_by(UptimeEvent::started_at.desc())
            .first()
            .await?
            .map(|up| up.started_at);
        let mut announced = earlier()
            .filter(UptimeEvent::operational.eq(false))
            .filter(UptimeEvent::alert_kind.is_in([AlertKind::Down, AlertKind::Degraded, AlertKind::Shift]));
        if let Some(last_up) = last_up {
            announced = announced.filter(UptimeEvent::started_at.gt(last_up));
        }
        return Ok((announced.count().await? > 0).then_some(AlertKind::Up));
    }
    if !event.offline && !config.alert_degraded {
        return Ok(None);
    }
    Ok(Some(if event.ended_at.is_some() {
        AlertKind::Blip
    } else if previous.is_some_and(|previous| !previous.operational) {
        AlertKind::Shift
    } else if event.offline {
        AlertKind::Down
    } else {
        AlertKind::Degraded
    }))
}

/// Mutes Anaya's own monitor from a minute ago for `minutes`, around a deploy.
pub async fn quiet_self(minutes: i64) -> laravel::Result<Timestamp> {
    let now = laravel::now().timestamp();
    let until = now + minutes.max(1).minutes();
    let mut state = state().await?;
    update!(state {
        quiet_from: Some(now - 1.minute()),
        quiet_until: Some(until),
    })
    .await?;
    Ok(until)
}

/// Monitors the latest sync saw, worst first. Deleted ones keep their history but leave the board.
pub async fn board() -> laravel::Result<Vec<UptimeMonitor>> {
    let Some(newest) = UptimeMonitor::query()
        .order_by(UptimeMonitor::last_seen_at.desc())
        .first()
        .await?
    else {
        return Ok(Vec::new());
    };
    let mut monitors = UptimeMonitor::query()
        .filter(UptimeMonitor::last_seen_at.ge(newest.last_seen_at - BOARD_MINUTES.minutes()))
        .get()
        .await?;
    monitors.sort_by_key(|monitor| (monitor.state().rank(), monitor.name.to_lowercase()));
    Ok(monitors)
}

/// The sidebar badge: monitors on the board that are offline or degraded.
pub async fn attention() -> laravel::Result<usize> {
    Ok(board()
        .await?
        .iter()
        .filter(|monitor| matches!(monitor.state(), MonitorState::Offline | MonitorState::Degraded))
        .count())
}

/// The root domain a monitor watches, for grouping: the last two labels of its host.
pub fn domain(monitor: &UptimeMonitor) -> String {
    let Some(host) = monitor
        .target
        .as_deref()
        .and_then(|target| host(target).or_else(|| host(&format!("https://{target}"))))
    else {
        return "Other".to_owned();
    };
    if host.parse::<std::net::IpAddr>().is_ok() {
        return host;
    }
    let labels: Vec<&str> = host.split('.').collect();
    labels[labels.len().saturating_sub(2)..].join(".")
}

/// A status period: when it started and, unless it is still going, when it ended.
pub type Period = (Timestamp, Option<Timestamp>);

pub fn period(event: &UptimeEvent) -> Period {
    (event.started_at, event.ended_at)
}

/// Seconds of `[from, to]` that a status period covers. An open period runs to now.
pub fn seconds_within(period: Period, from: Timestamp, to: Timestamp, now: Timestamp) -> i64 {
    let start = period.0.max(from);
    let end = period.1.unwrap_or(now).min(to);
    if end <= start {
        0
    } else {
        end.duration_since(start).as_secs()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    /// None before any history.
    pub pct: Option<f64>,
    pub down_seconds: i64,
    pub outages: usize,
}

fn round(value: f64, places: i32) -> f64 {
    let factor = 10_f64.powi(places);
    (value * factor).round() / factor
}

/// Uptime over `[from, to]` from the non-operational periods that overlap it. Degraded counts as down.
pub fn window(down: &[Period], from: Timestamp, to: Timestamp, now: Timestamp, places: i32) -> Window {
    let length = to.duration_since(from).as_secs().max(1);
    let hits: Vec<i64> = down
        .iter()
        .map(|period| seconds_within(*period, from, to, now))
        .filter(|seconds| *seconds > 0)
        .collect();
    let down_seconds = hits.iter().sum::<i64>().min(length);
    Window {
        pct: Some(round(100.0 * (1.0 - down_seconds as f64 / length as f64), places)),
        down_seconds,
        outages: hits.len(),
    }
}

/// When the monitor's history begins.
pub async fn history_start(monitor_id: u64) -> laravel::Result<Option<Timestamp>> {
    Ok(UptimeEvent::query()
        .filter(UptimeEvent::uptime_monitor_id.eq(monitor_id))
        .order_by(UptimeEvent::started_at)
        .first()
        .await?
        .map(|event| event.started_at))
}

/// Non-operational periods that touch `[from, now]`.
pub async fn down_periods(monitor_id: u64, from: Timestamp) -> laravel::Result<Vec<UptimeEvent>> {
    let periods = UptimeEvent::query()
        .filter(UptimeEvent::uptime_monitor_id.eq(monitor_id))
        .filter(UptimeEvent::operational.eq(false))
        .get()
        .await?;
    Ok(periods
        .into_iter()
        .filter(|event| event.ended_at.is_none_or(|ended| ended >= from))
        .collect())
}

/// Uptime over the last `hours`, bounded by the start of history.
pub async fn uptime(monitor_id: u64, hours: i64) -> laravel::Result<Window> {
    let now = laravel::now().timestamp();
    let Some(start) = history_start(monitor_id).await? else {
        return Ok(Window {
            pct: None,
            down_seconds: 0,
            outages: 0,
        });
    };
    let from = (now - hours.hours()).max(start);
    let down: Vec<Period> = down_periods(monitor_id, from).await?.iter().map(period).collect();
    Ok(window(&down, from, now, now, 3))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    pub date: String,
    pub pct: Option<f64>,
    pub down_seconds: i64,
    pub outages: usize,
    pub offline: bool,
}

/// Per-day uptime for the last `days` days in the owner's timezone, oldest first.
pub async fn daily(monitor_id: u64, days: i64, tz: &TimeZone) -> laravel::Result<Vec<Day>> {
    let now = laravel::now().timestamp();
    let start = history_start(monitor_id).await?;
    let today = now.to_zoned_datetime(tz.clone()).date();
    let first = today
        .checked_sub((days - 1).days())
        .map_err(|error| laravel::Error::msg(error.to_string()))?;
    let first_at = first
        .to_zoned_datetime(tz.clone())
        .map_err(|error| laravel::Error::msg(error.to_string()))?
        .timestamp();
    let down = down_periods(monitor_id, first_at).await?;
    let periods: Vec<Period> = down.iter().map(period).collect();
    let mut out = Vec::new();
    let mut date = first;
    while date <= today {
        let day_start = date
            .to_zoned_datetime(tz.clone())
            .map_err(|error| laravel::Error::msg(error.to_string()))?
            .timestamp();
        let next = date
            .tomorrow()
            .map_err(|error| laravel::Error::msg(error.to_string()))?;
        let day_end = next
            .to_zoned_datetime(tz.clone())
            .map_err(|error| laravel::Error::msg(error.to_string()))?
            .timestamp()
            .min(now);
        match start {
            Some(start) if day_end > start => {
                let from = day_start.max(start);
                let hit: Vec<&UptimeEvent> = down
                    .iter()
                    .filter(|event| seconds_within(period(event), from, day_end, now) > 0)
                    .collect();
                let measured = window(&periods, from, day_end, now, 2);
                out.push(Day {
                    date: date.to_string(),
                    pct: measured.pct,
                    down_seconds: measured.down_seconds,
                    outages: hit.len(),
                    offline: hit.iter().any(|event| event.offline),
                });
            }
            _ => out.push(Day {
                date: date.to_string(),
                pct: None,
                down_seconds: 0,
                outages: 0,
                offline: false,
            }),
        }
        date = next;
    }
    Ok(out)
}

/// When the current bad stretch began: the first non-operational period after the last good one.
pub async fn down_since(monitor: &UptimeMonitor) -> laravel::Result<Option<Timestamp>> {
    if monitor.operational {
        return Ok(None);
    }
    let last_up = UptimeEvent::query()
        .filter(UptimeEvent::uptime_monitor_id.eq(monitor.id))
        .filter(UptimeEvent::operational.eq(true))
        .order_by(UptimeEvent::started_at.desc())
        .first()
        .await?
        .map(|event| event.started_at);
    let mut query = UptimeEvent::query()
        .filter(UptimeEvent::uptime_monitor_id.eq(monitor.id))
        .filter(UptimeEvent::operational.eq(false));
    if let Some(last_up) = last_up {
        query = query.filter(UptimeEvent::started_at.gt(last_up));
    }
    Ok(query
        .order_by(UptimeEvent::started_at)
        .first()
        .await?
        .map(|event| event.started_at)
        .or(monitor.status_since))
}

/// The readable cause from OneUptime's markdown root cause.
pub fn cause(root_cause: Option<&str>) -> Option<String> {
    let text = root_cause?;
    if text.to_lowercase().contains("created when the monitor was created") {
        return None;
    }
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    let field = |label: &str| {
        lines.iter().find_map(|line| {
            let rest = line.strip_prefix(label)?;
            let value = rest.trim_start_matches([':', '*', ' ']).trim();
            (!value.is_empty()).then(|| value.to_owned())
        })
    };
    if let Some(cause) = field("**Cause**") {
        return Some(cause);
    }
    if let Some(met) = field("**Filter Conditions Met**")
        && !met.eq_ignore_ascii_case("all filters met")
    {
        return Some(met);
    }
    lines
        .iter()
        .find(|line| {
            !line.starts_with("Created because")
                && !line.contains("Criteria Name")
                && !line.starts_with("**Filter Conditions Met**")
        })
        .map(|line| line.trim_matches(['*', '-', ' ']).to_owned())
        .filter(|line| !line.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn period(start: &str, end: Option<&str>) -> Period {
        (start.parse().unwrap(), end.map(|end| end.parse().unwrap()))
    }

    #[test]
    fn a_window_counts_only_the_overlap_and_open_periods_run_to_now() {
        let from: Timestamp = "2027-01-10T00:00:00Z".parse().unwrap();
        let to: Timestamp = "2027-01-11T00:00:00Z".parse().unwrap();
        let down = [
            period("2027-01-09T23:30:00Z", Some("2027-01-10T00:36:00Z")),
            period("2027-01-10T23:48:00Z", None),
        ];
        let result = window(&down, from, to, to, 3);
        assert_eq!(result.down_seconds, 36 * 60 + 12 * 60);
        assert_eq!(result.outages, 2);
        assert_eq!(result.pct, Some(96.667));
    }

    #[test]
    fn causes_come_from_the_markdown() {
        assert_eq!(
            cause(Some("**Cause**: Response status code 503\n**Criteria Name**: offline")).as_deref(),
            Some("Response status code 503")
        );
        assert_eq!(
            cause(Some("**Filter Conditions Met**: All filters met\nTimeout after 30 s")).as_deref(),
            Some("Timeout after 30 s")
        );
        assert_eq!(cause(Some("Status created when the monitor was created.")), None);
        assert_eq!(cause(None), None);
    }
}
