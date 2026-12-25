//! Settings > Activity: what the queue ran, what failed, and a way to run a failure again.

use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

use crate::ops;

const PAGE: i64 = 50;
const STATUSES: &[&str] = &[
    "succeeded",
    "failed",
    "retrying",
    "released",
    "deleted",
    "missing_models",
];

#[laravel::query]
pub struct ActivityQuery {
    status: Option<String>,
    q: Option<String>,
}

fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or("").chars().take(300).collect()
}

async fn failed_jobs() -> laravel::Result<Vec<Value>> {
    let rows = db::query!(
        "SELECT job_id::text AS job_id, queue, payload, error, failed_at FROM failed_jobs ORDER BY failed_at DESC LIMIT 50"
    )
    .select()
    .await?;
    Ok(rows
        .iter()
        .map(|row| {
            let payload: String = row.try_get("payload").unwrap_or_default();
            let name = serde_json::from_str::<Value>(&payload)
                .ok()
                .and_then(|value| value["job"].as_str().map(str::to_owned))
                .unwrap_or_else(|| "Job".into());
            let error: String = row.try_get("error").unwrap_or_default();
            let failed_at: Option<Timestamp> = row.try_get("failed_at").ok();
            json!({
                "id": row.try_get::<String>("job_id").unwrap_or_default(),
                "name": ops::short_name(&name),
                "queue": row.try_get::<String>("queue").unwrap_or_default(),
                "error": first_line(&error),
                "failedAt": failed_at,
            })
        })
        .collect())
}

/// `GET /settings/activity`.
pub async fn index(Query(query): Query<ActivityQuery>) -> laravel::Result<Page> {
    let since = Timestamp::now() - 24.hours();
    let counts = db::query!(
        "SELECT status, count(*)::bigint AS total, coalesce(avg(duration_ms), 0)::bigint AS average
         FROM job_events WHERE updated_at >= {since} GROUP BY status"
    )
    .select()
    .await?;
    let mut stats = serde_json::Map::new();
    for row in &counts {
        let status: String = row.try_get("status").unwrap_or_default();
        stats.insert(
            status,
            json!({ "count": row.try_get::<i64>("total").unwrap_or(0), "averageMs": row.try_get::<i64>("average").unwrap_or(0) }),
        );
    }
    let status = query.status.filter(|status| STATUSES.contains(&status.as_str()));
    let search = query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .map(|q| format!("%{}%", q.replace('%', "")));
    let rows = db::query!(
        "SELECT id, name, queue, status, attempts, duration_ms, error, updated_at FROM job_events
         WHERE ({status}::text IS NULL OR status = {status})
           AND ({search}::text IS NULL OR name ILIKE {search} OR error ILIKE {search})
         ORDER BY updated_at DESC LIMIT {PAGE}"
    )
    .select()
    .await?;
    let rows: Vec<Value> = rows
        .iter()
        .map(|row| {
            let name: String = row.try_get("name").unwrap_or_default();
            json!({
                "id": row.try_get::<i64>("id").unwrap_or(0),
                "name": ops::short_name(&name),
                "queue": row.try_get::<String>("queue").unwrap_or_default(),
                "status": row.try_get::<String>("status").unwrap_or_default(),
                "attempts": row.try_get::<i32>("attempts").unwrap_or(0),
                "durationMs": row.try_get::<i64>("duration_ms").unwrap_or(0),
                "error": row.try_get::<Option<String>>("error").ok().flatten().map(|e| first_line(&e)),
                "at": row.try_get::<Timestamp>("updated_at").ok(),
            })
        })
        .collect();
    Ok(inertia::render(
        "Settings/Activity",
        props! {
            stats => Value::Object(stats),
            jobs => rows,
            failed => failed_jobs().await?,
            filters => json!({ "status": status, "q": query.q }),
            settings => Value::Object(crate::settings::section("ops").await?),
        },
    ))
}

/// `POST /settings/activity/failed/{id}/retry`.
pub async fn retry(Params(id): Params<String>) -> laravel::Result<Redirect> {
    Ok(match ops::retry(&id).await? {
        Ok(()) => Redirect::back().with("status", "Put back on its queue."),
        Err(reason) => Redirect::back().with("error", reason),
    })
}

/// `DELETE /settings/activity/failed/{id}`.
pub async fn forget(Params(id): Params<String>) -> laravel::Result<Redirect> {
    db::query!("DELETE FROM failed_jobs WHERE job_id::text = {id}")
        .statement()
        .await?;
    Ok(Redirect::back().with("status", "Removed."))
}
