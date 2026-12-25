//! The Server screen: a glance at the TrueNAS box. Changes happen in TrueNAS.

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::server;

/// `GET /server`.
pub async fn show() -> laravel::Result<Page> {
    let config = server::config();
    let row = server::current().await?;
    let snapshot: Option<Value> = row.data.as_deref().and_then(|data| serde_json::from_str(data).ok());
    Ok(inertia::render(
        "Server/Index",
        props! {
            configured => config.configured(),
            snapshot => snapshot,
            check => json!({
                "ok": row.ok,
                "reason": row.reason,
                "error": row.error,
                "checkedAt": row.checked_at,
                "okAt": row.ok_at,
                "stale": config.configured() && server::stale(&row, Timestamp::now()),
            }),
        },
    ))
}

/// `POST /server/refresh`: ask the NAS now.
pub async fn refresh() -> laravel::Result<Redirect> {
    let status = match server::refresh().await? {
        None => "Updated just now.".to_owned(),
        Some(failure) => format!("Couldn't update. {}", failure.message()),
    };
    Ok(Redirect::back().with("status", status))
}
