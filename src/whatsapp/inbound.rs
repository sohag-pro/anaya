//! Routing what the owner sends. Each stored message is routed once in the background: a button
//! tap goes to its card's handler, a few commands answer at once, photos, videos and documents
//! sent together become one album in Notes, and a voice note is kept for later.

use laravel::db::Json;
use laravel::model::update;
use laravel::queue::{Queueable, job};
use laravel::storage;
use laravel::time::Timestamp;

use crate::models::{WaDirection, WaMedia, WaStatus, WhatsAppMessage};
use crate::notes;

use super::client::Cloud;
use super::{Outgoing, cards, webhook};

/// Routes one stored message.
#[derive(Queueable)]
pub struct HandleInbound {
    pub message_id: u64,
}

#[job(tries = 3, backoff = 10.seconds(), timeout = 2.minutes())]
impl HandleInbound {
    async fn handle(self) -> laravel::Result<()> {
        let Some(message) = WhatsAppMessage::find(self.message_id).await? else {
            return Ok(());
        };
        if message.status != WaStatus::Received {
            return Ok(());
        }
        let cloud = laravel::resolve::<dyn Cloud>().await?;
        handle(&*cloud, message).await
    }
}

async fn processed(message: &mut WhatsAppMessage, media: Option<WaMedia>) -> laravel::Result<()> {
    match media {
        Some(media) => {
            update!(message {
                status: WaStatus::Processed,
                status_at: Some(Timestamp::now()),
                media: Some(Json(media)),
            })
            .await
        }
        None => {
            update!(message {
                status: WaStatus::Processed,
                status_at: Some(Timestamp::now()),
            })
            .await
        }
    }
}

async fn answer(message: &WhatsAppMessage, text: impl Into<String>) -> laravel::Result<()> {
    let mut outgoing = Outgoing::new(text).quiet().alert("reply");
    if let Some(wamid) = &message.wamid {
        outgoing = outgoing.reply_to(wamid.clone());
    }
    super::send(outgoing).await.map(|_| ())
}

pub const HELP: &str = "Anaya listens here for button taps, photos, videos, documents and voice notes. Anything else you write goes to the Assistant.\n\n/status: how long WhatsApp stays open\n/help: this list";

/// Hands owner free text to the Assistant, which replies in the thread. Stays quiet when the
/// Assistant is off or no model is set up.
async fn ask_assistant(message: &WhatsAppMessage) -> laravel::Result<()> {
    if message.body.trim().starts_with('/') || !crate::assistant::answers_whatsapp().await? {
        return Ok(());
    }
    let Some(owner) = crate::internet::alerts::owner().await? else {
        return Ok(());
    };
    let turn = crate::assistant::intake(
        owner.id,
        crate::assistant::Channel::WhatsApp,
        message.body.as_str(),
        message.wamid.clone(),
    )
    .await?;
    if let Err(refused) = turn {
        answer(message, refused.0).await?;
    }
    Ok(())
}

/// What a text command answers, or None for ordinary text.
pub async fn command(text: &str) -> laravel::Result<Option<String>> {
    let word = text.split_whitespace().next().unwrap_or_default().to_ascii_lowercase();
    Ok(match word.as_str() {
        "/status" => {
            let window = super::window().await?;
            Some(match window.until.filter(|_| window.open) {
                Some(until) => format!("WhatsApp is open until {}.", super::clock(until).await?),
                None => "WhatsApp is closed.".into(),
            })
        }
        "/help" | "/start" => Some(HELP.into()),
        _ => None,
    })
}

