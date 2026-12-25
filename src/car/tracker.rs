//! A read-only client for the GPS tracker platform (a GPSWOX-style REST API).
//!
//! Every call sends the account's `user_api_hash`. A rejected hash signs in again once and retries
//! once; a failed sign-in latches the client down for five minutes so a bad password never hammers
//! the vendor. Live positions are cached briefly and served stale while the vendor is down.

use laravel::cache;
use laravel::http::client::{self, PendingRequest};
use laravel::time::civil::{Date, DateTime};
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::car::Car;

const HASH_KEY: &str = "car.api_hash";
const DOWN_KEY: &str = "car.down_until";
const LIVE_KEY: &str = "car.live";
const VENDOR_DOWN_KEY: &str = "car.live_down";
const REFRESH_LOCK: &str = "car.live_refresh";
/// Seconds a live read stays fresh, and how long a stale copy may still be shown.
const LIVE_FRESH: i64 = 30;
const LIVE_KEEP: i64 = 300;
const VENDOR_DOWN_SECONDS: i64 = 60;
const LATCH_SECONDS: i64 = 300;

/// A tracker call that failed. Messages never include the address, the hash or the password.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct TrackerError(pub String);

pub type TrackerResult<T> = Result<T, TrackerError>;

pub struct Tracker {
    config: Car,
}

#[derive(Serialize, Deserialize)]
struct Live {
    fetched_at: i64,
    devices: Vec<Value>,
}

impl Tracker {
    pub fn new(config: Car) -> Self {
        Self { config }
    }

    fn request(&self, pending: PendingRequest) -> PendingRequest {
        pending
            .redact_url()
            .accept_json()
            .timeout(self.config.timeout_seconds.max(1).seconds())
    }

    fn url(&self, path: &str) -> String {
        format!("{}/api/{path}", self.config.url())
    }

    async fn latched(&self) -> bool {
        cache::has(DOWN_KEY).await.unwrap_or(false)
    }

    async fn latch(&self) {
        let _ = cache::put(DOWN_KEY, true, LATCH_SECONDS.seconds()).await;
        let _ = cache::forget(HASH_KEY).await;
    }

    /// Signs in with the email and password and keeps the new hash.
    pub async fn login(&self) -> TrackerResult<String> {
        let email = self.config.email.as_deref().unwrap_or_default().trim();
        let password = self.config.password.as_deref().unwrap_or_default();
        if email.is_empty() || password.is_empty() {
            return Err(TrackerError("The tracker hash was refused and no login is set.".into()));
        }
        let response = self
            .request(client::post(self.url("login")))
            .form([("email", email), ("password", password)])
            .await
            .map_err(|_| TrackerError("Couldn't reach the tracker to sign in.".into()))?;
        let body: Value = response.json().unwrap_or(Value::Null);
        let hash = body.get("user_api_hash").and_then(Value::as_str).unwrap_or_default();
        if !response.successful() || number(&body, "status") != Some(1.0) || hash.is_empty() {
            return Err(TrackerError("The tracker refused the login.".into()));
        }
        let _ = cache::put(HASH_KEY, hash, 3650.days()).await;
        Ok(hash.to_owned())
    }

    async fn hash(&self) -> TrackerResult<String> {
        if let Some(hash) = cache::get::<String>(HASH_KEY).await.ok().flatten() {
            return Ok(hash);
        }
        match self.config.api_hash.as_deref().map(str::trim) {
            Some(hash) if !hash.is_empty() => Ok(hash.to_owned()),
            _ => self.login().await,
        }
    }

    async fn send(&self, path: &str, query: &[(String, String)], hash: &str) -> TrackerResult<(u16, Value)> {
        let mut params = query.to_vec();
        params.push(("user_api_hash".into(), hash.into()));
        params.push(("lang".into(), "en".into()));
        let response = self
            .request(client::get(self.url(path)))
            .query(params)
            .await
            .map_err(|error| {
                TrackerError(if error.is_timeout() {
                    "The tracker took too long to answer.".into()
                } else {
                    "Couldn't reach the tracker.".into()
                })
            })?;
        Ok((response.status().as_u16(), response.json().unwrap_or(Value::Null)))
    }

    /// One GET against the API, signing in again once when the hash is refused.
    pub async fn get(&self, path: &str, query: &[(String, String)]) -> TrackerResult<Value> {
        if self.latched().await {
            return Err(TrackerError(
                "The tracker refused the login; Anaya waits a few minutes.".into(),
            ));
        }
        let mut answer = self.send(path, query, &self.hash().await.inspect_err(|_| ())?).await;
        if let Ok((_, body)) = &answer
            && bad_token(body)
        {
            let hash = match self.login().await {
                Ok(hash) => hash,
                Err(error) => {
                    self.latch().await;
                    return Err(error);
                }
            };
            answer = self.send(path, query, &hash).await;
            if let Ok((_, body)) = &answer
                && bad_token(body)
            {
                self.latch().await;
                return Err(TrackerError("The tracker refused the login.".into()));
            }
        }
        let (status, body) = answer?;
        if !(200..300).contains(&status) {
            return Err(TrackerError(format!("The tracker answered HTTP {status} for {path}.")));
        }
        Ok(body)
    }

