//! SMS: every text the owner's phone receives, forwarded by an SMS gateway app. Each one is stored
//! with its body encrypted, then a queued job routes it once: a bank SMS becomes a pending
//! expense, a one-time code is pushed to the owner's browsers, and everything else is ignored.
//! Bodies never go to the app log.

pub mod otp;
pub mod route;

use laravel::db::Json;
use laravel::model::create;
use laravel::queue::{Queueable, job};
use laravel::time::{Timestamp, ToSpan};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::config::sms::Sms;
use crate::models::{SmsClass, SmsMessage, SmsOutcome};

pub fn config() -> Sms {
    let app = laravel::config();
    app.section::<Sms>().clone()
}

/// The longest body kept. A long SMS arrives as one text of a few hundred characters.
pub const MAX_BODY: usize = 5_000;

/// One SMS as the gateway sends it, after reading its loosely typed fields.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Incoming {
    pub text: String,
    pub from: Option<String>,
    pub sim: Option<String>,
    pub power: Option<String>,
    pub network: Option<String>,
    /// Epoch milliseconds, as the phone reports them.
    pub sent_stamp: Option<i64>,
    pub received_stamp: Option<i64>,
    pub battery: Option<i32>,
}

/// A short optional string. The gateway leaves an unknown placeholder as an empty string.
fn short(body: &Value, key: &str, max: usize) -> Option<String> {
    let value = match body.get(key)? {
        Value::String(text) => text.trim().to_owned(),
        Value::Number(number) => number.to_string(),
        _ => return None,
    };
    (!value.is_empty()).then(|| value.chars().take(max).collect())
}

/// A number sent as a JSON number or a numeric string.
fn number(body: &Value, key: &str) -> Option<i64> {
    match body.get(key)? {
        Value::Number(number) => number.as_i64().or_else(|| number.as_f64().map(|n| n as i64)),
        Value::String(text) => text.trim().trim_end_matches('%').parse().ok(),
        _ => None,
    }
}

impl Incoming {
    /// Reads a gateway body. Only `text` is required; every other field is best effort.
    pub fn read(body: &Value) -> Result<Incoming, &'static str> {
        let Some(text) = body.get("text").and_then(Value::as_str) else {
            return Err("The body must be JSON with a text field.");
        };
        if text.trim().is_empty() {
            return Err("The text is empty.");
        }
        Ok(Incoming {
            text: text.chars().take(MAX_BODY).collect(),
            from: short(body, "from", 120),
            sim: short(body, "sim", 60),
            power: short(body, "power", 40),
            network: short(body, "network", 60),
            sent_stamp: number(body, "sentStamp"),
            received_stamp: number(body, "receivedStamp"),
            battery: number(body, "battery").and_then(|n| i32::try_from(n).ok()),
        })
    }

    /// `sha256(sender|body|sentStamp)` as lowercase hex, so the gateway's retries land once.
    pub fn dedup_hash(&self) -> String {
        let key = format!(
            "{}|{}|{}",
            self.from.as_deref().unwrap_or(""),
            self.text,
            self.sent_stamp.map(|stamp| stamp.to_string()).unwrap_or_default()
        );
        hex::encode(Sha256::digest(key.as_bytes()))
    }
}

fn stamp(millis: Option<i64>) -> Option<Timestamp> {
    millis.and_then(|millis| Timestamp::from_millisecond(millis).ok())
}

/// What storing an SMS did.
pub enum Stored {
    Fresh(SmsMessage),
    Duplicate(SmsMessage),
}

async fn by_hash(hash: &str) -> laravel::Result<Option<SmsMessage>> {
    SmsMessage::query()
        .filter(SmsMessage::dedup_hash.eq(hash))
        .first()
        .await
}

/// Stores an SMS and queues its routing. A message seen before is returned as it was.
pub async fn store(incoming: Incoming) -> laravel::Result<Stored> {
    let stored = save(incoming).await?;
    if let Stored::Fresh(message) = &stored {
        RouteSms { sms_id: message.id }.dispatch().await?;
    }
    Ok(stored)
}

