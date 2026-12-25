//! Power: the sidecar's ingest endpoint and the Power screen.

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde_json::json;

use crate::power::{self, Batch};

/// The most readings one request may carry. The sidecar flushes its backlog in pages this size.
const MAX_BATCH: usize = 500;

fn reply(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "message": message }))).into_response()
}

/// Compares two secrets without leaking how many leading bytes match.
pub(crate) fn same_secret(given: &str, expected: &str) -> bool {
    let (a, b) = (given.as_bytes(), expected.as_bytes());
    let mut diff = a.len() ^ b.len();
    for (index, byte) in b.iter().enumerate() {
        diff |= usize::from(a.get(index).copied().unwrap_or(0) ^ byte);
    }
    diff == 0
}

pub async fn ingest(request: Request) -> laravel::Result<Response> {
    let config = power::config();
    let Some(expected) = config.ingest_token.as_deref().filter(|_| config.configured()) else {
        return Ok(reply(
            StatusCode::UNAUTHORIZED,
            "Ingest is off until GRID_INGEST_TOKEN is set.",
        ));
    };
    if !request.bearer_token().is_some_and(|token| same_secret(token, expected)) {
        return Ok(reply(StatusCode::UNAUTHORIZED, "Unauthenticated."));
    }
    let Some(batch) = request
        .json::<serde_json::Value>()
        .ok()
        .and_then(|body| serde_json::from_value::<Batch>(body).ok())
    else {
        return Ok(reply(
            StatusCode::UNPROCESSABLE_ENTITY,
            "The body must be a JSON batch of readings.",
        ));
    };
    if batch.readings.is_empty() || batch.readings.len() > MAX_BATCH {
        return Ok(reply(
            StatusCode::UNPROCESSABLE_ENTITY,
            &format!("Send between 1 and {MAX_BATCH} readings."),
        ));
    }
    let readings = match power::prepare(&batch.readings) {
        Ok(readings) => readings,
        Err(message) => return Ok(reply(StatusCode::UNPROCESSABLE_ENTITY, &message)),
    };
    let device = batch
        .device
        .filter(|device| !device.trim().is_empty() && device.len() <= 64)
        .unwrap_or_else(|| config.device.clone());
    let accepted = power::ingest(&config, &device, readings).await?;
    Ok(Json(json!({ "accepted": accepted })).into_response())
}

/// `GET /power`.
pub async fn show() -> laravel::Result<Page> {
    let config = power::config();
    let data = power::stats::page(&config, Timestamp::now()).await?;
    Ok(inertia::render(
        "Power/Index",
        props! {
            configured => config.configured(),
            power => data,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::same_secret;

    #[test]
    fn secrets_match_only_when_identical() {
        assert!(same_secret("abc123", "abc123"));
        assert!(!same_secret("abc12", "abc123"));
        assert!(!same_secret("abc1234", "abc123"));
        assert!(!same_secret("abc124", "abc123"));
        assert!(!same_secret("", "abc123"));
    }
}