    /// Every device with its latest fix.
    pub async fn devices(&self) -> TrackerResult<Vec<Value>> {
        let latest = self.get("get_devices_latest", &[]).await?;
        let items = latest
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if !items.is_empty() {
            return Ok(items);
        }
        let tree = self.get("get_devices", &[]).await?;
        let mut out = Vec::new();
        flatten(&tree, &mut out);
        Ok(out)
    }

    /// Stores a fresh read so screens skip the vendor for the next half minute.
    pub async fn remember(&self, devices: &[Value]) {
        let live = Live {
            fetched_at: Timestamp::now().as_second(),
            devices: devices.to_vec(),
        };
        let _ = cache::put(LIVE_KEY, &live, LIVE_KEEP.seconds()).await;
    }

    async fn stale(&self) -> Vec<Value> {
        cache::get::<Live>(LIVE_KEY)
            .await
            .ok()
            .flatten()
            .map(|live| live.devices)
            .unwrap_or_default()
    }

    /// Live devices for a screen: fresh from the cache, else one vendor read, else the stale copy.
    /// A vendor failure is never cached; it opens a short window in which reads skip the network.
    pub async fn devices_cached(&self) -> Vec<Value> {
        if let Some(live) = cache::get::<Live>(LIVE_KEY).await.ok().flatten()
            && Timestamp::now().as_second() - live.fetched_at < LIVE_FRESH
        {
            return live.devices;
        }
        if cache::has(VENDOR_DOWN_KEY).await.unwrap_or(false) {
            return self.stale().await;
        }
        let Ok(lock) = cache::lock(REFRESH_LOCK, 60.seconds()) else {
            return self.stale().await;
        };
        if !lock.acquire().await.unwrap_or(false) {
            return self.stale().await;
        }
        let devices = match self.devices().await {
            Ok(devices) => {
                self.remember(&devices).await;
                devices
            }
            Err(_) => {
                let _ = cache::put(VENDOR_DOWN_KEY, true, VENDOR_DOWN_SECONDS.seconds()).await;
                self.stale().await
            }
        };
        let _ = lock.release().await;
        devices
    }

    /// Recent events across every device.
    pub async fn events(&self) -> TrackerResult<Vec<Value>> {
        let body = self.get("get_events", &[]).await?;
        Ok(body
            .pointer("/items/data")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default())
    }

    /// The day summary report for one device. A single-day range needs both times, or the vendor
    /// answers "Nothing has been found".
    pub async fn day_report(&self, device_id: &str, day: Date) -> TrackerResult<Value> {
        let date = day.to_string();
        let query = [
            ("type", self.config.trips_report_type.to_string()),
            ("devices[]", device_id.to_owned()),
            ("date_from", date.clone()),
            ("from_time", "00:00".to_owned()),
            ("date_to", date),
            ("to_time", "23:59".to_owned()),
            ("format", "json".to_owned()),
            ("generate", "1".to_owned()),
        ]
        .map(|(key, value)| (key.to_owned(), value));
        self.get("generate_report", &query).await
    }
}

fn bad_token(body: &Value) -> bool {
    number(body, "status") == Some(0.0)
        && body
            .get("message")
            .and_then(Value::as_str)
            .is_some_and(|message| message.to_lowercase().contains("credentials"))
}

fn flatten(tree: &Value, out: &mut Vec<Value>) {
    for group in tree.as_array().map(Vec::as_slice).unwrap_or_default() {
        if let Some(items) = group.get("items").and_then(Value::as_array) {
            out.extend(items.iter().cloned());
        }
        if let Some(children) = group.get("children") {
            flatten(children, out);
        }
    }
}

/// A number the vendor may send as a number or a string.
pub fn number(row: &Value, key: &str) -> Option<f64> {
    as_number(row.get(key)?)
}

fn as_number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => first_number(text),
        Value::Bool(flag) => Some(if *flag { 1.0 } else { 0.0 }),
        _ => None,
    }
}

/// The first number in text such as "38.08 Km" or "1,204 km".
pub fn first_number(text: &str) -> Option<f64> {
    let cleaned = text.replace(',', "");
    let start = cleaned.find(|c: char| c.is_ascii_digit() || c == '-')?;
    let tail = &cleaned[start..];
    let end = tail
        .char_indices()
        .skip(1)
        .find(|(_, c)| !(c.is_ascii_digit() || *c == '.'))
        .map_or(tail.len(), |(index, _)| index);
    tail[..end].parse().ok()
}