/// Stores an SMS without routing it.
pub async fn save(incoming: Incoming) -> laravel::Result<Stored> {
    let hash = incoming.dedup_hash();
    if let Some(found) = by_hash(&hash).await? {
        return Ok(Stored::Duplicate(found));
    }
    let created = create!(SmsMessage {
        sender: incoming.from,
        body: incoming.text,
        sim: incoming.sim,
        sent_at: stamp(incoming.sent_stamp),
        received_at: stamp(incoming.received_stamp).or_else(|| Some(Timestamp::now())),
        dedup_hash: hash.clone(),
        classification: SmsClass::Pending,
        outcome: None::<Json<SmsOutcome>>,
        battery: incoming.battery,
        power: incoming.power,
        network: incoming.network,
    })
    .await;
    let message = match created {
        Ok(message) => message,
        // A retry raced this one: the other row wins.
        Err(error) => match by_hash(&hash).await {
            Ok(Some(found)) => return Ok(Stored::Duplicate(found)),
            _ => return Err(error),
        },
    };
    Ok(Stored::Fresh(message))
}

/// Routes one stored SMS in the background.
#[derive(Queueable)]
pub struct RouteSms {
    pub sms_id: u64,
}

#[job(tries = 3, backoff = 10.seconds(), timeout = 2.minutes())]
impl RouteSms {
    async fn handle(self) -> laravel::Result<()> {
        let Some(message) = SmsMessage::find(self.sms_id).await? else {
            return Ok(());
        };
        route::route(message).await.map(|_| ())
    }
}

/// Deletes messages past their retention: one-time codes after a couple of days, everything else
/// after the configured number of days. Returns how many went.
pub async fn purge() -> laravel::Result<u64> {
    let config = config();
    let now = Timestamp::now();
    let otp_cutoff = now - (config.otp_retention_days.max(0) * 24).hours();
    let cutoff = now - (config.retention_days.max(1) * 24).hours();
    let codes = SmsMessage::query()
        .filter(SmsMessage::classification.eq(SmsClass::Otp))
        .filter(SmsMessage::created_at.lt(otp_cutoff))
        .delete()
        .await?;
    let rest = SmsMessage::query()
        .filter(SmsMessage::created_at.lt(cutoff))
        .delete()
        .await?;
    Ok(codes + rest)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_a_gateway_body_with_loose_types() {
        let incoming = Incoming::read(&json!({
            "text": "Hello",
            "from": "EXAMPLE",
            "sim": "",
            "sentStamp": "1767225600000",
            "receivedStamp": 1767225601000_i64,
            "battery": "85%",
            "power": "false",
            "network": "Wi-Fi",
        }))
        .unwrap();
        assert_eq!(incoming.from.as_deref(), Some("EXAMPLE"));
        assert_eq!(incoming.sim, None);
        assert_eq!(incoming.sent_stamp, Some(1_767_225_600_000));
        assert_eq!(incoming.received_stamp, Some(1_767_225_601_000));
        assert_eq!(incoming.battery, Some(85));
        assert_eq!(incoming.power.as_deref(), Some("false"));
    }

    #[test]
    fn refuses_a_body_without_text() {
        assert!(Incoming::read(&json!({ "from": "EXAMPLE" })).is_err());
        assert!(Incoming::read(&json!({ "text": "   " })).is_err());
        assert!(Incoming::read(&json!("text")).is_err());
    }

    #[test]
    fn the_hash_covers_sender_body_and_sent_time() {
        let one = Incoming {
            text: "Hello".into(),
            from: Some("A".into()),
            sent_stamp: Some(1),
            ..Incoming::default()
        };
        let mut two = one.clone();
        assert_eq!(one.dedup_hash(), two.dedup_hash());
        two.sent_stamp = Some(2);
        assert_ne!(one.dedup_hash(), two.dedup_hash());
        let mut three = one.clone();
        three.battery = Some(12);
        assert_eq!(one.dedup_hash(), three.dedup_hash());
        assert_eq!(one.dedup_hash().len(), 64);
    }
}
