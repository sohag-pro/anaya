//! SMS: the gateway's ingest endpoint, the read-only log and its settings.

use laravel::db::col;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::{Value, json};

use super::power::same_secret;
use crate::models::{SmsClass, SmsMessage};
use crate::sms::{self, Incoming, Stored};

/// Messages on one page of the log.
pub const PAGE: u64 = 40;

fn reply(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "message": message }))).into_response()
}

/// `POST /api/sms/ingest`. Once the token and body check out the answer is always 2xx, because
/// the gateway retries anything else.
pub async fn ingest(request: Request) -> laravel::Result<Response> {
    let config = sms::config();
    let Some(expected) = config.ingest_token.as_deref().filter(|_| config.configured()) else {
        return Ok(reply(
            StatusCode::UNAUTHORIZED,
            "Ingest is off until SMS_INGEST_TOKEN is set.",
        ));
    };
    if !request.bearer_token().is_some_and(|token| same_secret(token, expected)) {
        return Ok(reply(StatusCode::UNAUTHORIZED, "Unauthenticated."));
    }
    let incoming = match request.json::<Value>() {
        Ok(body) => Incoming::read(&body),
        Err(_) => Err("The body must be JSON with a text field."),
    };
    let incoming = match incoming {
        Ok(incoming) => incoming,
        Err(message) => return Ok(reply(StatusCode::UNPROCESSABLE_ENTITY, message)),
    };
    Ok(match sms::store(incoming).await? {
        Stored::Fresh(message) => Json(json!({ "ok": true, "id": message.id })).into_response(),
        Stored::Duplicate(message) => Json(json!({ "ok": true, "duplicate": true, "id": message.id })).into_response(),
    })
}

#[laravel::query]
pub struct IndexQuery {
    class: Option<String>,
    q: Option<String>,
    page: Option<u64>,
}

fn message_json(message: &SmsMessage) -> Value {
    let outcome = message.routing();
    json!({
        "id": message.id,
        "sender": message.sender,
        "body": message.body.as_str(),
        "sim": message.sim,
        "sentAt": message.sent_at,
        "receivedAt": message.received_at.unwrap_or(message.created_at),
        "classification": message.classification.as_str(),
        "outcome": {
            "expenseIds": outcome.expense_ids,
            "recognizedUnparsed": outcome.recognized_unparsed,
            "webPushSent": outcome.web_push_sent,
            "otpDelivery": outcome.otp_delivery,
            "noteId": outcome.note_id,
        },
        "battery": message.battery,
        "power": message.power,
        "network": message.network,
    })
}

/// `GET /sms`: newest first, filtered by where a message went and by sender.
pub async fn index(Query(query): Query<IndexQuery>) -> laravel::Result<Page> {
    let class = query.class.as_deref().and_then(SmsClass::parse);
    let q = query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .map(|q| q.chars().take(60).collect::<String>());
    let page = query.page.unwrap_or(1).clamp(1, 1000);
    let base = || {
        let mut builder = SmsMessage::query();
        if let Some(class) = class {
            builder = builder.filter(SmsMessage::classification.eq(class));
        }
        if let Some(q) = &q {
            builder = builder.filter(col("sender").contains(q.as_str()));
        }
        builder
    };
    let total = base().count().await?;
    let rows = base()
        .order_by(SmsMessage::created_at.desc())
        .order_by(SmsMessage::id.desc())
        .limit(PAGE)
        .offset((page - 1) * PAGE)
        .get()
        .await?;
    Ok(inertia::render(
        "Sms/Index",
        props! {
            configured => sms::config().configured(),
            messages => rows.iter().map(message_json).collect::<Vec<_>>(),
            pagination => json!({ "page": page, "perPage": PAGE, "total": total }),
            filters => json!({
                "class": class.map(SmsClass::as_str),
                "q": q,
            }),
        },
    ))
}

/// `GET /settings/sms`.
pub async fn settings() -> laravel::Result<Page> {
    let config = sms::config();
    Ok(inertia::render(
        "Settings/Sms",
        props! {
            configured => config.configured(),
            retentionDays => config.retention_days,
            otpRetentionDays => config.otp_retention_days,
            settings => Value::Object(crate::settings::section("sms").await?),
        },
    ))
}
