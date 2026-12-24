//! Server: a glance at the TrueNAS SCALE box Anaya runs beside. A refresh asks the TrueNAS REST API
//! for everything at once and stores one snapshot. A failed refresh keeps the last good data.

use laravel::http::client::{self, PendingRequest};
use laravel::model::{create, update};
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

use crate::config::server::Server;
use crate::models::ServerSnapshot;

pub mod parse;

pub const NOT_CONFIGURED: &str = "TrueNAS isn't set up.";
/// Minutes of history behind the sparklines.
const HISTORY_MINUTES: i64 = 30;
/// A snapshot older than this shows as out of date. The schedule refreshes every five minutes.
pub const STALE_SECONDS: i64 = 12 * 60;
const ERROR_MAX: usize = 240;

pub fn config() -> Server {
    let app = laravel::config();
    app.section::<Server>().clone()
}

/// Why a refresh failed. Messages never include the host or the key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    Unreachable(String),
    Failed(String),
}

impl Failure {
    pub fn reason(&self) -> &'static str {
        match self {
            Failure::Unreachable(_) => "unreachable",
            Failure::Failed(_) => "failed",
        }
    }

    pub fn message(&self) -> &str {
        match self {
            Failure::Unreachable(message) | Failure::Failed(message) => message,
        }
    }
}

fn request(config: &Server, request: PendingRequest) -> PendingRequest {
    let verify = config.verify_cert;
    request
        .redact_url()
        .accept_json()
        .token(config.api_key.as_deref().unwrap_or_default())
        .timeout(config.timeout_seconds.max(1).seconds())
        .configure_transport(move |transport| transport.danger_accept_invalid_certs(!verify))
}

fn url(config: &Server, path: &str) -> String {
    format!("https://{}/api/v2.0/{path}", config.host())
}

async fn send(path: &str, pending: PendingRequest) -> Result<Value, Failure> {
    let response = pending.await.map_err(|error| {
        Failure::Unreachable(if error.is_timeout() {
            "The NAS took too long to answer.".to_owned()
        } else {
            "Couldn't reach the NAS.".to_owned()
        })
    })?;
    if !response.successful() {
        return Err(Failure::Failed(format!(
            "TrueNAS answered HTTP {} for {path}.",
            response.status().as_u16()
        )));
    }
    response
        .json()
        .map_err(|_| Failure::Failed(format!("TrueNAS sent something that isn't JSON for {path}.")))
}

async fn get(config: &Server, path: &str) -> Result<Value, Failure> {
    send(path, request(config, client::get(url(config, path)))).await
}

async fn post(config: &Server, path: &str, body: Value) -> Result<Value, Failure> {
    send(path, request(config, client::post(url(config, path)).json(body))).await
}

/// The configured network interface, else the first one the reporting plugin knows.
async fn interface(config: &Server, previous: Option<&str>) -> Option<String> {
    if let Some(name) = config.interface.as_deref().filter(|name| !name.trim().is_empty()) {
        return Some(name.trim().to_owned());
    }
    if let Some(name) = previous {
        return Some(name.to_owned());
    }
    let graphs = get(config, "reporting/netdata_graphs").await.ok()?;
    graphs
        .as_array()?
        .iter()
        .find(|graph| graph.get("name").and_then(Value::as_str) == Some("interface"))?
        .pointer("/identifiers/0")?
        .as_str()
        .map(str::to_owned)
}

async fn probe(config: &Server) -> Option<Value> {
    let token = config.probe_token.as_deref().filter(|token| !token.trim().is_empty())?;
    let response = client::get(format!("http://{}:{}/stats", config.host(), config.probe_port))
        .redact_url()
        .accept_json()
        .header("X-Probe-Token", token)
        .timeout(6.seconds())
        .await
        .ok()?;
    response.successful().then(|| response.json().ok()).flatten()
}