/// Routes one message the owner sent. Album items wait for [`FlushAlbum`].
pub async fn handle(cloud: &dyn Cloud, mut message: WhatsAppMessage) -> laravel::Result<()> {
    if let Some(wamid) = &message.wamid
        && let Err(error) = cloud.mark_read(wamid).await
    {
        tracing::warn!(%error, "WhatsApp read receipt failed");
    }
    super::flush_held(cloud).await?;
    match message.kind.as_str() {
        kind if webhook::is_album_kind(kind) => {}
        "button_reply" => {
            let reply = match message.reply_id.as_deref() {
                Some(id) => cards::route(id, message.context_wamid.as_deref()).await?,
                None => "That button no longer does anything.".into(),
            };
            processed(&mut message, None).await?;
            answer(&message, reply).await?;
        }
        "text" => {
            let reply = command(&message.body).await?;
            processed(&mut message, None).await?;
            match reply {
                Some(reply) => answer(&message, reply).await?,
                None => ask_assistant(&message).await?,
            }
        }
        "voice" | "audio" => {
            let media = save_voice(cloud, &message).await?;
            let reply = if media.storage_path.is_some() {
                "Voice note saved. Anaya can't transcribe it yet."
            } else {
                "That voice note could not be saved."
            };
            processed(&mut message, Some(media)).await?;
            answer(&message, reply).await?;
        }
        _ => {
            processed(&mut message, None).await?;
            answer(&message, HELP).await?;
        }
    }
    Ok(())
}

fn extension(mime: Option<&str>, fallback: &str) -> String {
    let mime = mime.unwrap_or_default().split(';').next().unwrap_or_default().trim();
    match mime {
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        "video/mp4" => "mp4",
        "video/3gpp" => "3gp",
        "audio/ogg" => "ogg",
        "audio/mpeg" => "mp3",
        "audio/mp4" | "audio/aac" => "m4a",
        "application/pdf" => "pdf",
        _ => fallback,
    }
    .to_owned()
}

/// The file name a media item is saved under.
pub fn file_name(message: &WhatsAppMessage, media: &WaMedia) -> String {
    if let Some(name) = media.filename.as_deref().filter(|name| !name.trim().is_empty()) {
        return name.trim().to_owned();
    }
    let stamp = message
        .sent_at
        .unwrap_or(message.created_at)
        .strftime("%Y%m%d-%H%M%S")
        .to_string();
    let fallback = if message.kind == "voice" || message.kind == "audio" {
        "ogg"
    } else {
        "bin"
    };
    format!(
        "whatsapp-{}-{stamp}-{}.{}",
        message.kind,
        message.id,
        extension(media.mime.as_deref(), fallback)
    )
}

async fn save_voice(cloud: &dyn Cloud, message: &WhatsAppMessage) -> laravel::Result<WaMedia> {
    let Some(mut media) = message.media_info() else {
        return Ok(WaMedia {
            skipped: Some("No media id.".into()),
            ..WaMedia::default()
        });
    };
    match cloud.download(&media.id).await {
        Ok(download) => {
            let now = laravel::now();
            let path = format!(
                "whatsapp/voice/{}/{:02}/{}",
                now.year(),
                now.month(),
                file_name(message, &media)
            );
            storage::put(&path, &download.bytes).await?;
            media.size_bytes = Some(download.bytes.len() as u64);
            media.mime = media.mime.or(download.mime);
            media.storage_path = Some(path);
        }
        Err(error) => media.skipped = Some(error.to_string().chars().take(200).collect()),
    }
    Ok(media)
}

/// Saves a sender's waiting photos, videos and documents to Notes, a while after the last one
/// arrived, so an album sent as many messages lands as one packet.
#[derive(Queueable)]
pub struct FlushAlbum {
    pub peer: String,
}

#[job(tries = 1, timeout = 2.minutes(), debounce_for = 20.seconds(), max_wait = 2.minutes())]
impl FlushAlbum {
    fn debounce_id(&self) -> String {
        self.peer.clone()
    }

    async fn handle(self) -> laravel::Result<()> {
        let cloud = laravel::resolve::<dyn Cloud>().await?;
        flush_album(&*cloud, &self.peer).await.map(|_| ())
    }
}

fn noun(kind: &str) -> &'static str {
    match kind {
        "image" => "photo",
        "video" => "video",
        _ => "document",
    }
}

