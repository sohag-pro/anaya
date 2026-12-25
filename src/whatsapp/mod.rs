//! WhatsApp: the owner's phone channel over the Meta WhatsApp Cloud API.
//!
//! The webhook stores every message to and from the owner's number with its body encrypted, and
//! follows each outbound message's delivery reports. Free-form messages only reach the owner
//! inside the 24 hour window that opens with each of their messages; outside it an urgent alert
//! goes as the approved critical template, and a button card waits for the owner's next message.
//! Other modules reach the owner with [`tell`]. Bodies never go to the app log.

pub mod cards;
pub mod client;
pub mod inbound;
pub mod webhook;

use laravel::db::Json;
use laravel::model::{create, update};
use laravel::queue::{Queueable, job};
use laravel::storage;
use laravel::time::{Timestamp, ToSpan};

use crate::config::whatsapp::WhatsApp;
use crate::models::{WaButton, WaDirection, WaStatus, WhatsAppMessage};

use client::{ApiError, Cloud, Outbound};

pub fn config() -> WhatsApp {
    let app = laravel::config();
    app.section::<WhatsApp>().clone()
}

/// How long a window stays open after the owner's last message.
pub const WINDOW_HOURS: i64 = 24;
/// How long a held card waits for the window before it is dropped.
pub const HOLD_DAYS: i64 = 7;

/// The 24 hour customer-service window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub open: bool,
    /// When the window closes, or closed. Unset before the owner's first message.
    pub until: Option<Timestamp>,
    pub last_inbound: Option<Timestamp>,
    pub last_outbound: Option<Timestamp>,
}

impl Window {
    /// A window that opened with a message sent at `last_inbound`, read at `now`.
    pub fn at(last_inbound: Option<Timestamp>, last_outbound: Option<Timestamp>, now: Timestamp) -> Window {
        let until = last_inbound.map(|at| at + WINDOW_HOURS.hours());
        Window {
            open: until.is_some_and(|until| until > now),
            until,
            last_inbound,
            last_outbound,
        }
    }

    /// Minutes left while the window is open.
    pub fn minutes_left(&self, now: Timestamp) -> Option<i64> {
        let until = self.until.filter(|_| self.open)?;
        Some((until.as_second() - now.as_second()).div_euclid(60))
    }
}

async fn latest(direction: WaDirection) -> laravel::Result<Option<Timestamp>> {
    let mut query = WhatsAppMessage::query().filter(WhatsAppMessage::direction.eq(direction));
    query = match direction {
        WaDirection::In => query,
        WaDirection::Out => query.filter(WhatsAppMessage::wamid.is_not_null()),
    };
    Ok(query
        .filter(WhatsAppMessage::sent_at.is_not_null())
        .order_by(WhatsAppMessage::sent_at.desc())
        .first()
        .await?
        .and_then(|message| message.sent_at))
}

/// The window as it stands now.
pub async fn window() -> laravel::Result<Window> {
    Ok(Window::at(
        latest(WaDirection::In).await?,
        latest(WaDirection::Out).await?,
        Timestamp::now(),
    ))
}

/// Whether messages may go out: the server is set up and the owner left alerts on.
pub async fn enabled() -> laravel::Result<bool> {
    Ok(config().configured() && crate::settings::get_bool("whatsapp.enabled").await?)
}

/// One message for the owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outgoing {
    pub text: String,
    pub buttons: Vec<WaButton>,
    pub card_kind: Option<String>,
    pub card_ref: Option<String>,
    pub alert: Option<String>,
    /// Reaches the owner outside the window too, as the critical template.
    pub urgent: bool,
    pub reply_to: Option<String>,
}

