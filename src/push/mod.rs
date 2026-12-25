//! Web push: the one sender every module uses to reach the owner's browsers.
//!
//! A send never fails the caller. Errors are logged, and a browser the push service says is gone
//! (404 or 410) is forgotten. Every notification is mirrored to WhatsApp too, when it is set up.

use std::time::Duration;

use base64ct::{Base64UrlUnpadded, Encoding as _};
use laravel::http::client;
use laravel::model::update;
use serde::Serialize;
use web_push_native::jwt_simple::algorithms::{ECDSAP256PublicKeyLike as _, ES256KeyPair};
use web_push_native::p256::PublicKey;
use web_push_native::{Auth, WebPushBuilder};

use crate::config::push::Push;
use crate::models::PushSubscription;
use crate::whatsapp::Outgoing;

/// What the service worker shows. `tag` replaces an earlier notification with the same tag.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Notification {
    pub title: String,
    pub body: String,
    pub url: String,
    pub tag: String,
    /// Whether the WhatsApp copy may use the template outside the 24 hour window.
    #[serde(skip)]
    pub urgent: bool,
    #[serde(skip)]
    pub whatsapp: Mirror,
}

/// What WhatsApp gets for a notification.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Mirror {
    /// The title, the body and a link, as text.
    #[default]
    Text,
    /// A message of its own, such as a card with buttons.
    Message(Box<Outgoing>),
    /// Browsers only.
    Off,
}

impl Notification {
    pub fn new(title: impl Into<String>, body: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
            url: url.into(),
            tag: "anaya".into(),
            urgent: false,
            whatsapp: Mirror::Text,
        }
    }

    /// Reaches WhatsApp outside the 24 hour window too, as the critical template.
    pub fn urgent(mut self) -> Self {
        self.urgent = true;
        self
    }

    /// Sends this message to WhatsApp in place of the text copy.
    pub fn whatsapp(mut self, outgoing: Outgoing) -> Self {
        self.whatsapp = Mirror::Message(Box::new(outgoing));
        self
    }

    /// Keeps the notification off WhatsApp.
    pub fn browsers_only(mut self) -> Self {
        self.whatsapp = Mirror::Off;
        self
    }

    /// The WhatsApp copy, or None for browsers only.
    pub fn outgoing(&self, app_url: &str) -> Option<Outgoing> {
        let module = self.tag.split('-').next().unwrap_or("anaya");
        let outgoing = match &self.whatsapp {
            Mirror::Off => return None,
            Mirror::Message(outgoing) => (**outgoing).clone(),
            Mirror::Text => {
                let mut text = format!("*{}*", self.title.trim());
                if !self.body.trim().is_empty() {
                    text.push('\n');
                    text.push_str(self.body.trim());
                }
                if !self.url.is_empty() {
                    text.push_str("\n\n");
                    text.push_str(app_url.trim_end_matches('/'));
                    text.push_str(&self.url);
                }
                Outgoing::new(text)
            }
        };
        let outgoing = if self.urgent { outgoing } else { outgoing.quiet() };
        Some(if outgoing.alert.is_none() {
            outgoing.alert(module)
        } else {
            outgoing
        })
    }

    /// Tags read `{module}-{id}`, so each module replaces only its own notifications.
    pub fn tag(mut self, module: &str, id: impl std::fmt::Display) -> Self {
        self.tag = format!("{module}-{id}");
        self
    }
}

/// A fresh VAPID key pair as base64url (public, private), for `push:vapid`.
pub fn generate_keys() -> (String, String) {
    let pair = ES256KeyPair::generate();
    let public = pair.public_key().public_key().to_bytes_uncompressed();
    (
        Base64UrlUnpadded::encode_string(&public),
        Base64UrlUnpadded::encode_string(&pair.to_bytes()),
    )
}

/// Sends to every browser the user subscribed and mirrors the notification to WhatsApp. Returns
/// how many took it: the browsers that accepted it, plus one when WhatsApp will reach the owner.
pub async fn notify(user_id: u64, notification: &Notification) -> usize {
    let browsers = match send(user_id, notification).await {
        Ok(sent) => sent,
        Err(error) => {
            tracing::warn!(%error, "web push failed");
            0
        }
    };
    browsers + usize::from(mirror(notification).await)
}

