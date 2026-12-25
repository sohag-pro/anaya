//! WhatsApp: the Cloud API webhook, the conversation log and its settings.

use std::collections::BTreeSet;

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::{Value, json};

use super::power::same_secret;
use crate::models::{WaDirection, WhatsAppMessage};
use crate::whatsapp::client::Cloud;
use crate::whatsapp::inbound::{FlushAlbum, HandleInbound};
use crate::whatsapp::{self, Outgoing, Stored, webhook};

/// Messages on one page of the log.
pub const PAGE: u64 = 40;

fn refuse(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "message": message }))).into_response()
}

/// The challenge to echo when `query` is a subscribe request with the right verify token.
pub fn challenge(query: &str, expected: Option<&str>) -> Option<String> {
    let expected = expected.filter(|token| !token.trim().is_empty())?;
    let (mut mode, mut token, mut challenge) = (None, None, None);
    for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
        match key.as_ref() {
            "hub.mode" => mode = Some(value.into_owned()),
            "hub.verify_token" => token = Some(value.into_owned()),
            "hub.challenge" => challenge = Some(value.into_owned()),
            _ => {}
        }
    }
    let token_ok = token.is_some_and(|token| same_secret(&token, expected));
    (mode.as_deref() == Some("subscribe") && token_ok).then_some(challenge?)
}

/// `GET /api/whatsapp/webhook`: Meta checks the address by asking for the challenge back.
pub async fn verify(request: Request) -> Response {
    let config = whatsapp::config();
    match challenge(
        request.uri().query().unwrap_or_default(),
        config.verify_token.as_deref(),
    ) {
        Some(challenge) => (StatusCode::OK, challenge).into_response(),
        None => refuse(StatusCode::FORBIDDEN, "Verification failed."),
    }
}

/// `POST /api/whatsapp/webhook`. Once the signature checks out the answer is always 200, because
/// Meta retries anything else for days.
pub async fn receive(request: Request) -> laravel::Result<Response> {
    let config = whatsapp::config();
    let Some(secret) = config.app_secret.as_deref().filter(|_| config.configured()) else {
        return Ok(refuse(StatusCode::NOT_FOUND, "WhatsApp is not set up."));
    };
    let body: &[u8] = request.content().map(|bytes| bytes.as_ref()).unwrap_or_default();
    if !webhook::signature_valid(secret, body, request.header("x-hub-signature-256")) {
        return Ok(refuse(StatusCode::UNAUTHORIZED, "Bad signature."));
    }
    let Ok(parsed) = serde_json::from_slice::<Value>(body) else {
        return Ok(Json(json!({ "ok": true })).into_response());
    };
    let payload = webhook::parse(&parsed);
    let owner = config.owner().unwrap_or_default();

    for report in &payload.statuses {
        whatsapp::apply_status(report).await?;
    }
    let mut fresh = Vec::new();
    let mut albums = BTreeSet::new();
    for inbound in &payload.messages {
        if inbound.from != owner {
            tracing::warn!("WhatsApp message from a number other than the owner's was dropped");
            continue;
        }
        if let Stored::Fresh(message) = whatsapp::store(inbound).await? {
            if inbound.album_item() {
                albums.insert(message.peer.clone());
            }
            fresh.push(message.id);
        }
    }
    for message_id in &fresh {
        HandleInbound {
            message_id: *message_id,
        }
        .dispatch()
        .await?;
    }
    for peer in albums {
        FlushAlbum { peer }.dispatch().await?;
    }
    Ok(Json(json!({ "ok": true, "stored": fresh.len() })).into_response())
}

#[laravel::query]
pub struct IndexQuery {
    direction: Option<String>,
    page: Option<u64>,
}

fn message_json(message: &WhatsAppMessage) -> Value {
    let media = message.media_info();
    json!({
        "id": message.id,
        "direction": message.direction.as_str(),
        "kind": message.kind,
        "body": message.body.as_str(),
        "status": message.status.as_str(),
        "error": message.error,
        "sentAt": message.sent_at,
        "statusAt": message.status_at,
        "createdAt": message.created_at,
        "alert": message.alert,
        "template": message.template,
        "card": message.card_kind,
        "buttons": message.button_list().iter().map(|button| button.title.clone()).collect::<Vec<_>>(),
        "replyId": message.reply_id,
        "media": media.map(|media| json!({
            "mime": media.mime,
            "filename": media.filename,
            "voice": media.voice,
            "sizeBytes": media.size_bytes,
            "noteId": media.note_id,
            "packetId": media.packet_id,
            "saved": media.storage_path.is_some(),
            "skipped": media.skipped,
        })),
    })
}