impl Outgoing {
    /// An urgent text: free-form inside the window, the critical template outside it.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            buttons: Vec::new(),
            card_kind: None,
            card_ref: None,
            alert: None,
            urgent: true,
            reply_to: None,
        }
    }

    /// Adds buttons routed to the card handler for `kind`, acting on `reference`.
    pub fn card(mut self, kind: &str, reference: impl std::fmt::Display, buttons: Vec<WaButton>) -> Self {
        self.card_kind = Some(kind.to_owned());
        self.card_ref = Some(reference.to_string());
        self.buttons = buttons.into_iter().take(client::MAX_BUTTONS).collect();
        self
    }

    /// Adds buttons. The card is recorded from their ids, shaped `kind:reference:action`.
    pub fn buttons(mut self, buttons: Vec<WaButton>) -> Self {
        let card = buttons.iter().find_map(|button| cards::ReplyId::parse(&button.id));
        if let Some(card) = card {
            self.card_kind = Some(card.kind);
            self.card_ref = Some(card.reference);
        }
        self.buttons = buttons.into_iter().take(client::MAX_BUTTONS).collect();
        self
    }

    /// Names what sent the message, such as `tasks` or `window_reminder_30`.
    pub fn alert(mut self, alert: impl Into<String>) -> Self {
        self.alert = Some(alert.into().chars().take(60).collect());
        self
    }

    /// Not worth the template: skipped outside the window.
    pub fn quiet(mut self) -> Self {
        self.urgent = false;
        self
    }

    pub fn reply_to(mut self, wamid: impl Into<String>) -> Self {
        self.reply_to = Some(wamid.into());
        self
    }
}

/// Sends `text` with up to three buttons to the owner, never failing the caller. Inside the
/// window it goes as a free-form message; outside it, as the critical template, and the buttons
/// follow on the owner's next message. A button id shaped `kind:reference:action` routes the tap
/// back to the card handler for `kind`. Returns the recorded message, or None when WhatsApp is off.
pub async fn tell(text: impl Into<String>, buttons: Vec<WaButton>) -> Option<WhatsAppMessage> {
    match send(Outgoing::new(text).buttons(buttons)).await {
        Ok(message) => message,
        Err(error) => {
            tracing::warn!(%error, "WhatsApp message could not be queued");
            None
        }
    }
}

/// Records a message and queues it. Returns None when WhatsApp is off.
pub async fn send(outgoing: Outgoing) -> laravel::Result<Option<WhatsAppMessage>> {
    if !enabled().await? {
        return Ok(None);
    }
    let message = record(outgoing).await?;
    SendWhatsApp { message_id: message.id }.dispatch().await?;
    WhatsAppMessage::find(message.id).await
}

/// Records a message without queueing it, for a caller that sends it at once with [`deliver`].
/// Returns None when the server is not set up.
pub async fn record_now(outgoing: Outgoing) -> laravel::Result<Option<WhatsAppMessage>> {
    if !config().configured() {
        return Ok(None);
    }
    record(outgoing).await.map(Some)
}

async fn record(outgoing: Outgoing) -> laravel::Result<WhatsAppMessage> {
    let owner = config().owner().unwrap_or_default();
    let kind = if outgoing.buttons.is_empty() {
        "text"
    } else {
        "interactive"
    };
    let buttons = (!outgoing.buttons.is_empty()).then(|| Json(outgoing.buttons.clone()));
    let text: String = outgoing.text.chars().take(client::MAX_TEXT).collect();
    create!(WhatsAppMessage {
        wamid: None::<String>,
        direction: WaDirection::Out,
        kind: kind,
        peer: owner,
        body: text,
        status: WaStatus::Queued,
        error: None::<String>,
        sent_at: None::<Timestamp>,
        status_at: None::<Timestamp>,
        context_wamid: outgoing.reply_to,
        reply_id: None::<String>,
        card_kind: outgoing.card_kind,
        card_ref: outgoing.card_ref,
        buttons: buttons,
        alert: outgoing.alert,
        template: false,
        urgent: outgoing.urgent,
        media: None::<Json<crate::models::WaMedia>>,
    })
    .await
}

/// Sends one recorded message in the background. Timeouts and rate limits retry.
#[derive(Queueable)]
pub struct SendWhatsApp {
    pub message_id: u64,
}

