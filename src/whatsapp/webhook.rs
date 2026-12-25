//! What the Cloud API posts to the webhook: the signature check and the payload, read into
//! messages and status updates. Pure functions, so the rules are tested without a server.

use hmac::{Hmac, KeyInit, Mac};
use laravel::time::Timestamp;
use serde_json::Value;
use sha2::Sha256;

use crate::models::{WaMedia, WaStatus};

/// The longest inbound body kept.
pub const MAX_BODY: usize = 8_000;

/// Whether `header` (`sha256=<hex>`) is the HMAC-SHA256 of the raw body under the app secret.
/// The comparison runs in constant time.
pub fn signature_valid(secret: &str, body: &[u8], header: Option<&str>) -> bool {
    let Some(hex_digest) = header.map(str::trim).and_then(|value| value.strip_prefix("sha256=")) else {
        return false;
    };
    let Ok(expected) = hex::decode(hex_digest) else {
        return false;
    };
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(body);
    mac.verify_slice(&expected).is_ok()
}

/// `sha256=<hex>` for a body, as Meta signs it. Used by the tests and the seeder.
pub fn sign(secret: &str, body: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC takes any key");
    mac.update(body);
    format!("sha256={}", hex::encode(mac.finalize().into_bytes()))
}

/// A button the owner tapped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub id: String,
    pub title: String,
}

/// One message from the payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inbound {
    pub wamid: String,
    pub from: String,
    pub sent_at: Option<Timestamp>,
    /// text, button_reply, image, video, document, audio, voice, or the Graph API's name.
    pub kind: String,
    /// The text, the caption or the tapped button's title.
    pub body: String,
    /// The message this one answers: the card for a button tap, or a swiped reply.
    pub context: Option<String>,
    pub reply: Option<Reply>,
    pub media: Option<WaMedia>,
}

impl Inbound {
    /// A photo, video or document, saved to Notes with the rest of its album.
    pub fn album_item(&self) -> bool {
        is_album_kind(&self.kind)
    }
}

pub fn is_album_kind(kind: &str) -> bool {
    matches!(kind, "image" | "video" | "document")
}

/// One delivery report for a message Anaya sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusUpdate {
    pub wamid: String,
    pub status: WaStatus,
    pub at: Option<Timestamp>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Payload {
    pub messages: Vec<Inbound>,
    pub statuses: Vec<StatusUpdate>,
}

