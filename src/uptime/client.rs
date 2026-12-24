//! A read-only client for the OneUptime REST API. Lists come from `POST /api/<model>/get-list`, and
//! typed values arrive wrapped as `{"_type": "...", "value": ...}`, which `unwrap` removes.

use laravel::http::client;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

use crate::config::uptime::Uptime;

const PAGE: usize = 100;

#[derive(Debug, Clone, PartialEq)]
pub struct Monitor {
    pub id: String,
    pub name: String,
    pub kind: Option<String>,
    pub target: Option<String>,
    pub interval: Option<String>,
    pub paused: bool,
    pub status: Option<String>,
    pub operational: bool,
    pub offline: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub id: String,
    pub monitor_id: String,
    pub status: String,
    pub operational: bool,
    pub offline: bool,
    pub root_cause: Option<String>,
    pub started_at: Timestamp,
    pub ended_at: Option<Timestamp>,
    pub updated_at: Timestamp,
}

/// Removes OneUptime's `{"_type", "value"}` wrapper.
pub fn unwrap(value: &Value) -> &Value {
    match value {
        Value::Object(map) if map.contains_key("_type") && map.contains_key("value") => &map["value"],
        other => other,
    }
}

fn text(value: &Value) -> Option<String> {
    match unwrap(value) {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn date(value: &Value) -> Option<Timestamp> {
    unwrap(value).as_str()?.parse().ok()
}

fn flag(value: &Value, default: bool) -> bool {
    unwrap(value).as_bool().unwrap_or(default)
}

/// The first step's destination: the URL, host or IP the monitor watches.
fn target(steps: &Value) -> Option<String> {
    let first = unwrap(unwrap(steps).get("monitorStepsInstanceArray")?.get(0)?);
    let destination = text(first.get("monitorDestination")?)?;
    Some(destination.chars().take(500).collect())
}

pub fn parse_monitor(row: &Value) -> Option<Monitor> {
    let status = row.get("currentMonitorStatus").unwrap_or(&Value::Null);
    Some(Monitor {
        id: text(row.get("_id")?)?,
        name: row
            .get("name")
            .and_then(text)
            .unwrap_or_else(|| "Monitor".to_owned())
            .chars()
            .take(160)
            .collect(),
        kind: row.get("monitorType").and_then(text),
        target: row.get("monitorSteps").and_then(target),
        interval: row.get("monitoringInterval").and_then(text),
        paused: flag(row.get("disableActiveMonitoring").unwrap_or(&Value::Null), false),
        status: status.get("name").and_then(text),
        operational: flag(status.get("isOperationalState").unwrap_or(&Value::Null), true),
        offline: flag(status.get("isOfflineState").unwrap_or(&Value::Null), false),
    })
}

pub fn parse_event(row: &Value) -> Option<Event> {
    let status = row.get("monitorStatus").unwrap_or(&Value::Null);
    let started_at = date(row.get("startsAt")?)?;
    Some(Event {
        id: text(row.get("_id")?)?,
        monitor_id: text(row.get("monitorId")?)?,
        status: status
            .get("name")
            .and_then(text)
            .unwrap_or_else(|| "Unknown".to_owned()),
        operational: flag(status.get("isOperationalState").unwrap_or(&Value::Null), false),
        offline: flag(status.get("isOfflineState").unwrap_or(&Value::Null), false),
        root_cause: row.get("rootCause").and_then(text),
        started_at,
        ended_at: row.get("endsAt").and_then(date),
        updated_at: row.get("updatedAt").and_then(date).unwrap_or(started_at),
    })
}

async fn list(
    config: &Uptime,
    model: &str,
    query: Value,
    select: Value,
    sort: Value,
    max_pages: usize,
) -> Result<Vec<Value>, String> {
    let mut rows = Vec::new();
    for page in 0..max_pages {
        let url = format!(
            "{}/api/{model}/get-list?skip={}&limit={PAGE}",
            config.base(),
            page * PAGE
        );
        let response = client::post(url)
            .accept_json()
            .header("ApiKey", config.api_key.as_deref().unwrap_or_default())
            .header("projectid", config.project_id.as_deref().unwrap_or_default())
            .timeout(config.timeout_seconds.max(1).seconds())
            .json(json!({ "query": query, "select": select, "sort": sort }))
            .await
            .map_err(|_| "Couldn't reach OneUptime.".to_owned())?;
        if !response.successful() {
            return Err(format!("OneUptime answered HTTP {}.", response.status().as_u16()));
        }
        let body: Value = response
            .json()
            .map_err(|_| "OneUptime sent something that isn't JSON.".to_owned())?;
        let data = body.get("data").and_then(Value::as_array).cloned().unwrap_or_default();
        let count = body.get("count").and_then(Value::as_u64).unwrap_or(0) as usize;
        let got = data.len();
        rows.extend(data);
        if got < PAGE || rows.len() >= count {
            break;
        }
    }
    Ok(rows)
}

fn status_select() -> Value {
    json!({ "name": true, "isOperationalState": true, "isOfflineState": true })
}

pub async fn monitors(config: &Uptime) -> Result<Vec<Monitor>, String> {
    let select = json!({
        "_id": true, "name": true, "monitorType": true, "monitorSteps": true,
        "disableActiveMonitoring": true, "monitoringInterval": true,
        "currentMonitorStatus": status_select(),
    });
    let rows = list(config, "monitor", json!({}), select, json!({ "name": "Ascending" }), 20).await?;
    Ok(rows.iter().filter_map(parse_monitor).collect())
}

/// Timeline rows changed after `since`, or every row when there is no cursor yet.
pub async fn timeline(config: &Uptime, since: Option<Timestamp>) -> Result<Vec<Event>, String> {
    let query = match since {
        Some(since) => {
            json!({ "updatedAt": { "_type": "GreaterThan", "value": since.strftime("%Y-%m-%dT%H:%M:%S%.3fZ").to_string() } })
        }
        None => json!({}),
    };
    let select = json!({
        "_id": true, "monitorId": true, "startsAt": true, "endsAt": true, "rootCause": true, "updatedAt": true,
        "monitorStatus": status_select(),
    });
    let rows = list(
        config,
        "monitor-status-timeline",
        query,
        select,
        json!({ "updatedAt": "Ascending" }),
        50,
    )
    .await?;
    Ok(rows.iter().filter_map(parse_event).collect())
}

/// The link to a monitor in OneUptime.
pub fn monitor_link(config: &Uptime, external_id: &str) -> String {
    format!(
        "{}/dashboard/{}/monitors/{external_id}",
        config.base(),
        config.project_id.as_deref().unwrap_or_default()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitors_and_events_unwrap_typed_values() {
        let monitor = parse_monitor(&json!({
            "_id": "m1",
            "name": "Website",
            "monitorType": "Website",
            "monitoringInterval": { "_type": "Recurring", "value": "*/5 * * * *" },
            "monitorSteps": { "_type": "MonitorSteps", "value": { "monitorStepsInstanceArray": [
                { "_type": "MonitorStep", "value": { "monitorDestination": { "_type": "URL", "value": "https://example.com/health" } } }
            ] } },
            "currentMonitorStatus": { "name": "Offline", "isOperationalState": false, "isOfflineState": true },
        }))
        .unwrap();
        assert_eq!(monitor.target.as_deref(), Some("https://example.com/health"));
        assert_eq!(monitor.interval.as_deref(), Some("*/5 * * * *"));
        assert!(!monitor.operational && monitor.offline && !monitor.paused);

        let event = parse_event(&json!({
            "_id": "e1",
            "monitorId": { "_type": "ObjectID", "value": "m1" },
            "startsAt": { "_type": "DateTime", "value": "2027-01-10T10:00:00.000Z" },
            "updatedAt": "2027-01-10T10:00:05.123Z",
            "monitorStatus": { "name": "Offline", "isOperationalState": false, "isOfflineState": true },
        }))
        .unwrap();
        assert_eq!(event.monitor_id, "m1");
        assert_eq!(event.ended_at, None);
        assert_eq!(event.updated_at.as_millisecond(), 1_799_575_205_123);
    }

    #[test]
    fn rows_without_an_id_or_start_are_skipped() {
        assert!(parse_monitor(&json!({ "name": "No id" })).is_none());
        assert!(parse_event(&json!({ "_id": "e", "monitorId": "m" })).is_none());
    }
}