#[job(tries = 3, backoff = [10.seconds(), 30.seconds(), 90.seconds()], timeout = 1.minutes())]
impl SendWhatsApp {
    async fn handle(self) -> laravel::Result<()> {
        let Some(mut message) = WhatsAppMessage::find(self.message_id).await? else {
            return Ok(());
        };
        if !matches!(message.status, WaStatus::Queued | WaStatus::Failed) {
            return Ok(());
        }
        let cloud = laravel::resolve::<dyn Cloud>().await?;
        match deliver(&*cloud, &mut message, false).await? {
            Err(error) if error.retryable() => Err(laravel::Error::msg(error.to_string())),
            _ => Ok(()),
        }
    }
}

fn outbound_of(message: &WhatsAppMessage) -> Outbound {
    let buttons = message.button_list();
    if buttons.is_empty() {
        Outbound::Text {
            body: message.body.to_string(),
        }
    } else {
        Outbound::Buttons {
            body: message.body.to_string(),
            buttons,
        }
    }
}

async fn sent(message: &mut WhatsAppMessage, wamid: String) -> laravel::Result<()> {
    let now = Timestamp::now();
    update!(message {
        wamid: Some(wamid),
        status: WaStatus::Sent,
        error: None::<String>,
        sent_at: Some(now),
        status_at: Some(now),
    })
    .await
}

async fn failed(message: &mut WhatsAppMessage, error: &ApiError) -> laravel::Result<()> {
    let words: String = error.to_string().chars().take(500).collect();
    update!(message {
        status: WaStatus::Failed,
        error: Some(words),
        status_at: Some(Timestamp::now()),
    })
    .await
}

/// Sends a recorded message now. `force` skips the window check, for the Settings test.
/// The outer result is a database failure; the inner one is what the Graph API said.
pub async fn deliver(
    cloud: &dyn Cloud,
    message: &mut WhatsAppMessage,
    force: bool,
) -> laravel::Result<Result<(), ApiError>> {
    let window = window().await?;
    if window.open || force {
        let reply_to = message.context_wamid.clone();
        let mut result = cloud
            .send(&message.peer, &outbound_of(message), reply_to.as_deref())
            .await;
        if reply_to.is_some()
            && result
                .as_ref()
                .is_err_and(|error| !error.retryable() && !error.window_closed())
        {
            // The quoted message may be gone: send it unthreaded.
            result = cloud.send(&message.peer, &outbound_of(message), None).await;
        }
        match result {
            Ok(wamid) => {
                sent(message, wamid).await?;
                return Ok(Ok(()));
            }
            Err(error) if error.window_closed() && !force => {}
            Err(error) => {
                failed(message, &error).await?;
                return Ok(Err(error));
            }
        }
    }
    if !message.urgent {
        update!(message {
            status: WaStatus::SkippedWindow,
            status_at: Some(Timestamp::now()),
        })
        .await?;
        return Ok(Ok(()));
    }
    let config = config();
    let template = Outbound::Template {
        name: config.critical_template.clone(),
        lang: config.critical_template_lang.clone(),
        param: message.body.to_string(),
    };
    let result = cloud.send(&message.peer, &template, None).await;
    if message.button_list().is_empty() {
        return Ok(match result {
            Ok(wamid) => {
                sent(message, wamid).await?;
                update!(message {
                    kind: "template",
                    template: true
                })
                .await?;
                Ok(())
            }
            Err(error) => {
                failed(message, &error).await?;
                Err(error)
            }
        });
    }
    // The card waits for the window; the template tells the owner something is waiting.
    update!(message {
        status: WaStatus::Held,
        status_at: Some(Timestamp::now()),
    })
    .await?;
    let mut notice = create!(WhatsAppMessage {
        wamid: None::<String>,
        direction: WaDirection::Out,
        kind: "template",
        peer: message.peer.clone(),
        body: message.body.to_string(),
        status: WaStatus::Queued,
        error: None::<String>,
        sent_at: None::<Timestamp>,
        status_at: None::<Timestamp>,
        context_wamid: None::<String>,
        reply_id: None::<String>,
        card_kind: None::<String>,
        card_ref: None::<String>,
        buttons: None::<Json<Vec<WaButton>>>,
        alert: message.alert.clone(),
        template: true,
        urgent: true,
        media: None::<Json<crate::models::WaMedia>>,
    })
    .await?;
    Ok(match result {
        Ok(wamid) => {
            sent(&mut notice, wamid).await?;
            Ok(())
        }
        Err(error) => {
            failed(&mut notice, &error).await?;
            Err(error)
        }
    })
}