fn text(row: &Value, key: &str) -> Option<String> {
    match row.get(key)? {
        Value::String(text) if !text.trim().is_empty() => Some(text.trim().to_owned()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// One device's latest report, read once so every screen agrees on what a field means.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Fix {
    pub device_id: String,
    pub name: Option<String>,
    pub plate: Option<String>,
    pub model: Option<String>,
    pub imei: Option<String>,
    pub online: bool,
    pub lat: Option<f64>,
    pub lng: Option<f64>,
    pub speed: i32,
    pub course: i32,
    pub ignition: Option<bool>,
    pub odometer_km: Option<f64>,
    pub engine_hours: Option<f64>,
    pub battery: Option<i32>,
    pub charging: Option<bool>,
    pub gsm: Option<i32>,
    pub satellites: Option<i32>,
    pub engine_locked: Option<bool>,
    pub recorded_at: Option<Timestamp>,
    /// How long the car has stood still, as the vendor words it ("2h 5min").
    pub stopped_for: Option<String>,
    pub tail: Vec<(f64, f64)>,
    pub sim_expires_on: Option<Date>,
}

/// A sensor reading as a switch. Vendors send `val` raw (true, 1, "1") and `value` for display ("ON").
fn switch(sensor: &Value) -> Option<bool> {
    let raw = match sensor.get("val") {
        Some(Value::Bool(flag)) => Some(*flag),
        Some(Value::Number(number)) => number.as_f64().map(|n| n != 0.0),
        Some(Value::String(text)) => match text.trim().to_lowercase().as_str() {
            "1" | "true" | "on" => Some(true),
            "0" | "false" | "off" => Some(false),
            _ => None,
        },
        _ => None,
    };
    raw.or_else(|| {
        match sensor
            .get("value")
            .and_then(Value::as_str)?
            .trim()
            .to_uppercase()
            .as_str()
        {
            "ON" => Some(true),
            "OFF" => Some(false),
            _ => None,
        }
    })
}

fn reading(sensor: &Value) -> Option<f64> {
    sensor
        .get("val")
        .and_then(as_number)
        .or_else(|| sensor.get("value").and_then(as_number))
}

fn date(text: &str) -> Option<Date> {
    let text = text.trim();
    if text.is_empty() || text.starts_with("0000") {
        return None;
    }
    text.get(..10)?.parse().ok()
}

impl Fix {
    pub fn parse(device: &Value) -> Fix {
        let data = device.get("device_data").cloned().unwrap_or(Value::Null);
        let sensors: &[Value] = device
            .get("sensors")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let by_tag = |tag: &str| {
            sensors
                .iter()
                .find(|sensor| sensor.get("tag_name").and_then(Value::as_str) == Some(tag))
        };
        let by_type = |kind: &str| {
            sensors
                .iter()
                .find(|sensor| sensor.get("type").and_then(Value::as_str) == Some(kind))
        };

        let online = text(device, "online")
            .is_some_and(|state| matches!(state.to_lowercase().as_str(), "online" | "ack" | "engine"));
        let lat = number(device, "lat").filter(|lat| (-90.0..=90.0).contains(lat));
        let lng = number(device, "lng").filter(|lng| (-180.0..=180.0).contains(lng));
        let speed = if online {
            number(device, "speed").unwrap_or(0.0).round() as i32
        } else {
            0
        };
        let ignition = by_tag("ignition").and_then(switch).map(|on| on && online);

        let tail = device
            .get("tail")
            .and_then(Value::as_array)
            .map(|points| {
                points
                    .iter()
                    .filter_map(|point| Some((number(point, "lat")?, number(point, "lng")?)))
                    .collect()
            })
            .unwrap_or_default();

        let sim_expires_on = ["expiration_date", "sim_expiration_date", "expire_date"]
            .iter()
            .find_map(|key| text(&data, key).and_then(|value| date(&value)))
            .or_else(|| text(device, "expiration_date").and_then(|value| date(&value)));

        Fix {
            device_id: text(device, "id").unwrap_or_default(),
            name: text(&data, "name").or_else(|| text(device, "name")),
            plate: text(&data, "plate_number").or_else(|| text(&data, "registration_number")),
            model: text(&data, "device_model"),
            imei: text(&data, "imei").or_else(|| text(device, "imei")),
            online,
            lat,
            lng,
            speed,
            course: number(device, "course").unwrap_or(0.0).round() as i32,
            ignition,
            odometer_km: by_type("odometer")
                .and_then(reading)
                .or_else(|| number(device, "total_distance")),
            engine_hours: number(device, "engine_hours").or_else(|| by_type("engine_hours").and_then(reading)),
            battery: by_tag("batterylevel")
                .and_then(reading)
                .map(|value| value.round() as i32),
            charging: by_tag("charge").and_then(switch),
            gsm: by_tag("rssi").and_then(reading).map(|value| value.round() as i32),
            satellites: by_tag("sat").and_then(reading).map(|value| value.round() as i32),
            engine_locked: by_tag("blocked").and_then(switch),
            recorded_at: number(device, "timestamp")
                .filter(|seconds| *seconds > 0.0)
                .and_then(|seconds| Timestamp::from_second(seconds as i64).ok()),
            stopped_for: text(device, "stop_duration"),
            tail,
            sim_expires_on,
        }
    }
}

/// An event time. The vendor sends `2026-12-24 14:05:00` or `24-12-2026 02:05:00 PM` in the
/// account's timezone.
pub fn event_time(value: &str, zone: &laravel::time::tz::TimeZone) -> Option<Timestamp> {
    let value = value.trim();
    let civil: DateTime = value.parse().ok().or_else(|| {
        let (date, rest) = value.split_once(' ')?;
        let mut parts = date.split('-');
        let (day, month, year) = (parts.next()?, parts.next()?, parts.next()?);
        let (clock, meridiem) = rest.trim().split_once(' ').unwrap_or((rest.trim(), ""));
        let mut clock_parts = clock.split(':');
        let mut hour: i8 = clock_parts.next()?.parse().ok()?;
        let minute: i8 = clock_parts.next()?.parse().ok()?;
        let second: i8 = clock_parts.next().unwrap_or("0").parse().ok()?;
        match meridiem.to_uppercase().as_str() {
            "PM" if hour < 12 => hour += 12,
            "AM" if hour == 12 => hour = 0,
            _ => {}
        }
        laravel::time::civil::date(year.parse().ok()?, month.parse().ok()?, day.parse().ok()?)
            .at(hour, minute, second, 0)
            .into()
    })?;
    civil
        .to_zoned_datetime(zone.clone())
        .ok()
        .map(|zoned| zoned.timestamp())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn numbers_come_out_of_vendor_text() {
        assert_eq!(first_number("38.08 Km"), Some(38.08));
        assert_eq!(first_number("1,204 km"), Some(1204.0));
        assert_eq!(first_number("-"), None);
    }

    #[test]
    fn a_device_reads_into_one_fix() {
        let fix = Fix::parse(&json!({
            "id": 7, "name": "Fallback", "online": "Online", "lat": "23.81", "lng": 90.41,
            "speed": 41.6, "course": 90, "timestamp": 1_800_000_000, "stop_duration": "2h 5min",
            "total_distance": 12_000.5,
            "tail": [{"lat": "23.80", "lng": "90.40"}],
            "device_data": {"name": "Blue hatchback", "plate_number": "TEST-0001", "expiration_date": "2027-03-01 00:00:00"},
            "sensors": [
                {"tag_name": "ignition", "val": true, "value": "ON"},
                {"tag_name": "batterylevel", "val": "86", "value": "86 %"},
                {"tag_name": "charge", "value": "OFF"},
                {"type": "odometer", "value": "12,345 km"}
            ]
        }));
        assert_eq!(fix.device_id, "7");
        assert_eq!(fix.name.as_deref(), Some("Blue hatchback"));
        assert!(fix.online);
        assert_eq!(fix.speed, 42);
        assert_eq!(fix.ignition, Some(true));
        assert_eq!(fix.battery, Some(86));
        assert_eq!(fix.charging, Some(false));
        assert_eq!(fix.odometer_km, Some(12_345.0));
        assert_eq!(fix.tail, vec![(23.80, 90.40)]);
        assert_eq!(fix.sim_expires_on, Some("2027-03-01".parse().unwrap()));
    }

    #[test]
    fn an_offline_unit_reports_no_speed_or_ignition() {
        let fix = Fix::parse(&json!({
            "id": "8", "online": "offline", "speed": 30,
            "sensors": [{"tag_name": "ignition", "val": "1"}],
            "device_data": {"expiration_date": "0000-00-00"}
        }));
        assert!(!fix.online);
        assert_eq!(fix.speed, 0);
        assert_eq!(fix.ignition, Some(false));
        assert_eq!(fix.sim_expires_on, None);
    }

    #[test]
    fn event_times_read_both_formats() {
        let zone = laravel::time::tz::TimeZone::UTC;
        let iso = event_time("2026-12-24 14:05:00", &zone).unwrap();
        let vendor = event_time("24-12-2026 02:05:00 PM", &zone).unwrap();
        assert_eq!(iso, vendor);
        assert!(event_time("soon", &zone).is_none());
    }
}
