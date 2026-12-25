//! The subscription's plan-limit windows: the five-hour session, the week, each model's week and
//! the month's extra spend. A probe reads them every minute without sending a prompt, keeps a
//! sample per window for the burn rate, logs each time a window reaches 100%, and answers
//! [`allow`] for background work before it spends.

use laravel::db;
use laravel::queue::{Queueable, job};
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::login::{self, Login};
use super::{Purpose, billing, cli, output, state};
use crate::config::claude::Claude;

/// Days a sample is kept.
pub const SAMPLE_DAYS: i64 = 35;
/// Days a hit stays in the log.
pub const HIT_DAYS: i64 = 365;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Session,
    Weekly,
    Spend,
}

impl Kind {
    /// How long one cycle lasts, for the forecast. Spend windows have none.
    fn hours(self) -> Option<f64> {
        match self {
            Self::Session => Some(5.0),
            Self::Weekly => Some(168.0),
            Self::Spend => None,
        }
    }
}

/// One window as the probe read it. `used` is a percent from 0 to 100.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Window {
    pub id: String,
    pub label: String,
    pub kind: Kind,
    pub used: f64,
    pub resets_at: Option<Timestamp>,
}

/// The newest reading. On a failed probe the last good windows stay, marked stale.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub ok: bool,
    /// `not_configured`, `probe_failed`, `unavailable` or `logged_out` when the probe failed.
    pub reason: Option<String>,
    pub error: Option<String>,
    pub stale: bool,
    pub checked_at: Option<Timestamp>,
    pub last_ok_at: Option<Timestamp>,
    pub subscription: Option<String>,
    pub windows: Vec<Window>,
}

fn now() -> Timestamp {
    laravel::now().timestamp()
}

fn clamp(value: f64) -> f64 {
    (value.clamp(0.0, 100.0) * 10.0).round() / 10.0
}

fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

fn instant(value: &Value) -> Option<Timestamp> {
    match value {
        Value::String(text) if !text.is_empty() => text.parse::<Timestamp>().ok(),
        Value::Number(n) => n.as_i64().and_then(|seconds| Timestamp::from_second(seconds).ok()),
        _ => None,
    }
}

fn window(id: String, label: String, kind: Kind, raw: &Value) -> Option<Window> {
    let used = number(&raw["utilization"])?;
    Some(Window {
        id,
        label,
        kind,
        used: clamp(used),
        resets_at: instant(&raw["resets_at"]),
    })
}

fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_matches('_').to_owned()
}

/// Turns the probe's `rate_limits` into windows: session first, then the week, each model's week,
/// and the month's extra spend when extra usage is on.
pub fn normalize(limits: &Value) -> Vec<Window> {
    let mut windows = Vec::new();
    if let Some(w) = window("session".into(), "Session".into(), Kind::Session, &limits["five_hour"]) {
        windows.push(w);
    }
    if let Some(w) = window("weekly".into(), "Weekly".into(), Kind::Weekly, &limits["seven_day"]) {
        windows.push(w);
    }
    for scoped in limits["model_scoped"].as_array().into_iter().flatten() {
        let name = scoped["display_name"].as_str().unwrap_or("").trim();
        if name.is_empty() {
            continue;
        }
        if let Some(w) = window(
            format!("weekly_{}", slug(name)),
            format!("Weekly, {name}"),
            Kind::Weekly,
            scoped,
        ) {
            windows.push(w);
        }
    }
    let extra = &limits["extra_usage"];
    if extra["is_enabled"].as_bool().unwrap_or(false) {
        let used = match (number(&extra["used_credits"]), number(&extra["monthly_limit"])) {
            (Some(used), Some(limit)) if limit > 0.0 => Some(used / limit * 100.0),
            _ => number(&extra["utilization"]),
        };
        if let Some(used) = used {
            windows.push(Window {
                id: "monthly_spend".into(),
                label: "Monthly spend".into(),
                kind: Kind::Spend,
                used: clamp(used),
                resets_at: None,
            });
        }
    }
    windows
}

pub async fn snapshot() -> laravel::Result<Option<Snapshot>> {
    state::get(state::LIMITS).await
}

fn failure(reason: &str, error: Option<String>, previous: Option<Snapshot>) -> Snapshot {
    let previous = previous.unwrap_or_default();
    Snapshot {
        ok: false,
        reason: Some(reason.to_owned()),
        error: error.map(|e| e.chars().take(200).collect()),
        stale: !previous.windows.is_empty(),
        checked_at: Some(now()),
        last_ok_at: previous.last_ok_at,
        subscription: previous.subscription,
        windows: previous.windows,
    }
}