/// Sends the cards that waited for the window, now that the owner wrote. Cards older than a
/// week are dropped. Returns how many went out.
pub async fn flush_held(cloud: &dyn Cloud) -> laravel::Result<usize> {
    let held = WhatsAppMessage::query()
        .filter(WhatsAppMessage::direction.eq(WaDirection::Out))
        .filter(WhatsAppMessage::status.eq(WaStatus::Held))
        .order_by(WhatsAppMessage::id)
        .get()
        .await?;
    let cutoff = Timestamp::now() - (HOLD_DAYS * 24).hours();
    let mut flushed = 0;
    for mut message in held {
        if message.created_at < cutoff {
            update!(message {
                status: WaStatus::SkippedWindow,
                status_at: Some(Timestamp::now()),
            })
            .await?;
            continue;
        }
        match cloud.send(&message.peer, &outbound_of(&message), None).await {
            Ok(wamid) => {
                sent(&mut message, wamid).await?;
                flushed += 1;
            }
            Err(error) => failed(&mut message, &error).await?,
        }
    }
    Ok(flushed)
}

/// Applies a delivery report. Statuses never move backwards; a failure keeps the Graph error.
pub async fn apply_status(report: &webhook::StatusUpdate) -> laravel::Result<bool> {
    let Some(mut message) = WhatsAppMessage::query()
        .filter(WhatsAppMessage::wamid.eq(report.wamid.as_str()))
        .first()
        .await?
    else {
        return Ok(false);
    };
    let at = report.at.or_else(|| Some(Timestamp::now()));
    if report.status == WaStatus::Failed {
        let error = report.error.clone().unwrap_or_else(|| "Delivery failed.".into());
        update!(message {
            status: WaStatus::Failed,
            error: Some(error),
            status_at: at,
        })
        .await?;
        return Ok(true);
    }
    let ahead = match (message.status.rank(), report.status.rank()) {
        (Some(now), Some(next)) => next > now,
        _ => false,
    };
    if ahead {
        update!(message {
            status: report.status,
            status_at: at,
        })
        .await?;
    }
    Ok(ahead)
}

/// What storing an inbound message did.
pub enum Stored {
    Fresh(WhatsAppMessage),
    Duplicate(WhatsAppMessage),
}

async fn by_wamid(wamid: &str) -> laravel::Result<Option<WhatsAppMessage>> {
    WhatsAppMessage::query()
        .filter(WhatsAppMessage::wamid.eq(wamid))
        .first()
        .await
}

/// Stores an inbound message once. Meta retries a webhook until it gets a 200, so a message seen
/// before is returned as it was.
pub async fn store(inbound: &webhook::Inbound) -> laravel::Result<Stored> {
    if let Some(found) = by_wamid(&inbound.wamid).await? {
        return Ok(Stored::Duplicate(found));
    }
    let created = create!(WhatsAppMessage {
        wamid: Some(inbound.wamid.clone()),
        direction: WaDirection::In,
        kind: inbound.kind.clone(),
        peer: inbound.from.clone(),
        body: inbound.body.clone(),
        status: WaStatus::Received,
        error: None::<String>,
        sent_at: inbound.sent_at.or_else(|| Some(Timestamp::now())),
        status_at: Some(Timestamp::now()),
        context_wamid: inbound.context.clone(),
        reply_id: inbound
            .reply
            .as_ref()
            .map(|reply| reply.id.chars().take(120).collect::<String>()),
        card_kind: None::<String>,
        card_ref: None::<String>,
        buttons: None::<Json<Vec<WaButton>>>,
        alert: None::<String>,
        template: false,
        urgent: false,
        media: inbound.media.clone().map(Json),
    })
    .await;
    match created {
        Ok(message) => Ok(Stored::Fresh(message)),
        // A retry raced this one: the other row wins.
        Err(error) => match by_wamid(&inbound.wamid).await {
            Ok(Some(found)) => Ok(Stored::Duplicate(found)),
            _ => Err(error),
        },
    }
}