/// What the owner reads once an album is saved.
pub fn album_reply(saved: &[&str], skipped: usize) -> String {
    let mut text = match saved {
        [] => "Nothing was saved.".to_owned(),
        [kind] => format!("Saved to Notes: 1 {}.", noun(kind)),
        many => format!("Saved to Notes: {} items in one packet.", many.len()),
    };
    if skipped > 0 {
        text.push_str(&format!(" {skipped} skipped."));
    }
    text
}

/// Saves every waiting album item from `peer`. Returns how many were saved.
pub async fn flush_album(cloud: &dyn Cloud, peer: &str) -> laravel::Result<usize> {
    let waiting = WhatsAppMessage::query()
        .filter(WhatsAppMessage::direction.eq(WaDirection::In))
        .filter(WhatsAppMessage::status.eq(WaStatus::Received))
        .filter(WhatsAppMessage::kind.is_in(["image", "video", "document"]))
        .filter(WhatsAppMessage::peer.eq(peer))
        .order_by(WhatsAppMessage::id)
        .get()
        .await?;
    if waiting.is_empty() {
        return Ok(0);
    }
    let mut files = Vec::new();
    let mut skipped = Vec::new();
    for message in waiting {
        let Some(mut media) = message.media_info() else {
            skipped.push((message, None));
            continue;
        };
        match cloud.download(&media.id).await {
            Ok(download) if download.bytes.len() as u64 > notes::MAX_FILE_BYTES => {
                media.skipped = Some("Larger than Notes takes.".into());
                skipped.push((message, Some(media)));
            }
            Ok(download) => files.push((message, media, download)),
            Err(error) => {
                media.skipped = Some(error.to_string().chars().take(200).collect());
                skipped.push((message, Some(media)));
            }
        }
    }
    let packet = if files.len() > 1 {
        let title = files
            .iter()
            .map(|(message, _, _)| message.body.trim().to_owned())
            .find(|caption| !caption.is_empty())
            .unwrap_or_else(|| "WhatsApp album".into());
        Some(notes::new_packet(&title, None).await?)
    } else {
        None
    };
    let mut kinds = Vec::new();
    let mut last = None;
    for (mut message, mut media, download) in files {
        let name = file_name(&message, &media);
        let mime = media.mime.clone().or(download.mime);
        let caption = (!message.body.trim().is_empty()).then(|| message.body.to_string());
        let note = notes::capture_file(
            &download.bytes,
            mime.as_deref(),
            &name,
            caption.as_deref(),
            packet.as_ref().map(|packet| packet.id),
        )
        .await?;
        media.note_id = Some(note.id);
        media.packet_id = packet.as_ref().map(|packet| packet.id);
        media.size_bytes = Some(download.bytes.len() as u64);
        processed(&mut message, Some(media)).await?;
        kinds.push(message.kind.clone());
        last = Some(message);
    }
    let skipped_count = skipped.len();
    for (mut message, media) in skipped {
        processed(&mut message, media).await?;
        if last.is_none() {
            last = Some(message);
        }
    }
    let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
    if let Some(message) = last {
        answer(&message, album_reply(&kinds, skipped_count)).await?;
    }
    Ok(kinds.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_album_reply_counts_what_was_saved() {
        assert_eq!(album_reply(&["image"], 0), "Saved to Notes: 1 photo.");
        assert_eq!(album_reply(&["document"], 1), "Saved to Notes: 1 document. 1 skipped.");
        assert_eq!(
            album_reply(&["image", "video", "image"], 0),
            "Saved to Notes: 3 items in one packet."
        );
        assert_eq!(album_reply(&[], 2), "Nothing was saved. 2 skipped.");
    }

    #[test]
    fn extensions_follow_the_mime_type() {
        assert_eq!(extension(Some("audio/ogg; codecs=opus"), "bin"), "ogg");
        assert_eq!(extension(Some("image/jpeg"), "bin"), "jpg");
        assert_eq!(extension(None, "bin"), "bin");
    }
}