/// Asks TrueNAS for everything one snapshot needs. Incus and the probe are optional extras.
pub async fn fetch(config: &Server, previous_interface: Option<&str>) -> Result<Value, Failure> {
    let nic = interface(config, previous_interface).await;
    let end = Timestamp::now().as_second();
    let mut graphs = vec![
        json!({ "name": "cpu" }),
        json!({ "name": "memory" }),
        json!({ "name": "cputemp" }),
        json!({ "name": "arcsize" }),
    ];
    if let Some(nic) = &nic {
        graphs.push(json!({ "name": "interface", "identifier": nic }));
    }
    let report_body = json!({
        "graphs": graphs,
        "query": { "start": end - 60 * HISTORY_MINUTES, "end": end, "aggregate": true },
    });
    let (info, pools, datasets, apps, alerts, docker, disks, temps, report, virt, probe) = tokio::join!(
        get(config, "system/info"),
        get(config, "pool"),
        get(config, "pool/dataset/details"),
        get(config, "app"),
        get(config, "alert/list"),
        get(config, "docker/status"),
        get(config, "disk"),
        post(config, "disk/temperatures", json!({ "names": [], "options": {} })),
        post(config, "reporting/netdata_get_data", report_body),
        get(config, "virt/instance"),
        probe(config),
    );
    let raw = parse::Raw {
        info: info?,
        pools: pools?,
        datasets: datasets?,
        apps: apps?,
        alerts: alerts?,
        docker: docker?,
        disks: disks?,
        temps: temps?,
        report: report?,
        virt: virt.ok(),
        probe,
    };
    Ok(parse::snapshot(&raw, nic.as_deref()))
}

/// The stored snapshot row, created on first use.
pub async fn current() -> laravel::Result<ServerSnapshot> {
    if let Some(row) = ServerSnapshot::query().order_by(ServerSnapshot::id).first().await? {
        return Ok(row);
    }
    create!(ServerSnapshot { ok: false }).await
}

pub fn stale(row: &ServerSnapshot, now: Timestamp) -> bool {
    !row.ok
        || row
            .checked_at
            .is_none_or(|checked| now.as_second() - checked.as_second() > STALE_SECONDS)
}

/// Refreshes the snapshot. Returns the failure, if any, after storing it.
pub async fn refresh() -> laravel::Result<Option<Failure>> {
    let config = config();
    let mut row = current().await?;
    let now = Timestamp::now();
    if !config.configured() {
        update!(row {
            ok: false,
            reason: Some("not_configured".to_owned()),
            error: Some(NOT_CONFIGURED.to_owned()),
            checked_at: Some(now)
        })
        .await?;
        return Ok(Some(Failure::Failed(NOT_CONFIGURED.to_owned())));
    }
    let previous: Option<Value> = row.data.as_deref().and_then(|data| serde_json::from_str(data).ok());
    let previous_interface = previous
        .as_ref()
        .and_then(|data| data.pointer("/network/interface"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    match fetch(&config, previous_interface.as_deref()).await {
        Ok(snapshot) => {
            update!(row {
                data: Some(snapshot.to_string()),
                ok: true,
                reason: None,
                error: None,
                checked_at: Some(now),
                ok_at: Some(now),
            })
            .await?;
            Ok(None)
        }
        Err(failure) => {
            let message: String = failure.message().chars().take(ERROR_MAX).collect();
            update!(row {
                ok: false,
                reason: Some(failure.reason().to_owned()),
                error: Some(message),
                checked_at: Some(now)
            })
            .await?;
            Ok(Some(failure))
        }
    }
}

/// Alerts at error level or worse, plus pools that aren't healthy, in a stored snapshot.
pub fn needs_you(snapshot: &Value) -> u64 {
    let list = |key: &str| snapshot.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    let alerts = list("alerts")
        .iter()
        .filter(|alert| {
            matches!(
                alert.get("level").and_then(Value::as_str),
                Some("EMERGENCY" | "CRITICAL" | "ALERT" | "ERROR")
            )
        })
        .count();
    let pools = list("pools")
        .iter()
        .filter(|pool| {
            !pool.get("healthy").and_then(Value::as_bool).unwrap_or(false)
                || pool.get("status").and_then(Value::as_str) != Some("ONLINE")
        })
        .count();
    (alerts + pools) as u64
}

/// The sidebar count for Server.
pub async fn badge() -> laravel::Result<u64> {
    let Some(row) = ServerSnapshot::query().order_by(ServerSnapshot::id).first().await? else {
        return Ok(0);
    };
    Ok(row
        .data
        .as_deref()
        .and_then(|data| serde_json::from_str::<Value>(data).ok())
        .map_or(0, |snapshot| needs_you(&snapshot)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serious_alerts_and_sick_pools_need_you() {
        let snapshot = json!({
            "alerts": [{ "level": "CRITICAL" }, { "level": "WARNING" }, { "level": "ERROR" }],
            "pools": [{ "healthy": true, "status": "ONLINE" }, { "healthy": false, "status": "DEGRADED" }],
        });
        assert_eq!(needs_you(&snapshot), 3);
        assert_eq!(needs_you(&json!({})), 0);
    }
}
