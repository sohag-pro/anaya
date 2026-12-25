//! Who pays for a Claude call. The Console API key carries the work while it has credit; when the
//! credit runs out every call moves to the subscription, and one call per probe period tries the
//! API again. A rejected key reroutes calls for an hour without changing the mode.

use laravel::cache;
use laravel::db;
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::cli::Route;
use super::state;
use crate::config::claude::Claude;

fn now() -> Timestamp {
    laravel::now().timestamp()
}

const PROBE_LOCK: &str = "claude.billing.probe_lock";
const AUTH_FAULT_HOURS: i64 = 1;

/// The billing mode the owner sees.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// No API key: every call uses the subscription.
    Off,
    /// Calls use the API key.
    #[default]
    Api,
    /// The API credit is out: calls use the subscription, with a periodic try of the API.
    Fallback,
}

impl Mode {
    pub fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Api => "api",
            Self::Fallback => "fallback",
        }
    }
}

/// What is stored between calls.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Billing {
    pub mode: Mode,
    pub since: Option<Timestamp>,
    pub reason: Option<String>,
    pub next_probe_at: Option<Timestamp>,
    pub auth_fault: Option<String>,
    pub auth_fault_until: Option<Timestamp>,
    pub auth_alerted_at: Option<Timestamp>,
}

impl Billing {
    fn auth_fault_active(&self, now: Timestamp) -> bool {
        self.auth_fault_until.is_some_and(|until| until > now)
    }
}

pub async fn load() -> laravel::Result<Billing> {
    Ok(state::get::<Billing>(state::BILLING).await?.unwrap_or_default())
}

async fn save(billing: &Billing) -> laravel::Result<()> {
    state::put(state::BILLING, billing).await
}

/// The mode as it applies now: `Off` without a key, whatever was stored otherwise.
pub fn mode(config: &Claude, billing: &Billing) -> Mode {
    if !config.has_api_key() {
        Mode::Off
    } else if billing.mode == Mode::Fallback {
        Mode::Fallback
    } else {
        Mode::Api
    }
}

/// Whether the API key is carrying the work, so the subscription's windows don't matter.
pub async fn api_carrying(config: &Claude) -> laravel::Result<bool> {
    let billing = load().await?;
    Ok(mode(config, &billing) == Mode::Api && !billing.auth_fault_active(now()))
}

/// The route for the next call, and whether it is the periodic try of the API.
pub async fn route(config: &Claude) -> laravel::Result<(Route, bool)> {
    let billing = load().await?;
    let now = now();
    Ok(match mode(config, &billing) {
        Mode::Off => (Route::Subscription, false),
        _ if billing.auth_fault_active(now) => (Route::Subscription, false),
        Mode::Api => (Route::Api, false),
        Mode::Fallback => {
            let period = config.api_probe_minutes.max(1);
            if cache::add(PROBE_LOCK, true, period.minutes()).await? {
                let mut billing = billing;
                billing.next_probe_at = Some(now + period.minutes());
                save(&billing).await?;
                (Route::Api, true)
            } else {
                (Route::Subscription, false)
            }
        }
    })
}

async fn alert(title: &str, body: &str) {
    if !crate::settings::get_bool("claude.alerts").await.unwrap_or(true) {
        return;
    }
    let Ok(Some(owner)) = crate::internet::alerts::owner().await else {
        return;
    };
    let notification = crate::push::Notification::new(title, body, "/settings/claude").tag("claude", "billing");
    crate::push::notify(owner.id, &notification).await;
}

/// The API credit is out: move every call to the subscription and try the API again later.
pub async fn mark_exhausted(config: &Claude, reason: &str) -> laravel::Result<()> {
    let mut billing = load().await?;
    let period = config.api_probe_minutes.max(1);
    let now = now();
    cache::put(PROBE_LOCK, true, period.minutes()).await?;
    billing.next_probe_at = Some(now + period.minutes());
    if billing.mode == Mode::Fallback {
        return save(&billing).await;
    }
    billing.mode = Mode::Fallback;
    billing.since = Some(now);
    billing.reason = Some(clip(reason));
    save(&billing).await?;
    alert(
        "Claude API credit is out",
        &format!("Claude calls now use the subscription. Anaya tries the API again every {period} minutes."),
    )
    .await;
    Ok(())
}

