//! Durable Claude state in `claude_states`: one JSON value per key, so a cache flush never resets
//! the billing route, a login outage or the newest limits reading.

use laravel::db;
use serde::Serialize;
use serde::de::DeserializeOwned;

pub const BILLING: &str = "billing";
pub const LIMITS: &str = "limits.snapshot";

pub fn login_key(login: &str) -> String {
    format!("login.{login}")
}

pub async fn get<T: DeserializeOwned>(key: &str) -> laravel::Result<Option<T>> {
    let rows = db::query!("SELECT value FROM claude_states WHERE key = {key}")
        .select()
        .await?;
    Ok(rows
        .first()
        .and_then(|row| row.try_get::<String>("value").ok())
        .and_then(|text| serde_json::from_str(&text).ok()))
}

pub async fn put<T: Serialize>(key: &str, value: &T) -> laravel::Result<()> {
    let text = serde_json::to_string(value)?;
    let now = laravel::now();
    db::query!(
        "INSERT INTO claude_states (key, value, updated_at) VALUES ({key}, {text}, {now})
         ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value, updated_at = EXCLUDED.updated_at"
    )
    .statement()
    .await?;
    Ok(())
}

pub async fn forget(key: &str) -> laravel::Result<()> {
    db::query!("DELETE FROM claude_states WHERE key = {key}")
        .statement()
        .await?;
    Ok(())
}
