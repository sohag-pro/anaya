use laravel::crypt::Encrypted;
use laravel::db::Json;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum WaDirection {
    In,
    Out,
}

impl WaDirection {
    pub fn as_str(self) -> &'static str {
        match self {
            WaDirection::In => "in",
            WaDirection::Out => "out",
        }
    }
}

/// Where a message stands. Outbound messages climb queued, sent, delivered, read and never move
/// back; inbound ones are received, then processed once routed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum WaStatus {
    Queued,
    Sent,
    Delivered,
    Read,
    Failed,
    /// Outside the 24 hour window and not urgent, so never sent.
    SkippedWindow,
    /// A button card that waits for the window: the template went out in its place, and the card
    /// follows on the owner's next message.
    Held,
    Received,
    Processed,
}

impl WaStatus {
    pub const ALL: [WaStatus; 9] = [
        WaStatus::Queued,
        WaStatus::Sent,
        WaStatus::Delivered,
        WaStatus::Read,
        WaStatus::Failed,
        WaStatus::SkippedWindow,
        WaStatus::Held,
        WaStatus::Received,
        WaStatus::Processed,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            WaStatus::Queued => "queued",
            WaStatus::Sent => "sent",
            WaStatus::Delivered => "delivered",
            WaStatus::Read => "read",
            WaStatus::Failed => "failed",
            WaStatus::SkippedWindow => "skipped_window",
            WaStatus::Held => "held",
            WaStatus::Received => "received",
            WaStatus::Processed => "processed",
        }
    }

    pub fn parse(value: &str) -> Option<WaStatus> {
        WaStatus::ALL.into_iter().find(|status| status.as_str() == value)
    }

    /// The delivery rank of an outbound status, so a late `sent` never overwrites `read`.
    pub fn rank(self) -> Option<u8> {
        match self {
            WaStatus::Queued => Some(0),
            WaStatus::Sent => Some(1),
            WaStatus::Delivered => Some(2),
            WaStatus::Read => Some(3),
            _ => None,
        }
    }
}

/// One button on a card. The id comes back when the owner taps it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaButton {
    pub id: String,
    pub title: String,
}

/// A media item that came in: what the Graph API said about it and where it went.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaMedia {
    /// The Graph API media id, valid for about 30 days.
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    /// A voice note recorded in WhatsApp, not an audio file sent as one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub voice: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
    /// Where a voice note was saved in storage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage_path: Option<String>,
    /// The note an image, video or document became.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub packet_id: Option<u64>,
    /// Why the item was not saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skipped: Option<String>,
}

#[model(table = "whatsapp_messages")]
pub struct WhatsAppMessage {
    pub id: u64,
    /// The Graph API message id. Unset until an outbound message is accepted.
    pub wamid: Option<String>,
    pub direction: WaDirection,
    /// text, interactive, button_reply, template, image, video, document, audio, voice, or the
    /// Graph API's name for anything else.
    pub kind: String,
    /// The other side: the owner's number.
    pub peer: String,
    #[serde(skip)]
    pub body: Encrypted<String>,
    pub status: WaStatus,
    pub error: Option<String>,
    /// When the message was sent, by the owner for inbound ones and by Anaya for outbound ones.
    pub sent_at: Option<Timestamp>,
    pub status_at: Option<Timestamp>,
    /// The message this one quotes or answers: the card for a button tap.
    pub context_wamid: Option<String>,
    /// The id of the button the owner tapped.
    pub reply_id: Option<String>,
    /// The handler a card's buttons route to, and what they act on.
    pub card_kind: Option<String>,
    pub card_ref: Option<String>,
    pub buttons: Option<Json<Vec<WaButton>>>,
    /// What sent the message, such as `test` or `window_reminder_60`.
    pub alert: Option<String>,
    /// Sent as the critical template because the window was closed.
    pub template: bool,
    /// Reaches the owner outside the window too, as the critical template.
    pub urgent: bool,
    pub media: Option<Json<WaMedia>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl WhatsAppMessage {
    pub fn media_info(&self) -> Option<WaMedia> {
        self.media.as_ref().map(|media| media.0.clone())
    }

    pub fn button_list(&self) -> Vec<WaButton> {
        self.buttons
            .as_ref()
            .map(|buttons| buttons.0.clone())
            .unwrap_or_default()
    }
}