/// A call on the API worked. A periodic try ends the fallback; any good call clears a key fault.
pub async fn api_worked(probing: bool) -> laravel::Result<()> {
    let mut billing = load().await?;
    let restored = probing && billing.mode == Mode::Fallback;
    if !restored && billing.auth_fault.is_none() {
        return Ok(());
    }
    if restored {
        billing.mode = Mode::Api;
        billing.since = Some(now());
        billing.reason = None;
        billing.next_probe_at = None;
        cache::forget(PROBE_LOCK).await?;
    }
    billing.auth_fault = None;
    billing.auth_fault_until = None;
    save(&billing).await?;
    if restored {
        alert("Claude API credit is back", "Claude calls use the API key again.").await;
    }
    Ok(())
}

/// The API key was rejected: send calls to the subscription for an hour and tell the owner once.
pub async fn mark_auth_fault(reason: &str) -> laravel::Result<()> {
    let mut billing = load().await?;
    let now = now();
    billing.auth_fault = Some(clip(reason));
    billing.auth_fault_until = Some(now + AUTH_FAULT_HOURS.hours());
    let alert_now = billing
        .auth_alerted_at
        .is_none_or(|at| at + AUTH_FAULT_HOURS.hours() <= now);
    if alert_now {
        billing.auth_alerted_at = Some(now);
    }
    save(&billing).await?;
    if alert_now {
        alert(
            "Claude API key rejected",
            "Claude calls use the subscription for now. Fix ANTHROPIC_API_KEY on the server.",
        )
        .await;
    }
    Ok(())
}

/// Lets the next call try the API now instead of waiting for the probe period.
pub async fn probe_now() -> laravel::Result<()> {
    cache::forget(PROBE_LOCK).await?;
    let mut billing = load().await?;
    billing.next_probe_at = Some(now());
    save(&billing).await
}

fn clip(text: &str) -> String {
    text.chars().take(200).collect()
}

/// The billing card: mode, why, the next try of the API, a key fault, and today's and the
/// month's numbers. Days start at midnight in the owner's timezone.
pub async fn summary(config: &Claude) -> laravel::Result<Value> {
    let billing = load().await?;
    let now = now();
    let zone = crate::settings::timezone().await?;
    let local = now.to_zoned_datetime(zone);
    let today = local.start_of_day()?.timestamp();
    let month = local.first_of_month()?.start_of_day()?.timestamp();
    let rows = db::query!(
        "SELECT billing, count(*)::bigint AS calls, count(*) FILTER (WHERE success)::bigint AS good,
                coalesce(sum(cost_usd), 0)::float8 AS cost
         FROM claude_usage_events WHERE created_at >= {today} GROUP BY billing"
    )
    .select()
    .await?;
    let mut calls = serde_json::Map::new();
    let (mut total, mut good, mut api_spend) = (0_i64, 0_i64, 0.0_f64);
    for row in &rows {
        let route: String = row.try_get("billing").unwrap_or_default();
        let count: i64 = row.try_get("calls").unwrap_or(0);
        total += count;
        good += row.try_get::<i64>("good").unwrap_or(0);
        if route == "api" {
            api_spend += row.try_get::<f64>("cost").unwrap_or(0.0);
        }
        calls.insert(route, json!(count));
    }
    let month_rows = db::query!(
        "SELECT coalesce(sum(cost_usd), 0)::float8 AS cost FROM claude_usage_events
         WHERE billing = 'api' AND created_at >= {month}"
    )
    .select()
    .await?;
    let month_spend: f64 = month_rows
        .first()
        .and_then(|row| row.try_get("cost").ok())
        .unwrap_or(0.0);
    let fault = billing
        .auth_fault_active(now)
        .then(|| billing.auth_fault.clone())
        .flatten();
    Ok(json!({
        "mode": mode(config, &billing).key(),
        "since": billing.since,
        "reason": billing.reason,
        "nextProbeAt": (mode(config, &billing) == Mode::Fallback).then_some(billing.next_probe_at).flatten(),
        "authFault": fault,
        "today": {
            "apiSpendUsd": api_spend,
            "calls": { "api": calls.get("api").cloned().unwrap_or(json!(0)), "subscription": calls.get("subscription").cloned().unwrap_or(json!(0)) },
            "total": total,
            "successRate": if total > 0 { Some(good as f64 / total as f64) } else { None },
        },
        "monthApiSpendUsd": month_spend,
    }))
}