/// Reads the windows, stores the snapshot, samples and hits, and keeps the limits login's state.
pub async fn probe() -> laravel::Result<Snapshot> {
    let config = super::config();
    let previous = snapshot().await?;
    let snap = read(&config, previous).await?;
    state::put(state::LIMITS, &snap).await?;
    Ok(snap)
}

async fn read(config: &Claude, previous: Option<Snapshot>) -> laravel::Result<Snapshot> {
    if !config.limits_configured() {
        return Ok(failure("not_configured", None, previous));
    }
    let cli = laravel::resolve::<dyn cli::Cli>().await?;
    let raw = match cli.probe_limits(config).await {
        Ok(out) => serde_json::from_str::<Value>(out.trim())
            .unwrap_or_else(|_| serde_json::json!({ "ok": false, "error": out.trim() })),
        Err(error) => serde_json::json!({ "ok": false, "error": error }),
    };
    if !raw["ok"].as_bool().unwrap_or(false) {
        let error = raw["error"].as_str().map(str::to_owned);
        return Ok(failure("probe_failed", error, previous));
    }
    let windows = if raw["rate_limits_available"].as_bool().unwrap_or(false) && raw["rate_limits"].is_object() {
        normalize(&raw["rate_limits"])
    } else {
        Vec::new()
    };
    if windows.is_empty() {
        let status = cli
            .auth_status(config)
            .await
            .ok()
            .and_then(|out| output::logged_in(&out));
        return Ok(match status {
            Some(false) => {
                login::logged_out(Login::Limits, "claude auth status says the login is gone").await?;
                failure("logged_out", None, previous)
            }
            Some(true) => {
                login::logged_in(Login::Limits).await?;
                failure("unavailable", None, previous)
            }
            None => failure("unavailable", None, previous),
        });
    }
    let at = now();
    record(&windows, at).await?;
    login::logged_in(Login::Limits).await?;
    Ok(Snapshot {
        ok: true,
        reason: None,
        error: None,
        stale: false,
        checked_at: Some(at),
        last_ok_at: Some(at),
        subscription: raw["subscription_type"].as_str().map(str::to_owned),
        windows,
    })
}

/// Keeps one sample per window, opens a hit when a window reaches 100% and closes it when the
/// window drops back.
async fn record(windows: &[Window], at: Timestamp) -> laravel::Result<()> {
    for w in windows {
        let (id, label, used, resets_at) = (&w.id, &w.label, w.used, w.resets_at);
        db::query!(
            "INSERT INTO claude_limit_samples (window_id, label, used, resets_at, sampled_at)
             VALUES ({id}, {label}, {used}, {resets_at}, {at})"
        )
        .insert()
        .await?;
        let open = db::query!("SELECT id FROM claude_limit_hits WHERE window_id = {id} AND recovered_at IS NULL ORDER BY hit_at DESC LIMIT 1")
            .select()
            .await?;
        let open: Option<i64> = open.first().and_then(|row| row.try_get("id").ok());
        match open {
            None if used >= 100.0 => {
                db::query!(
                    "INSERT INTO claude_limit_hits (window_id, label, hit_at, resets_at) VALUES ({id}, {label}, {at}, {resets_at})"
                )
                .insert()
                .await?;
                tell_about_hit(w).await;
            }
            Some(hit) if used < 100.0 => {
                db::query!("UPDATE claude_limit_hits SET recovered_at = {at} WHERE id = {hit}")
                    .statement()
                    .await?;
            }
            _ => {}
        }
    }
    Ok(())
}

async fn tell_about_hit(window: &Window) {
    if !crate::settings::get_bool("claude.alerts").await.unwrap_or(true) {
        return;
    }
    let Ok(Some(owner)) = crate::internet::alerts::owner().await else {
        return;
    };
    let resets = match (window.resets_at, crate::settings::timezone().await) {
        (Some(at), Ok(zone)) => format!(" It resets {}.", at.to_zoned_datetime(zone).strftime("%a %-I:%M %p")),
        _ => String::new(),
    };
    let notification = crate::push::Notification::new(
        format!("Claude limit reached: {}", window.label.to_lowercase()),
        format!("Background Claude work waits until the window resets.{resets}"),
        "/settings/claude",
    )
    .tag("claude-limit", &window.id);
    crate::push::notify(owner.id, &notification).await;
}

/// Refreshes the limits on the queue, for the Check now button and a login re-check.
#[derive(Queueable)]
pub struct RefreshLimits {}

