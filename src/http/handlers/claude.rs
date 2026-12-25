//! Settings > Claude: both logins, the billing route, today's usage, the plan-limit windows with
//! their forecasts, and the limit-hit log.

use laravel::cache;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

use crate::claude::login::{self, Login};
use crate::claude::{self, billing, limits};

const HITS: i64 = 20;

async fn windows(snapshot: &limits::Snapshot, at: Timestamp) -> laravel::Result<Vec<Value>> {
    let since = at - 12.hours();
    let mut out = Vec::new();
    for window in &snapshot.windows {
        let samples = limits::samples(&window.id, since).await?;
        let forecast = if snapshot.stale {
            limits::Forecast::Unknown
        } else {
            limits::forecast(window, &samples, at)
        };
        let mut value = serde_json::to_value(window)?;
        value["forecast"] = serde_json::to_value(forecast)?;
        out.push(value);
    }
    Ok(out)
}

async fn hits() -> laravel::Result<(Vec<Value>, Value)> {
    let rows = db::query!(
        "SELECT id, label, hit_at, resets_at, recovered_at,
                (extract(epoch FROM coalesce(recovered_at, now()) - hit_at) / 60)::bigint AS minutes
         FROM claude_limit_hits ORDER BY hit_at DESC LIMIT {HITS}"
    )
    .select()
    .await?;
    let list = rows
        .iter()
        .map(|row| {
            json!({
                "id": row.try_get::<i64>("id").unwrap_or(0),
                "label": row.try_get::<String>("label").unwrap_or_default(),
                "hitAt": row.try_get::<Timestamp>("hit_at").ok(),
                "resetsAt": row.try_get::<Option<Timestamp>>("resets_at").ok().flatten(),
                "recoveredAt": row.try_get::<Option<Timestamp>>("recovered_at").ok().flatten(),
                "lockedMinutes": row.try_get::<i64>("minutes").unwrap_or(0).max(0),
            })
        })
        .collect();
    let at = laravel::now().timestamp();
    let (week, month) = (at - (7 * 24).hours(), at - (30 * 24).hours());
    let stats = db::query!(
        "SELECT count(*) FILTER (WHERE hit_at >= {week})::bigint AS week,
                count(*) FILTER (WHERE hit_at >= {month})::bigint AS month,
                count(*) FILTER (WHERE recovered_at IS NULL)::bigint AS open,
                coalesce(sum(extract(epoch FROM coalesce(recovered_at, now()) - hit_at) / 60)
                  FILTER (WHERE hit_at >= {month}), 0)::bigint AS locked
         FROM claude_limit_hits"
    )
    .select()
    .await?;
    let row = stats.first();
    let get = |name: &str| row.and_then(|row| row.try_get::<i64>(name).ok()).unwrap_or(0);
    Ok((
        list,
        json!({ "week": get("week"), "month": get("month"), "open": get("open"), "lockedMinutes": get("locked") }),
    ))
}

/// `GET /settings/claude`.
pub async fn show() -> laravel::Result<Page> {
    let config = claude::config();
    let at = laravel::now().timestamp();
    let snapshot = limits::snapshot().await?.unwrap_or_default();
    let (hit_list, hit_stats) = hits().await?;
    let levels = limits::levels().await?;
    Ok(inertia::render(
        "Settings/Claude",
        props! {
            logins => login::status(&config).await?,
            billing => billing::summary(&config).await?,
            limits => json!({
                "configured": config.limits_configured(),
                "ok": snapshot.ok,
                "reason": snapshot.reason,
                "error": snapshot.error,
                "stale": snapshot.stale,
                "checkedAt": snapshot.checked_at,
                "lastOkAt": snapshot.last_ok_at,
                "subscription": snapshot.subscription,
                "windows": windows(&snapshot, at).await?,
                "levels": { "session": levels.session, "weekly": levels.weekly },
            }),
            hits => hit_list,
            hitStats => hit_stats,
            settings => Value::Object(crate::settings::section("claude").await?),
        },
    ))
}

/// `POST /settings/claude/probe`: reads the limits again, at most once a minute.
pub async fn probe() -> laravel::Result<Redirect> {
    if !cache::add("claude.limits.manual", true, 1.minutes()).await? {
        return Ok(Redirect::back().with("error", "Checked less than a minute ago. Try again shortly."));
    }
    limits::RefreshLimits {}.dispatch().await?;
    Ok(Redirect::back().with("status", "Checking the plan limits."))
}

/// `POST /settings/claude/billing/probe`: lets the next call try the API now.
pub async fn probe_api() -> laravel::Result<Redirect> {
    billing::probe_now().await?;
    Ok(Redirect::back().with("status", "The next Claude call tries the API key."))
}

/// `POST /settings/claude/logins/{login}/recheck`.
pub async fn recheck(Params(key): Params<String>) -> laravel::Result<Redirect> {
    let Some(login) = Login::from_key(&key) else {
        return Ok(Redirect::back().with("error", "There's no such login."));
    };
    Ok(match login::recheck(login).await? {
        Ok(()) => Redirect::back().with("status", "Checking the login."),
        Err(reason) => Redirect::back().with("error", reason),
    })
}