async fn window_json() -> laravel::Result<Value> {
    let window = whatsapp::window().await?;
    Ok(json!({
        "open": window.open,
        "until": window.until,
        "lastInbound": window.last_inbound,
        "lastOutbound": window.last_outbound,
    }))
}

/// `GET /whatsapp`: the conversation, newest first.
pub async fn index(Query(query): Query<IndexQuery>) -> laravel::Result<Page> {
    let direction = match query.direction.as_deref() {
        Some("in") => Some(WaDirection::In),
        Some("out") => Some(WaDirection::Out),
        _ => None,
    };
    let page = query.page.unwrap_or(1).clamp(1, 1000);
    let base = || {
        let mut builder = WhatsAppMessage::query();
        if let Some(direction) = direction {
            builder = builder.filter(WhatsAppMessage::direction.eq(direction));
        }
        builder
    };
    let total = base().count().await?;
    let rows = base()
        .order_by(WhatsAppMessage::created_at.desc())
        .order_by(WhatsAppMessage::id.desc())
        .limit(PAGE)
        .offset((page - 1) * PAGE)
        .get()
        .await?;
    Ok(inertia::render(
        "WhatsApp/Index",
        props! {
            configured => whatsapp::config().configured(),
            window => window_json().await?,
            messages => rows.iter().map(message_json).collect::<Vec<_>>(),
            pagination => json!({ "page": page, "perPage": PAGE, "total": total }),
            filters => json!({ "direction": direction.map(WaDirection::as_str) }),
        },
    ))
}

/// The owner's number with all but the last four digits hidden.
pub fn masked(number: &str) -> String {
    let count = number.chars().count();
    number
        .chars()
        .enumerate()
        .map(|(index, digit)| if index + 4 < count { '•' } else { digit })
        .collect()
}

/// `GET /settings/whatsapp`.
pub async fn settings() -> laravel::Result<Page> {
    let config = whatsapp::config();
    let app_url = laravel::config().app.url.trim_end_matches('/').to_owned();
    Ok(inertia::render(
        "Settings/WhatsApp",
        props! {
            configured => config.configured(),
            missing => config.missing(),
            owner => config.owner().map(|number| masked(&number)),
            webhookUrl => format!("{app_url}/api/whatsapp/webhook"),
            template => json!({ "name": config.critical_template, "lang": config.critical_template_lang }),
            reminderLeads => config.reminder_leads(),
            retentionDays => config.retention_days,
            window => window_json().await?,
            settings => Value::Object(crate::settings::section("whatsapp").await?),
        },
    ))
}

/// `POST /settings/whatsapp/test`: sends a test message now, ignoring the window, and says what
/// the Graph API answered.
pub async fn test(cloud: Inject<dyn Cloud>) -> laravel::Result<Redirect> {
    let config = whatsapp::config();
    if !config.configured() {
        return Ok(Redirect::back().with(
            "error",
            format!("Not set up yet. Set {} on the server.", config.missing().join(", ")),
        ));
    }
    if !crate::settings::get_bool("whatsapp.enabled").await? {
        return Ok(Redirect::back().with("error", "WhatsApp alerts are off. Turn them on first."));
    }
    let Some(mut message) =
        whatsapp::record_now(Outgoing::new("Anaya can reach you on WhatsApp.").alert("test")).await?
    else {
        return Ok(Redirect::back().with("error", "WhatsApp is off."));
    };
    Ok(match whatsapp::deliver(&*cloud, &mut message, true).await? {
        Ok(()) => Redirect::back().with("status", "Sent. Check your phone."),
        Err(error) if error.window_closed() => Redirect::back().with(
            "error",
            "WhatsApp is closed. Send any message to the Anaya number first, then try again.",
        ),
        Err(error) => Redirect::back().with("error", format!("Sending failed: {error}")),
    })
}

#[cfg(test)]
mod tests {
    use super::{challenge, masked};

    #[test]
    fn the_challenge_needs_subscribe_and_the_token() {
        let good = "hub.mode=subscribe&hub.verify_token=verify-me&hub.challenge=1158201444";
        assert_eq!(challenge(good, Some("verify-me")).as_deref(), Some("1158201444"));
        assert_eq!(challenge(good, Some("other")), None);
        assert_eq!(challenge(good, None), None);
        assert_eq!(challenge(good, Some("  ")), None);
        assert_eq!(
            challenge(
                "hub.mode=unsubscribe&hub.verify_token=verify-me&hub.challenge=1",
                Some("verify-me")
            ),
            None
        );
        assert_eq!(
            challenge("hub.mode=subscribe&hub.verify_token=verify-me", Some("verify-me")),
            None
        );
    }

    #[test]
    fn the_owner_number_shows_only_its_last_digits() {
        assert_eq!(masked("15550100123"), "•••••••0123");
        assert_eq!(masked("123"), "123");
    }
}