/// The clock time in the owner's timezone, such as `14:05`.
pub async fn clock(at: Timestamp) -> laravel::Result<String> {
    let zone = crate::settings::timezone().await?;
    Ok(at.to_zoned_datetime(zone).strftime("%H:%M").to_string())
}

/// The reminder lead due now: the smallest configured lead the remaining minutes fall within.
pub fn due_lead(leads: &[i64], minutes_left: i64) -> Option<i64> {
    leads.iter().copied().filter(|lead| minutes_left <= *lead).min()
}

/// Reminds the owner before the window closes, once per lead per window. Runs every minute.
pub async fn remind_window() -> laravel::Result<()> {
    if !enabled().await? || !crate::settings::get_bool("whatsapp.window_reminders").await? {
        return Ok(());
    }
    let window = window().await?;
    let now = Timestamp::now();
    let (Some(left), Some(until), Some(opened)) = (window.minutes_left(now), window.until, window.last_inbound) else {
        return Ok(());
    };
    let leads = config().reminder_leads();
    let Some(lead) = due_lead(&leads, left) else {
        return Ok(());
    };
    let alert = format!("window_reminder_{lead}");
    let already = WhatsAppMessage::query()
        .filter(WhatsAppMessage::direction.eq(WaDirection::Out))
        .filter(WhatsAppMessage::alert.eq(alert.as_str()))
        .filter(WhatsAppMessage::created_at.ge(opened))
        .count()
        .await?;
    if already > 0 {
        return Ok(());
    }
    let closes = clock(until).await?;
    let last = leads.iter().min() == Some(&lead);
    let text = if last {
        format!("WhatsApp closes at {closes}. Reply with anything now to keep alerts coming here.")
    } else {
        format!("WhatsApp closes at {closes}. Reply with anything to keep it open.")
    };
    send(Outgoing::new(text).quiet().alert(alert)).await?;
    Ok(())
}

/// Deletes messages past their retention, with any voice note files. Returns how many went.
pub async fn purge() -> laravel::Result<u64> {
    let cutoff = Timestamp::now() - (config().retention_days.max(1) * 24).hours();
    let old = WhatsAppMessage::query()
        .filter(WhatsAppMessage::created_at.lt(cutoff))
        .filter(WhatsAppMessage::media.is_not_null())
        .get()
        .await?;
    for message in old {
        if let Some(path) = message.media_info().and_then(|media| media.storage_path) {
            storage::delete(&path).await?;
        }
    }
    WhatsAppMessage::query()
        .filter(WhatsAppMessage::created_at.lt(cutoff))
        .delete()
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_lasts_a_day_from_the_last_message() {
        let now = Timestamp::from_second(1_767_225_600).unwrap();
        assert!(!Window::at(None, None, now).open);
        let fresh = Window::at(Some(now - 1.hours()), None, now);
        assert!(fresh.open);
        assert_eq!(fresh.until, Some(now + 23.hours()));
        assert_eq!(fresh.minutes_left(now), Some(23 * 60));
        let stale = Window::at(Some(now - 25.hours()), None, now);
        assert!(!stale.open);
        assert_eq!(stale.minutes_left(now), None);
    }

    #[test]
    fn the_smallest_lead_reached_is_due() {
        assert_eq!(due_lead(&[60, 30], 90), None);
        assert_eq!(due_lead(&[60, 30], 60), Some(60));
        assert_eq!(due_lead(&[60, 30], 45), Some(60));
        assert_eq!(due_lead(&[60, 30], 12), Some(30));
        assert_eq!(due_lead(&[], 12), None);
    }

    #[test]
    fn buttons_record_their_card() {
        let outgoing = Outgoing::new("Pay the rent").buttons(vec![
            WaButton {
                id: "task:9:done".into(),
                title: "Done".into(),
            },
            WaButton {
                id: "task:9:snooze".into(),
                title: "Later".into(),
            },
        ]);
        assert_eq!(outgoing.card_kind.as_deref(), Some("task"));
        assert_eq!(outgoing.card_ref.as_deref(), Some("9"));
        assert!(outgoing.urgent);
        assert!(!Outgoing::new("x").quiet().urgent);
    }
}