fn text(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn stamp(value: &Value) -> Option<Timestamp> {
    let seconds = match value {
        Value::String(text) => text.parse::<i64>().ok()?,
        Value::Number(number) => number.as_i64()?,
        _ => return None,
    };
    Timestamp::from_second(seconds).ok()
}

fn cut(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

fn media(value: &Value, voice: bool) -> Option<WaMedia> {
    Some(WaMedia {
        id: text(&value["id"])?,
        mime: text(&value["mime_type"]),
        filename: text(&value["filename"]).map(|name| cut(&name, 200)),
        voice,
        ..WaMedia::default()
    })
}

fn message(value: &Value) -> Option<Inbound> {
    let wamid = text(&value["id"])?;
    let from: String = text(&value["from"])?.chars().filter(char::is_ascii_digit).collect();
    let kind = text(&value["type"]).unwrap_or_else(|| "unsupported".into());
    let mut inbound = Inbound {
        wamid,
        from,
        sent_at: stamp(&value["timestamp"]),
        kind: kind.clone(),
        body: String::new(),
        context: text(&value["context"]["id"]),
        reply: None,
        media: None,
    };
    match kind.as_str() {
        "text" => inbound.body = text(&value["text"]["body"]).unwrap_or_default(),
        "interactive" => {
            let reply = &value["interactive"];
            let picked = match text(&reply["type"]).as_deref() {
                Some("list_reply") => &reply["list_reply"],
                _ => &reply["button_reply"],
            };
            if let Some(id) = text(&picked["id"]) {
                let title = text(&picked["title"]).unwrap_or_default();
                inbound.kind = "button_reply".into();
                inbound.body = title.clone();
                inbound.reply = Some(Reply { id, title });
            }
        }
        // A quick reply button on a template.
        "button" => {
            let title = text(&value["button"]["text"]).unwrap_or_default();
            inbound.kind = "button_reply".into();
            inbound.body = title.clone();
            inbound.reply = text(&value["button"]["payload"]).map(|id| Reply { id, title });
        }
        "image" | "video" | "document" | "sticker" => {
            inbound.media = media(&value[&kind], false);
            inbound.body = text(&value[&kind]["caption"]).unwrap_or_default();
        }
        "audio" => {
            let voice = value["audio"]["voice"].as_bool().unwrap_or(false);
            inbound.media = media(&value["audio"], voice);
            if voice {
                inbound.kind = "voice".into();
            }
        }
        _ => {}
    }
    inbound.body = cut(&inbound.body, MAX_BODY);
    Some(inbound)
}

fn status(value: &Value) -> Option<StatusUpdate> {
    let status = WaStatus::parse(text(&value["status"])?.as_str())
        .filter(|status| status.rank().is_some() || *status == WaStatus::Failed)?;
    let error = value["errors"]
        .as_array()
        .and_then(|errors| errors.first())
        .map(|error| {
            let code = error["code"]
                .as_i64()
                .map(|code| format!(" (code {code})"))
                .unwrap_or_default();
            let words = text(&error["message"])
                .or_else(|| text(&error["title"]))
                .unwrap_or_else(|| "Delivery failed.".into());
            cut(&format!("{words}{code}"), 500)
        });
    Some(StatusUpdate {
        wamid: text(&value["id"])?,
        status,
        at: stamp(&value["timestamp"]),
        error,
    })
}

/// Reads every message and status update in a webhook body. Unknown fields are skipped.
pub fn parse(body: &Value) -> Payload {
    let mut payload = Payload::default();
    let changes = body["entry"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|entry| entry["changes"].as_array().into_iter().flatten());
    for change in changes {
        if change["field"].as_str().is_some_and(|field| field != "messages") {
            continue;
        }
        let value = &change["value"];
        payload
            .messages
            .extend(value["messages"].as_array().into_iter().flatten().filter_map(message));
        payload
            .statuses
            .extend(value["statuses"].as_array().into_iter().flatten().filter_map(status));
    }
    payload
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn wrap(value: Value) -> Value {
        json!({
            "object": "whatsapp_business_account",
            "entry": [{ "id": "1", "changes": [{ "field": "messages", "value": value }] }],
        })
    }

    #[test]
    fn the_signature_must_match_the_raw_body() {
        let body = br#"{"object":"whatsapp_business_account"}"#;
        let header = sign("app-secret", body);
        assert!(header.starts_with("sha256="));
        assert!(signature_valid("app-secret", body, Some(&header)));
        assert!(!signature_valid("other-secret", body, Some(&header)));
        assert!(!signature_valid("app-secret", b"{}", Some(&header)));
        assert!(!signature_valid(
            "app-secret",
            body,
            Some(header.trim_start_matches("sha256="))
        ));
        assert!(!signature_valid("app-secret", body, Some("sha256=zz")));
        assert!(!signature_valid("app-secret", body, None));
    }

    #[test]
    fn a_known_vector_matches() {
        // RFC 4231 test case 2.
        let header = sign("Jefe", b"what do ya want for nothing?");
        assert_eq!(
            header,
            "sha256=5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn reads_text_buttons_and_media() {
        let payload = parse(&wrap(json!({
            "messaging_product": "whatsapp",
            "messages": [
                { "from": "15550100123", "id": "wamid.1", "timestamp": "1767225600", "type": "text",
                  "text": { "body": "Hello" } },
                { "from": "15550100123", "id": "wamid.2", "timestamp": "1767225601", "type": "interactive",
                  "context": { "from": "15550100999", "id": "wamid.card" },
                  "interactive": { "type": "button_reply", "button_reply": { "id": "task:7:done", "title": "Done" } } },
                { "from": "15550100123", "id": "wamid.3", "timestamp": "1767225602", "type": "image",
                  "image": { "id": "media-1", "mime_type": "image/jpeg", "caption": "Receipt" } },
                { "from": "15550100123", "id": "wamid.4", "timestamp": "1767225603", "type": "audio",
                  "audio": { "id": "media-2", "mime_type": "audio/ogg; codecs=opus", "voice": true } },
                { "from": "15550100123", "id": "wamid.5", "type": "button",
                  "button": { "payload": "task:7:snooze", "text": "Later" } },
                { "from": "15550100123", "type": "text", "text": { "body": "no id" } },
            ],
        })));
        assert_eq!(payload.messages.len(), 5);
        let text = &payload.messages[0];
        assert_eq!((text.kind.as_str(), text.body.as_str()), ("text", "Hello"));
        assert_eq!(text.sent_at, Timestamp::from_second(1_767_225_600).ok());
        let tap = &payload.messages[1];
        assert_eq!(tap.kind, "button_reply");
        assert_eq!(tap.context.as_deref(), Some("wamid.card"));
        assert_eq!(tap.reply.as_ref().unwrap().id, "task:7:done");
        let image = &payload.messages[2];
        assert!(image.album_item());
        assert_eq!(image.body, "Receipt");
        assert_eq!(image.media.as_ref().unwrap().mime.as_deref(), Some("image/jpeg"));
        let voice = &payload.messages[3];
        assert_eq!(voice.kind, "voice");
        assert!(voice.media.as_ref().unwrap().voice);
        assert_eq!(payload.messages[4].reply.as_ref().unwrap().id, "task:7:snooze");
    }

    #[test]
    fn reads_status_updates_and_their_errors() {
        let payload = parse(&wrap(json!({
            "statuses": [
                { "id": "wamid.out", "status": "delivered", "timestamp": "1767225600", "recipient_id": "15550100123" },
                { "id": "wamid.bad", "status": "failed", "timestamp": "1767225601",
                  "errors": [{ "code": 131047, "title": "Re-engagement message" }] },
                { "id": "wamid.odd", "status": "received" },
            ],
        })));
        assert_eq!(payload.statuses.len(), 2);
        assert_eq!(payload.statuses[0].status, WaStatus::Delivered);
        assert_eq!(payload.statuses[1].status, WaStatus::Failed);
        assert_eq!(
            payload.statuses[1].error.as_deref(),
            Some("Re-engagement message (code 131047)")
        );
    }

    #[test]
    fn other_fields_and_shapes_are_skipped() {
        let body = json!({
            "entry": [{ "changes": [{ "field": "account_update", "value": { "messages": [
                { "from": "1", "id": "x", "type": "text", "text": { "body": "hi" } }
            ] } }] }],
        });
        assert_eq!(parse(&body), Payload::default());
        assert_eq!(parse(&json!("nonsense")), Payload::default());
    }
}