#[job(tries = 1, timeout = 120.seconds())]
impl RefreshLimits {
    async fn handle(self) -> laravel::Result<()> {
        probe().await.map(|_| ())
    }
}

/// Deletes old samples, hits and usage rows.
pub async fn prune() -> laravel::Result<()> {
    let config = super::config();
    let at = now();
    let samples = at - (SAMPLE_DAYS * 24).hours();
    let hits = at - (HIT_DAYS * 24).hours();
    let usage = at - (config.usage_retention_days.max(1) * 24).hours();
    db::query!("DELETE FROM claude_limit_samples WHERE sampled_at < {samples}")
        .statement()
        .await?;
    db::query!("DELETE FROM claude_limit_hits WHERE hit_at < {hits}")
        .statement()
        .await?;
    db::query!("DELETE FROM claude_usage_events WHERE created_at < {usage}")
        .statement()
        .await?;
    Ok(())
}

/// Where a window is heading before it resets.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Forecast {
    /// At 100% already.
    Maxed,
    /// Projected to reach 100% before the reset.
    Hit {
        #[serde(rename = "eta")]
        eta: Timestamp,
        #[serde(rename = "ratePerHour")]
        rate_per_hour: f64,
    },
    /// Projected to land below 100% at the reset.
    Safe {
        #[serde(rename = "atReset")]
        at_reset: f64,
        #[serde(rename = "ratePerHour")]
        rate_per_hour: f64,
    },
    Unknown,
}

/// One past reading of a window: `used`, the reset it pointed at, and when it was read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub used: f64,
    pub resets_at: Option<Timestamp>,
    pub at: Timestamp,
}

fn hours_between(from: Timestamp, to: Timestamp) -> f64 {
    (to.as_second() - from.as_second()) as f64 / 3600.0
}

/// The burn rate from this cycle's recent samples (a least-squares slope), or the cycle's average
/// once 15 minutes have passed, projected to the reset.
pub fn forecast(window: &Window, samples: &[Sample], at: Timestamp) -> Forecast {
    if window.used >= 100.0 {
        return Forecast::Maxed;
    }
    let (Some(length), Some(resets_at)) = (window.kind.hours(), window.resets_at) else {
        return Forecast::Unknown;
    };
    if resets_at <= at {
        return Forecast::Unknown;
    }
    // Hours of samples the slope reads, and the least span they must cover.
    let (lookback, span) = match window.kind {
        Kind::Session => (1.0, 5.0 / 60.0),
        _ => (12.0, 0.5),
    };
    let recent: Vec<&Sample> = samples
        .iter()
        .filter(|s| {
            s.resets_at
                .is_some_and(|r| (r.as_second() - resets_at.as_second()).abs() <= 300)
                && hours_between(s.at, at) <= lookback
                && s.at <= at
        })
        .collect();
    let mut rate = None;
    if recent.len() >= 2 {
        let first = recent.iter().map(|s| s.at).min().unwrap();
        let last = recent.iter().map(|s| s.at).max().unwrap();
        if hours_between(first, last) >= span {
            let xs: Vec<f64> = recent.iter().map(|s| hours_between(first, s.at)).collect();
            let ys: Vec<f64> = recent.iter().map(|s| s.used).collect();
            let n = xs.len() as f64;
            let (mx, my) = (xs.iter().sum::<f64>() / n, ys.iter().sum::<f64>() / n);
            let num: f64 = xs.iter().zip(&ys).map(|(x, y)| (x - mx) * (y - my)).sum();
            let den: f64 = xs.iter().map(|x| (x - mx).powi(2)).sum();
            if den > 0.0 {
                rate = Some(num / den);
            }
        }
    }
    if rate.is_none() {
        let opened = resets_at.as_second() as f64 / 3600.0 - length;
        let elapsed = at.as_second() as f64 / 3600.0 - opened;
        if elapsed >= 0.25 {
            rate = Some(window.used / elapsed);
        }
    }
    let Some(rate) = rate else {
        return Forecast::Unknown;
    };
    let left = hours_between(at, resets_at);
    if rate < 0.01 {
        return Forecast::Safe {
            at_reset: window.used,
            rate_per_hour: rate.max(0.0),
        };
    }
    let to_full = (100.0 - window.used) / rate;
    if to_full < left {
        Forecast::Hit {
            eta: Timestamp::from_second(at.as_second() + (to_full * 3600.0) as i64).unwrap_or(resets_at),
            rate_per_hour: rate,
        }
    } else {
        Forecast::Safe {
            at_reset: clamp(window.used + rate * left),
            rate_per_hour: rate,
        }
    }
}

