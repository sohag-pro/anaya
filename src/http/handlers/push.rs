//! The browser side of web push: the public key, subscribing, unsubscribing and a test message.

use laravel::auth::Authenticated;
use laravel::config::Section;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::InvalidInput;
use serde_json::{Value, json};

use crate::config::push::Push;
use crate::models::{PushSubscription, User};
use crate::push::{self, Notification};

const ENDPOINT_MAX: usize = 500;
const KEY_MAX: usize = 255;
const LABEL_MAX: usize = 191;

struct Subscription {
    endpoint: String,
    p256dh: String,
    auth: String,
    label: Option<String>,
}

fn text(body: &Value, pointer: &str) -> Option<String> {
    body.pointer(pointer)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn parse(body: &Value) -> Result<Subscription, InvalidInput> {
    let mut errors = InvalidInput::new();
    let endpoint = text(body, "/endpoint").unwrap_or_default();
    if !endpoint.starts_with("https://") || endpoint.len() > ENDPOINT_MAX {
        errors.add("endpoint", "The browser sent a push address this app can't use.");
    }
    let p256dh = text(body, "/keys/p256dh").unwrap_or_default();
    let auth = text(body, "/keys/auth").unwrap_or_default();
    if p256dh.is_empty() || p256dh.len() > KEY_MAX || auth.is_empty() || auth.len() > KEY_MAX {
        errors.add("keys", "The browser sent incomplete push keys.");
    }
    let label = text(body, "/label").map(|label| label.chars().take(LABEL_MAX).collect());
    if errors.is_empty() {
        Ok(Subscription {
            endpoint,
            p256dh,
            auth,
            label,
        })
    } else {
        Err(errors)
    }
}

/// Saves the browser's subscription, or refreshes its keys if it subscribed before.
pub async fn subscribe(
    Authenticated(user): Authenticated<User>,
    config: Section<Push>,
    request: Request,
) -> laravel::Result<Response> {
    if !config.enabled() {
        return Ok((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "message": "Push is off on this server." })),
        )
            .into_response());
    }
    let body = request.json::<Value>().unwrap_or(Value::Null);
    let input = parse(&body)?;
    let label = input
        .label
        .or_else(|| {
            request
                .header("user-agent")
                .map(|ua| ua.chars().take(LABEL_MAX).collect())
        })
        .unwrap_or_else(|| "This browser".into());

    let existing = PushSubscription::query()
        .filter(PushSubscription::endpoint.eq(&input.endpoint))
        .first()
        .await?;
    match existing {
        // Another account's browser: never move it over.
        Some(subscription) if subscription.user_id != user.id => {
            return Ok((
                StatusCode::CONFLICT,
                Json(json!({ "message": "This browser belongs to another account." })),
            )
                .into_response());
        }
        Some(mut subscription) => {
            update!(subscription {
                p256dh: input.p256dh,
                auth: input.auth,
                label: label
            })
            .await?;
        }
        None => {
            create!(PushSubscription {
                user_id: user.id,
                endpoint: input.endpoint,
                p256dh: input.p256dh,
                auth: input.auth,
                label: label,
            })
            .await?;
        }
    }
    Ok((StatusCode::CREATED, Json(json!({ "subscribed": true }))).into_response())
}

/// Forgets the browser that sent its endpoint, after it unsubscribed itself.
pub async fn unsubscribe(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let body = request.json::<Value>().unwrap_or(Value::Null);
    if let Some(endpoint) = text(&body, "/endpoint") {
        PushSubscription::query()
            .filter(PushSubscription::user_id.eq(user.id))
            .filter(PushSubscription::endpoint.eq(endpoint))
            .delete()
            .await?;
    }
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// Forgets a browser from the list in Settings.
pub async fn destroy(Authenticated(user): Authenticated<User>, Params(id): Params<u64>) -> laravel::Result<Redirect> {
    PushSubscription::query()
        .filter(PushSubscription::user_id.eq(user.id))
        .filter(PushSubscription::id.eq(id))
        .delete()
        .await?;
    Ok(Redirect::back().with("status", "Browser removed."))
}

/// Sends a test notification to every subscribed browser.
pub async fn test(Authenticated(user): Authenticated<User>) -> laravel::Result<Redirect> {
    let notification = Notification::new(
        "Anaya",
        "Notifications work on this browser.",
        "/settings/notifications",
    )
    .tag("settings", "test")
    .browsers_only();
    let sent = push::notify(user.id, &notification).await;
    let status = match sent {
        0 => "No browser took the test. Check that notifications are on.".to_owned(),
        1 => "Sent to 1 browser.".to_owned(),
        n => format!("Sent to {n} browsers."),
    };
    Ok(Redirect::back().with("status", status))
}
