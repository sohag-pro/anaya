//! A RouterOS v7 REST client. Anaya only writes router objects whose comment carries its tag, so
//! anything the owner set up by hand stays untouched.

use std::collections::HashMap;
use std::time::Duration;

use laravel::http::client::{self, PendingRequest};
use laravel::time::ToSpan;
use serde_json::{Value, json};

use crate::config::internet::Internet;

pub const TAG: &str = "anaya";

/// A router call that failed. The message never includes the host or the credentials.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct RouterError(pub String);

pub type RouterResult<T> = Result<T, RouterError>;

#[derive(Debug, Clone, PartialEq)]
pub struct Lease {
    pub id: Option<String>,
    pub mac: String,
    pub address: Option<String>,
    pub host: Option<String>,
    pub comment: Option<String>,
    pub server: Option<String>,
    pub dynamic: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Arp {
    pub mac: String,
    pub address: Option<String>,
    pub interface: Option<String>,
    pub complete: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    pub name: String,
    pub gateway: Option<String>,
    pub interface: Option<String>,
    pub distance: i64,
    pub active: bool,
    pub up: bool,
    pub disabled: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ping {
    pub sent: i64,
    pub received: i64,
    pub loss_pct: i64,
    pub rtt_ms: Option<f64>,
}

pub fn mac(value: &str) -> String {
    value.trim().to_uppercase()
}

fn text(row: &Value, key: &str) -> Option<String> {
    match row.get(key)? {
        Value::String(text) if !text.trim().is_empty() => Some(text.trim().to_owned()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// RouterOS sends booleans as the strings "true" and "false".
fn flag(row: &Value, key: &str) -> bool {
    match row.get(key) {
        Some(Value::Bool(value)) => *value,
        Some(Value::String(value)) => value == "true",
        _ => false,
    }
}

fn number(row: &Value, key: &str) -> i64 {
    match row.get(key) {
        Some(Value::Number(value)) => value.as_i64().unwrap_or(0),
        Some(Value::String(value)) => value.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

fn rows(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

/// RouterOS durations such as `16ms115us`, `1s2ms` or `850us`, in milliseconds.
pub fn duration_ms(value: &str) -> f64 {
    let mut total = 0.0;
    let mut digits = String::new();
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() || c == '.' {
            digits.push(c);
            continue;
        }
        let amount: f64 = digits.parse().unwrap_or(0.0);
        digits.clear();
        let factor = match c {
            'm' if chars.peek() == Some(&'s') => {
                chars.next();
                1.0
            }
            'u' if chars.peek() == Some(&'s') => {
                chars.next();
                0.001
            }
            's' => 1000.0,
            _ => 0.0,
        };
        total += amount * factor;
    }
    (total * 100.0).round() / 100.0
}

/// A RouterOS uptime such as `2w3d04:05:06` or `1d2h3m4s`, in seconds.
pub fn uptime_seconds(value: &str) -> i64 {
    let mut total = 0;
    let mut digits = String::new();
    let mut clock: Vec<i64> = Vec::new();
    for c in value.trim().chars() {
        match c {
            '0'..='9' => digits.push(c),
            ':' => clock.push(std::mem::take(&mut digits).parse().unwrap_or(0)),
            unit => {
                let amount: i64 = std::mem::take(&mut digits).parse().unwrap_or(0);
                total += amount
                    * match unit {
                        'w' => 604_800,
                        'd' => 86_400,
                        'h' => 3_600,
                        'm' => 60,
                        's' => 1,
                        _ => 0,
                    };
            }
        }
    }
    if !clock.is_empty() {
        clock.push(digits.parse().unwrap_or(0));
        total += clock.iter().fold(0, |sum, part| sum * 60 + part);
    }
    total
}

pub fn parse_leases(value: &Value) -> Vec<Lease> {
    rows(value)
        .iter()
        .map(|row| Lease {
            id: text(row, ".id"),
            mac: mac(&text(row, "mac-address").unwrap_or_default()),
            address: text(row, "address"),
            host: text(row, "host-name"),
            comment: text(row, "comment"),
            server: text(row, "server"),
            dynamic: flag(row, "dynamic"),
        })
        .collect()
}

pub fn parse_arp(value: &Value) -> Vec<Arp> {
    rows(value)
        .iter()
        .map(|row| Arp {
            mac: mac(&text(row, "mac-address").unwrap_or_default()),
            address: text(row, "address"),
            interface: text(row, "interface"),
            complete: flag(row, "complete"),
        })
        .collect()
}

/// Uplinks: every default route, sorted by distance. Disabled routes stay listed, because the
/// failover script disables a dead uplink's route, and that is when it must show as down.
pub fn parse_routes(value: &Value) -> Vec<Route> {
    let mut routes: Vec<Route> = rows(value)
        .iter()
        .filter(|row| text(row, "dst-address").as_deref() == Some("0.0.0.0/0"))
        .map(|row| {
            let disabled = flag(row, "disabled");
            let immediate = text(row, "immediate-gw").unwrap_or_default();
            let interface = immediate.split_once('%').map(|(_, iface)| iface.to_owned());
            let active = !disabled && flag(row, "active");
            let gateway = text(row, "gateway");
            Route {
                name: text(row, "comment")
                    .or_else(|| gateway.clone())
                    .unwrap_or_else(|| "Uplink".to_owned())
                    .chars()
                    .take(80)
                    .collect(),
                gateway,
                interface,
                distance: number(row, "distance"),
                active,
                // A down uplink has no resolved next hop.
                up: !disabled && (active || !immediate.is_empty()),
                disabled,
            }
        })
        .collect();
    routes.sort_by_key(|route| route.distance);
    routes
}

pub fn parse_ping(value: &Value, count: i64) -> Ping {
    let last = rows(value)
        .iter()
        .rev()
        .find(|row| row.is_object())
        .cloned()
        .unwrap_or(json!({}));
    let sent = if last.get("sent").is_some() {
        number(&last, "sent")
    } else {
        count
    };
    let received = number(&last, "received");
    Ping {
        sent,
        received,
        loss_pct: if sent > 0 {
            (100 * (sent - received) + sent / 2) / sent
        } else {
            100
        },
        rtt_ms: (received > 0)
            .then(|| text(&last, "avg-rtt"))
            .flatten()
            .map(|rtt| duration_ms(&rtt)),
    }
}

fn binding_comment(kind: &str, comment: Option<&str>) -> String {
    match comment.map(str::trim).filter(|comment| !comment.is_empty()) {
        Some(comment) => format!("{TAG}:{kind} {comment}"),
        None => format!("{TAG}:{kind}"),
    }
}

pub struct Router {
    config: Internet,
}

impl Router {
    pub fn new(config: Internet) -> Self {
        Router { config }
    }

    fn url(&self, path: &str) -> String {
        format!("https://{}/rest/{path}", self.config.host())
    }

    fn prepare(&self, request: PendingRequest) -> PendingRequest {
        let verify = self.config.verify_cert;
        request
            .redact_url()
            .accept_json()
            .basic_auth(
                self.config.user.as_deref().unwrap_or_default(),
                self.config.password.as_deref().unwrap_or_default(),
            )
            .timeout(self.config.timeout_seconds.max(1).seconds())
            // A dead router fails fast instead of holding a page or the scheduler.
            .configure_transport(move |transport| {
                transport
                    .connect_timeout(Duration::from_secs(2))
                    .danger_accept_invalid_certs(!verify)
            })
    }

    async fn send(&self, operation: &str, request: PendingRequest) -> RouterResult<Value> {
        let response = self.prepare(request).await.map_err(|error| {
            RouterError(if error.is_timeout() {
                "The router took too long to answer.".to_owned()
            } else {
                "Couldn't reach the router.".to_owned()
            })
        })?;
        let body: Value = response.json().unwrap_or(Value::Null);
        if !response.successful() {
            let detail = text(&body, "detail")
                .or_else(|| text(&body, "message"))
                .unwrap_or_default();
            let detail: String = detail.chars().take(160).collect();
            return Err(RouterError(format!(
                "The router refused {operation} (HTTP {}){}",
                response.status().as_u16(),
                if detail.is_empty() {
                    ".".to_owned()
                } else {
                    format!(": {detail}")
                }
            )));
        }
        Ok(body)
    }

    async fn get(&self, path: &str) -> RouterResult<Value> {
        self.send(&format!("GET {path}"), client::get(self.url(path))).await
    }

    async fn post(&self, path: &str, body: Value) -> RouterResult<Value> {
        self.send(&format!("POST {path}"), client::post(self.url(path)).json(body))
            .await
    }

    /// Creates an object and returns its RouterOS id.
    async fn put(&self, path: &str, body: Value) -> RouterResult<String> {
        let created = self
            .send(&format!("PUT {path}"), client::put(self.url(path)).json(body))
            .await?;
        Ok(text(&created, ".id").unwrap_or_default())
    }

    async fn patch(&self, path: &str, body: Value) -> RouterResult<()> {
        self.send(&format!("PATCH {path}"), client::patch(self.url(path)).json(body))
            .await
            .map(drop)
    }

    async fn delete(&self, path: &str) -> RouterResult<()> {
        self.send(&format!("DELETE {path}"), client::delete(self.url(path)))
            .await
            .map(drop)
    }

    pub async fn leases(&self) -> RouterResult<Vec<Lease>> {
        Ok(parse_leases(&self.get("ip/dhcp-server/lease").await?))
    }

    pub async fn arp(&self) -> RouterResult<Vec<Arp>> {
        Ok(parse_arp(&self.get("ip/arp").await?))
    }

    /// The bridge port each MAC was last seen on.
    pub async fn bridge_hosts(&self) -> RouterResult<HashMap<String, String>> {
        let hosts = self.get("interface/bridge/host").await?;
        Ok(rows(&hosts)
            .iter()
            .filter_map(|row| Some((mac(&text(row, "mac-address")?), text(row, "interface")?)))
            .collect())
    }

    /// Hotspot binding type per MAC: `bypassed`, `blocked` or `regular`.
    pub async fn bindings(&self) -> RouterResult<HashMap<String, String>> {
        let bindings = self.get("ip/hotspot/ip-binding").await?;
        Ok(rows(&bindings)
            .iter()
            .filter_map(|row| {
                let mac = mac(&text(row, "mac-address")?);
                Some((mac, text(row, "type").unwrap_or_else(|| "regular".to_owned())))
            })
            .collect())
    }

    pub async fn health(&self) -> RouterResult<Value> {
        let resource = self.get("system/resource").await?;
        Ok(match resource {
            Value::Array(mut rows) if !rows.is_empty() => rows.swap_remove(0),
            other => other,
        })
    }

    pub async fn routes(&self) -> RouterResult<Vec<Route>> {
        Ok(parse_routes(&self.get("ip/route").await?))
    }

    pub async fn ping(&self, address: &str, interface: Option<&str>, count: i64) -> RouterResult<Ping> {
        let mut body = json!({ "address": address, "count": count.to_string(), "interval": "0.2" });
        if let Some(interface) = interface {
            body["interface"] = json!(interface);
        }
        Ok(parse_ping(&self.post("ping", body).await?, count))
    }

    /// Whether each interface is running and enabled.
    pub async fn interfaces_running(&self) -> RouterResult<HashMap<String, bool>> {
        let interfaces = self.get("interface").await?;
        Ok(rows(&interfaces)
            .iter()
            .filter_map(|row| Some((text(row, "name")?, flag(row, "running") && !flag(row, "disabled"))))
            .collect())
    }

    /// Live traffic on one interface, in bits a second received and sent.
    pub async fn traffic(&self, interface: &str) -> RouterResult<(i64, i64)> {
        let rows_value = self
            .post(
                "interface/monitor-traffic",
                json!({ "interface": interface, "once": "" }),
            )
            .await?;
        let row = rows(&rows_value).first().cloned().unwrap_or(json!({}));
        Ok((number(&row, "rx-bits-per-second"), number(&row, "tx-bits-per-second")))
    }

    pub async fn set_lease_comment(&self, lease_id: &str, kind: &str, comment: &str) -> RouterResult<()> {
        self.patch(
            &format!("ip/dhcp-server/lease/{lease_id}"),
            json!({ "comment": binding_comment(kind, Some(comment)) }),
        )
        .await
    }

    pub async fn remove_lease(&self, lease_id: &str) -> RouterResult<()> {
        self.delete(&format!("ip/dhcp-server/lease/{lease_id}")).await
    }

    /// Makes the device's lease static, or creates one for its current address, so an allowed device
    /// keeps its address. Returns the lease id and address, or `None` when there is nothing to pin.
    pub async fn pin_lease(
        &self,
        device_mac: &str,
        ip: Option<&str>,
        kind: &str,
        comment: Option<&str>,
    ) -> RouterResult<Option<(String, Option<String>)>> {
        let note = binding_comment(kind, comment);
        let find =
            || async { Ok::<_, RouterError>(self.leases().await?.into_iter().find(|lease| lease.mac == device_mac)) };
        let Some(mut lease) = find().await? else {
            let Some(ip) = ip else { return Ok(None) };
            let id = self
                .put(
                    "ip/dhcp-server/lease",
                    json!({ "address": ip, "mac-address": device_mac, "server": self.config.lan_dhcp_server, "comment": note }),
                )
                .await?;
            return Ok(Some((id, Some(ip.to_owned()))));
        };
        if lease.dynamic {
            if let Some(id) = &lease.id {
                self.post("ip/dhcp-server/lease/make-static", json!({ ".id": id }))
                    .await?;
            }
            // The static copy is the one to comment.
            if let Some(fresh) = find().await? {
                lease = fresh;
            }
        }
        let id = lease.id.clone().unwrap_or_default();
        self.patch(&format!("ip/dhcp-server/lease/{id}"), json!({ "comment": note }))
            .await?;
        Ok(Some((id, lease.address.or_else(|| ip.map(str::to_owned)))))
    }

    /// Allows or blocks a MAC at the hotspot. One binding per MAC: an existing one is updated.
    pub async fn bind(
        &self,
        device_mac: &str,
        kind: &str,
        comment: Option<&str>,
        ip: Option<&str>,
    ) -> RouterResult<String> {
        let kind = if kind == "blocked" { "blocked" } else { "bypassed" };
        let mut payload = json!({ "mac-address": device_mac, "type": kind, "comment": binding_comment(kind, comment) });
        if let Some(ip) = ip {
            payload["address"] = json!(ip);
        }
        let bindings = self.get("ip/hotspot/ip-binding").await?;
        if let Some(id) = rows(&bindings)
            .iter()
            .find(|row| text(row, "mac-address").is_some_and(|found| mac(&found) == device_mac))
            .and_then(|row| text(row, ".id"))
        {
            self.patch(&format!("ip/hotspot/ip-binding/{id}"), payload).await?;
            return Ok(id);
        }
        payload["server"] = json!("all");
        self.put("ip/hotspot/ip-binding", payload).await
    }

    /// Removes Anaya's bindings for a MAC. Bindings the owner made by hand stay.
    pub async fn unbind(&self, device_mac: &str) -> RouterResult<()> {
        let bindings = self.get("ip/hotspot/ip-binding").await?;
        for row in rows(&bindings) {
            let ours = text(row, "comment").is_some_and(|comment| comment.starts_with(&format!("{TAG}:")));
            if ours
                && text(row, "mac-address").is_some_and(|found| mac(&found) == device_mac)
                && let Some(id) = text(row, ".id")
            {
                self.delete(&format!("ip/hotspot/ip-binding/{id}")).await?;
            }
        }
        Ok(())
    }

    /// Caps a device with a simple queue. RouterOS `max-limit` is upload/download in bits a second.
    pub async fn limit(
        &self,
        device_mac: &str,
        ip: &str,
        down_kbps: i64,
        up_kbps: i64,
        comment: Option<&str>,
    ) -> RouterResult<String> {
        self.unlimit(device_mac).await?;
        let note = match comment {
            Some(comment) => format!("{TAG}:limit:{device_mac} {comment}"),
            None => format!("{TAG}:limit:{device_mac}"),
        };
        self.put(
            "queue/simple",
            json!({
                "name": format!("{TAG}-{device_mac}"),
                "target": format!("{ip}/32"),
                "max-limit": format!("{}/{}", up_kbps * 1000, down_kbps * 1000),
                "comment": note,
            }),
        )
        .await
    }

    pub async fn unlimit(&self, device_mac: &str) -> RouterResult<()> {
        let queues = self.get("queue/simple").await?;
        let name = format!("{TAG}-{device_mac}");
        let prefix = format!("{TAG}:limit:{device_mac}");
        for row in rows(&queues) {
            let ours = text(row, "name").as_deref() == Some(name.as_str())
                || text(row, "comment").is_some_and(|comment| comment.starts_with(&prefix));
            if ours && let Some(id) = text(row, ".id") {
                self.delete(&format!("queue/simple/{id}")).await?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_turn_into_milliseconds() {
        assert_eq!(duration_ms("16ms120us"), 16.12);
        assert_eq!(duration_ms("1s2ms"), 1002.0);
        assert_eq!(duration_ms("850us"), 0.85);
        assert_eq!(duration_ms(""), 0.0);
    }

    #[test]
    fn uptimes_read_both_formats() {
        assert_eq!(uptime_seconds("1d2h3m4s"), 93_784);
        assert_eq!(
            uptime_seconds("2w3d04:05:06"),
            2 * 604_800 + 3 * 86_400 + 4 * 3600 + 5 * 60 + 6
        );
        assert_eq!(uptime_seconds(""), 0);
    }

    #[test]
    fn default_routes_become_uplinks_by_distance() {
        let routes = parse_routes(&json!([
            { "dst-address": "0.0.0.0/0", "gateway": "10.1.1.1", "immediate-gw": "", "distance": "2", "active": "false", "disabled": "true", "comment": "Backup" },
            { "dst-address": "0.0.0.0/0", "gateway": "100.64.0.1", "immediate-gw": "100.64.0.1%ether1", "distance": "1", "active": "true" },
            { "dst-address": "192.168.88.0/24", "gateway": "bridge" },
        ]));
        assert_eq!(routes.len(), 2);
        assert_eq!(routes[0].name, "100.64.0.1");
        assert_eq!(routes[0].interface.as_deref(), Some("ether1"));
        assert!(routes[0].active && routes[0].up);
        assert_eq!(routes[1].name, "Backup");
        assert!(routes[1].disabled && !routes[1].up && !routes[1].active);
    }

    #[test]
    fn pings_report_loss_and_round_trip() {
        let ping = parse_ping(
            &json!([{ "seq": "0" }, { "sent": "3", "received": "2", "avg-rtt": "12ms500us" }]),
            3,
        );
        assert_eq!(
            ping,
            Ping {
                sent: 3,
                received: 2,
                loss_pct: 33,
                rtt_ms: Some(12.5)
            }
        );
        let lost = parse_ping(&json!([{ "sent": "3", "received": "0", "avg-rtt": "0ms" }]), 3);
        assert_eq!(lost.loss_pct, 100);
        assert_eq!(lost.rtt_ms, None);
    }

    #[test]
    fn leases_and_arp_upper_case_macs() {
        let leases = parse_leases(
            &json!([{ ".id": "*1", "mac-address": "aa:bb:cc:00:11:22", "address": "192.168.88.10", "dynamic": "true" }]),
        );
        assert_eq!(leases[0].mac, "AA:BB:CC:00:11:22");
        assert!(leases[0].dynamic);
        let arp = parse_arp(
            &json!([{ "mac-address": "aa:bb:cc:00:11:33", "address": "192.168.88.20", "interface": "bridge", "complete": "true" }]),
        );
        assert!(arp[0].complete);
        assert_eq!(arp[0].mac, "AA:BB:CC:00:11:33");
    }
}