/// The samples of one window since `since`, oldest first.
pub async fn samples(window_id: &str, since: Timestamp) -> laravel::Result<Vec<Sample>> {
    let rows = db::query!(
        "SELECT used, resets_at, sampled_at FROM claude_limit_samples
         WHERE window_id = {window_id} AND sampled_at >= {since} ORDER BY sampled_at"
    )
    .select()
    .await?;
    Ok(rows
        .iter()
        .filter_map(|row| {
            Some(Sample {
                used: row.try_get("used").ok()?,
                resets_at: row.try_get::<Option<Timestamp>>("resets_at").ok().flatten(),
                at: row.try_get("sampled_at").ok()?,
            })
        })
        .collect())
}

/// The percent levels at which background work waits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Levels {
    pub session: f64,
    pub weekly: f64,
}

impl Default for Levels {
    fn default() -> Self {
        Self {
            session: 85.0,
            weekly: 95.0,
        }
    }
}

pub async fn levels() -> laravel::Result<Levels> {
    Ok(Levels {
        session: crate::settings::get_int("claude.session_level").await? as f64,
        weekly: crate::settings::get_int("claude.weekly_level").await? as f64,
    })
}

/// Whether work may spend now.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum Decision {
    Allow,
    /// Wait until the window resets.
    Hold {
        window: String,
        label: String,
        used: f64,
        until: Timestamp,
    },
}

impl Decision {
    pub fn allowed(&self) -> bool {
        matches!(self, Self::Allow)
    }
}

/// The guard, as a pure function. Background work waits from the levels up; any work waits once a
/// window is used up. Nothing waits while the API carries the work, or when the reading is missing,
/// failed or stale, or for a window without a future reset.
pub fn decide(
    purpose: Purpose,
    snapshot: Option<&Snapshot>,
    api_carrying: bool,
    levels: Levels,
    at: Timestamp,
) -> Decision {
    if purpose == Purpose::LoginCheck || api_carrying {
        return Decision::Allow;
    }
    let Some(snapshot) = snapshot.filter(|s| s.ok && !s.stale) else {
        return Decision::Allow;
    };
    let mut hold: Option<&Window> = None;
    for w in &snapshot.windows {
        let Some(resets_at) = w.resets_at.filter(|r| *r > at) else {
            continue;
        };
        let level = match w.kind {
            Kind::Session => levels.session,
            Kind::Weekly => levels.weekly,
            Kind::Spend => continue,
        };
        let trips = w.used >= 100.0 || (purpose.background() && w.used >= level);
        if trips && hold.is_none_or(|h| h.resets_at.is_some_and(|r| r < resets_at)) {
            hold = Some(w);
        }
    }
    match hold {
        Some(w) => Decision::Hold {
            window: w.id.clone(),
            label: w.label.clone(),
            used: w.used,
            until: w.resets_at.unwrap_or(at),
        },
        None => Decision::Allow,
    }
}

/// The guard background work calls before it spends on Claude.
pub async fn allow(purpose: Purpose) -> laravel::Result<Decision> {
    let config = super::config();
    let carrying = billing::api_carrying(&config).await?;
    let snap = snapshot().await?;
    Ok(decide(purpose, snap.as_ref(), carrying, levels().await?, now()))
}