/// Queues the WhatsApp copy. True when it will reach the owner: inside the window, or urgent.
async fn mirror(notification: &Notification) -> bool {
    let Some(outgoing) = notification.outgoing(&laravel::config().app.url) else {
        return false;
    };
    let urgent = outgoing.urgent;
    match crate::whatsapp::send(outgoing).await {
        Ok(Some(_)) => urgent || crate::whatsapp::window().await.is_ok_and(|window| window.open),
        Ok(None) => false,
        Err(error) => {
            tracing::warn!(%error, "WhatsApp copy could not be queued");
            false
        }
    }
}

async fn send(user_id: u64, notification: &Notification) -> laravel::Result<usize> {
    let app = laravel::config();
    let config = app.section::<Push>();
    if !config.enabled() {
        return Ok(0);
    }
    let private = Base64UrlUnpadded::decode_vec(config.private_key.as_deref().unwrap_or_default())
        .map_err(|_| laravel::Error::msg("WEBPUSH_VAPID_PRIVATE_KEY is not base64url"))?;
    let pair = ES256KeyPair::from_bytes(&private).map_err(|error| laravel::Error::msg(error.to_string()))?;
    let subject = config.subject.clone().unwrap_or_else(|| app.app.url.clone());
    let body = serde_json::to_vec(notification)?;

    let subscriptions = PushSubscription::query()
        .filter(PushSubscription::user_id.eq(user_id))
        .get()
        .await?;
    let mut sent = 0;
    for mut subscription in subscriptions {
        match deliver(&subscription, &pair, &subject, config.ttl_seconds, &body).await {
            Ok(Delivery::Sent) => {
                update!(subscription {
                    last_used_at: Some(laravel::now())
                })
                .await?;
                sent += 1;
            }
            Ok(Delivery::Gone) => {
                PushSubscription::query()
                    .filter(PushSubscription::id.eq(subscription.id))
                    .delete()
                    .await?;
            }
            Ok(Delivery::Refused(status)) => {
                tracing::warn!(status, subscription = subscription.id, "push service refused a message");
            }
            Err(error) => tracing::warn!(%error, subscription = subscription.id, "web push failed"),
        }
    }
    Ok(sent)
}

enum Delivery {
    Sent,
    Gone,
    Refused(u16),
}

async fn deliver(
    subscription: &PushSubscription,
    pair: &ES256KeyPair,
    subject: &str,
    ttl_seconds: u64,
    body: &[u8],
) -> laravel::Result<Delivery> {
    let bad = |field: &str| laravel::Error::msg(format!("subscription {} has a bad {field}", subscription.id));
    let public = Base64UrlUnpadded::decode_vec(&subscription.p256dh)
        .ok()
        .and_then(|bytes| PublicKey::from_sec1_bytes(&bytes).ok())
        .ok_or_else(|| bad("p256dh"))?;
    let auth: Auth = Base64UrlUnpadded::decode_vec(&subscription.auth)
        .ok()
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| bad("auth"))?;
    let endpoint = subscription.endpoint.parse().map_err(|_| bad("endpoint"))?;

    let request = WebPushBuilder::new(endpoint, public, auth)
        .with_valid_duration(Duration::from_secs(ttl_seconds))
        .with_vapid(pair, subject)
        .build(body.to_vec())
        .map_err(|error| laravel::Error::msg(error.to_string()))?;

    let mut pending = client::post(&subscription.endpoint);
    for (name, value) in request.headers() {
        if name == "content-type" || name == "content-length" {
            continue;
        }
        pending = pending.header(name.as_str(), value.to_str().unwrap_or_default());
    }
    let response = pending.body(request.into_body(), "application/octet-stream").await?;
    let status = response.status().as_u16();

    Ok(match status {
        200..=299 => Delivery::Sent,
        404 | 410 => Delivery::Gone,
        _ => Delivery::Refused(status),
    })
}