/// Windows used up right now, for the Overview.
pub async fn locked() -> laravel::Result<Vec<Window>> {
    let at = now();
    Ok(snapshot()
        .await?
        .map(|snap| {
            snap.windows
                .into_iter()
                .filter(|w| w.kind != Kind::Spend && w.used >= 100.0 && w.resets_at.is_some_and(|r| r > at))
                .collect()
        })
        .unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn at(seconds: i64) -> Timestamp {
        Timestamp::from_second(seconds).unwrap()
    }

    const NOW: i64 = 1_800_000_000;

    fn session(used: f64, resets_in_hours: f64) -> Window {
        Window {
            id: "session".into(),
            label: "Session".into(),
            kind: Kind::Session,
            used,
            resets_at: Some(at(NOW + (resets_in_hours * 3600.0) as i64)),
        }
    }

    #[test]
    fn the_probe_output_becomes_windows() {
        let raw = json!({
            "five_hour": { "utilization": 42.27, "resets_at": "2027-01-03T10:00:00Z" },
            "seven_day": { "utilization": 130, "resets_at": "2027-01-08T00:00:00+00:00" },
            "model_scoped": [
                { "display_name": "Opus 5", "utilization": 12.5, "resets_at": "2027-01-08T00:00:00Z" },
                { "display_name": "", "utilization": 1 }
            ],
            "extra_usage": { "is_enabled": true, "used_credits": 25, "monthly_limit": 200 }
        });
        let windows = normalize(&raw);
        let ids: Vec<&str> = windows.iter().map(|w| w.id.as_str()).collect();
        assert_eq!(ids, ["session", "weekly", "weekly_opus_5", "monthly_spend"]);
        assert_eq!(windows[0].used, 42.3);
        assert_eq!(windows[1].used, 100.0);
        assert_eq!(windows[2].label, "Weekly, Opus 5");
        assert_eq!(windows[3].used, 12.5);
        assert_eq!(windows[3].kind, Kind::Spend);
        assert_eq!(windows[0].resets_at, "2027-01-03T10:00:00Z".parse().ok());
        assert!(normalize(&json!({ "extra_usage": { "is_enabled": false, "utilization": 5 } })).is_empty());
    }

    #[test]
    fn a_steady_burn_forecasts_a_hit_or_a_safe_landing() {
        let w = session(60.0, 2.0);
        // 10% an hour over the last 30 minutes.
        let samples: Vec<Sample> = (0..=6)
            .map(|i| Sample {
                used: 55.0 + i as f64 * (5.0 / 6.0),
                resets_at: w.resets_at,
                at: at(NOW - 1800 + i * 300),
            })
            .collect();
        match forecast(&w, &samples, at(NOW)) {
            Forecast::Safe {
                at_reset,
                rate_per_hour,
            } => {
                assert!((rate_per_hour - 10.0).abs() < 0.01);
                assert_eq!(at_reset, 80.0);
            }
            other => panic!("{other:?}"),
        }
        let hot = session(90.0, 2.0);
        match forecast(&hot, &samples, at(NOW)) {
            Forecast::Hit { eta, .. } => assert_eq!(eta.as_second(), NOW + 3600),
            other => panic!("{other:?}"),
        }
        assert_eq!(forecast(&session(100.0, 1.0), &[], at(NOW)), Forecast::Maxed);
    }

    #[test]
    fn without_samples_the_cycle_average_stands_in() {
        // Opened 4 hours ago at 40%: 10% an hour, 1 hour left.
        let w = session(40.0, 1.0);
        match forecast(&w, &[], at(NOW)) {
            Forecast::Safe { at_reset, .. } => assert_eq!(at_reset, 50.0),
            other => panic!("{other:?}"),
        }
        // Opened 5 minutes ago: too early to say.
        assert_eq!(forecast(&session(3.0, 4.92), &[], at(NOW)), Forecast::Unknown);
    }

    fn snap(windows: Vec<Window>) -> Snapshot {
        Snapshot {
            ok: true,
            windows,
            ..Snapshot::default()
        }
    }

    #[test]
    fn the_guard_holds_background_work_from_the_levels_up() {
        let levels = Levels::default();
        let busy = snap(vec![session(87.0, 1.0)]);
        let held = decide(Purpose::Review, Some(&busy), false, levels, at(NOW));
        assert!(!held.allowed());
        assert!(decide(Purpose::Assistant, Some(&busy), false, levels, at(NOW)).allowed());
        assert!(
            decide(Purpose::Review, Some(&busy), true, levels, at(NOW)).allowed(),
            "the API carries it"
        );

        let full = snap(vec![session(100.0, 1.0)]);
        assert!(!decide(Purpose::Assistant, Some(&full), false, levels, at(NOW)).allowed());
        assert!(decide(Purpose::LoginCheck, Some(&full), false, levels, at(NOW)).allowed());

        let mut stale = full.clone();
        stale.stale = true;
        assert!(decide(Purpose::Review, Some(&stale), false, levels, at(NOW)).allowed());
        assert!(decide(Purpose::Review, None, false, levels, at(NOW)).allowed());
        let past = snap(vec![session(100.0, -1.0)]);
        assert!(decide(Purpose::Review, Some(&past), false, levels, at(NOW)).allowed());
    }

    #[test]
    fn the_guard_waits_for_the_latest_reset() {
        let mut weekly = session(96.0, 50.0);
        weekly.id = "weekly".into();
        weekly.kind = Kind::Weekly;
        let both = snap(vec![session(90.0, 1.0), weekly.clone()]);
        match decide(Purpose::Campaign, Some(&both), false, Levels::default(), at(NOW)) {
            Decision::Hold { window, until, .. } => {
                assert_eq!(window, "weekly");
                assert_eq!(until, weekly.resets_at.unwrap());
            }
            Decision::Allow => panic!("should hold"),
        }
    }
}
