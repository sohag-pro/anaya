//! The Assistant: one conversation that answers from the owner's own notes, tasks, people and
//! spending, plans the day, briefs twice a day, reads the Claude limits, and turns statements
//! into tasks, notes and expenses after the owner confirms.
//!
//! Every channel comes in through [`intake`]: the web page and WhatsApp free text alike. A turn
//! stores the owner's message and a pending reply, then [`answer::Answer`] fills the reply in the
//! background. Text leaves only through the model gateway, which masks personal data and fails
//! closed, and only after the code and secret guard lets it through.

pub mod answer;
pub mod brief;
pub mod capture;
pub mod cite;
pub mod coach;
pub mod context;
pub mod guard;
pub mod intent;
pub mod plan;

use async_trait::async_trait;
use laravel::cache;
use laravel::db::Json;
use laravel::model::{create, update};
use laravel::queue::{Queueable, job};
use laravel::time::{Timestamp, ToSpan};
use serde_json::Value;

use crate::llm::{self, Purpose};
use crate::models::{AssistantMessage, AssistantRole, AssistantSession, AssistantStatus, WaButton};
use crate::whatsapp::cards::{CardHandler, ReplyId};
use crate::whatsapp::{self, Outgoing};

pub use answer::Answer;

/// The longest turn the owner may send.
pub const MAX_CHARS: usize = 2000;
/// Minutes without a message before a session moves to the archive.
pub const IDLE_MINUTES: i64 = 60;
/// Sessions listed on the page.
pub const RAIL: u64 = 30;
/// Messages shown for one session.
pub const HISTORY: u64 = 200;
/// Days a hidden session is kept before it is deleted.
pub const HIDDEN_DAYS: i64 = 30;
pub const TITLE_MAX: usize = 60;
pub const SUMMARY_MAX: usize = 140;
/// Hits an archive search returns.
pub const SEARCH_HITS: u64 = 20;
pub const SEARCH_MAX: usize = 120;
/// The card kind on WhatsApp buttons.
pub const CARD: &str = "assistant";

/// Where a turn came from, and so where its reply goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Web,
    WhatsApp,
}

impl Channel {
    pub fn key(self) -> &'static str {
        match self {
            Channel::Web => "web",
            Channel::WhatsApp => "whatsapp",
        }
    }
}

/// A turn the intake refused, with the reason to show.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct Refused(pub String);

/// What [`intake`] stored.
pub struct Turn {
    pub session: AssistantSession,
    pub question: AssistantMessage,
    pub reply: AssistantMessage,
}

/// Checks a turn's length. Returns the trimmed text.
pub fn check(text: &str) -> Result<String, Refused> {
    let text = text.trim();
    if text.is_empty() {
        return Err(Refused("Write something first.".into()));
    }
    if text.chars().count() > MAX_CHARS {
        return Err(Refused(format!(
            "That is too long. Keep a message under {MAX_CHARS} characters."
        )));
    }
    Ok(text.to_owned())
}

/// The one way in. Stores the owner's message and a pending reply in the active session, then
/// queues the answer. With the sync queue the reply is done when this returns.
pub async fn intake(
    user_id: u64,
    channel: Channel,
    text: &str,
    wamid: Option<String>,
) -> laravel::Result<Result<Turn, Refused>> {
    let text = match check(text) {
        Ok(text) => text,
        Err(refused) => return Ok(Err(refused)),
    };
    let mut session = active(user_id).await?;
    let question = post(&mut session, AssistantRole::Owner, &text, channel, None).await?;
    let mut reply = create!(AssistantMessage {
        session_id: session.id,
        role: AssistantRole::Assistant,
        body: "",
        status: AssistantStatus::Pending,
        mode: "chat",
        sources: None::<Json<Value>>,
        payload: None::<Json<Value>>,
        channel: channel.key(),
        wamid: wamid,
        provider: None::<String>,
        model: None::<String>,
    })
    .await?;
    touch(&mut session, 1).await?;
    Answer { message_id: reply.id }.dispatch().await?;
    if let Some(fresh) = AssistantMessage::find(reply.id).await? {
        reply = fresh;
    }
    Ok(Ok(Turn {
        session,
        question,
        reply,
    }))
}

/// The session the next turn joins: the newest one still open and not idle, or a new one. One
/// caller at a time, so two quick turns never open two sessions.
pub async fn active(user_id: u64) -> laravel::Result<AssistantSession> {
    let found = cache::lock(&format!("assistant.session.{user_id}"), 10.seconds())?
        .block(5.seconds())
        .get(async || {
            if let Some(session) = open(user_id).await? {
                return Ok(session);
            }
            fresh(user_id).await
        })
        .await?;
    Ok(found)
}

/// The newest session that is neither archived, hidden nor idle.
pub async fn open(user_id: u64) -> laravel::Result<Option<AssistantSession>> {
    let since = laravel::now().timestamp() - IDLE_MINUTES.minutes();
    let session = AssistantSession::query()
        .filter(AssistantSession::user_id.eq(user_id))
        .filter(AssistantSession::archived_at.is_null())
        .filter(AssistantSession::hidden_at.is_null())
        .order_by(AssistantSession::id.desc())
        .first()
        .await?;
    Ok(session.filter(|session| session.last_message_at.is_none_or(|at| at >= since)))
}

/// Starts a new session, archiving any open one first.
pub async fn fresh(user_id: u64) -> laravel::Result<AssistantSession> {
    let open_ones = AssistantSession::query()
        .filter(AssistantSession::user_id.eq(user_id))
        .filter(AssistantSession::archived_at.is_null())
        .filter(AssistantSession::hidden_at.is_null())
        .get()
        .await?;
    for mut session in open_ones {
        archive(&mut session).await?;
    }
    create!(AssistantSession {
        user_id: user_id,
        title: None::<String>,
        summary: None::<String>,
        last_message_at: None::<Timestamp>,
        archived_at: None::<Timestamp>,
        hidden_at: None::<Timestamp>,
        message_count: 0,
    })
    .await
}

/// Adds a finished message to a session.
pub async fn post(
    session: &mut AssistantSession,
    role: AssistantRole,
    body: &str,
    channel: Channel,
    reply: Option<&answer::Reply>,
) -> laravel::Result<AssistantMessage> {
    let (mode, sources, payload) = match reply {
        Some(reply) => (reply.mode, reply.sources_json(), reply.payload.clone().map(Json)),
        None => ("chat", None, None),
    };
    let message = create!(AssistantMessage {
        session_id: session.id,
        role: role,
        body: body,
        status: AssistantStatus::Done,
        mode: mode,
        sources: sources,
        payload: payload,
        channel: channel.key(),
        wamid: None::<String>,
        provider: reply.and_then(|reply| reply.provider.clone()),
        model: reply.and_then(|reply| reply.model.clone()),
    })
    .await?;
    touch(session, 1).await?;
    Ok(message)
}

async fn touch(session: &mut AssistantSession, added: i32) -> laravel::Result<()> {
    let count = session.message_count + added;
    update!(session {
        last_message_at: Some(laravel::now().timestamp()),
        archived_at: None::<Timestamp>,
        message_count: count,
    })
    .await
}

/// Moves a session to the archive and names it.
pub async fn archive(session: &mut AssistantSession) -> laravel::Result<()> {
    if session.archived_at.is_some() {
        return Ok(());
    }
    update!(session {
        archived_at: Some(laravel::now().timestamp())
    })
    .await?;
    if session.title.is_none() && session.message_count > 0 {
        TitleSession { session_id: session.id }.dispatch().await?;
    }
    Ok(())
}

/// Brings an archived or hidden session back as the open one.
pub async fn restore(session: &mut AssistantSession) -> laravel::Result<()> {
    let others = AssistantSession::query()
        .filter(AssistantSession::user_id.eq(session.user_id))
        .filter(AssistantSession::id.ne(session.id))
        .filter(AssistantSession::archived_at.is_null())
        .filter(AssistantSession::hidden_at.is_null())
        .get()
        .await?;
    for mut other in others {
        archive(&mut other).await?;
    }
    update!(session {
        archived_at: None::<Timestamp>,
        hidden_at: None::<Timestamp>,
        last_message_at: Some(laravel::now().timestamp()),
    })
    .await
}

pub async fn hide(session: &mut AssistantSession) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    update!(session {
        archived_at: Some(session.archived_at.unwrap_or(now)),
        hidden_at: Some(now),
    })
    .await
}

pub async fn retitle(session: &mut AssistantSession, title: &str) -> laravel::Result<()> {
    let title: String = title.trim().chars().take(TITLE_MAX).collect();
    update!(session {
        title: (!title.is_empty()).then_some(title)
    })
    .await
}

/// Archives idle sessions and deletes hidden ones past their keep. Runs every five minutes.
pub async fn sweep() -> laravel::Result<usize> {
    let now = laravel::now().timestamp();
    let idle = AssistantSession::query()
        .filter(AssistantSession::archived_at.is_null())
        .filter(AssistantSession::last_message_at.lt(now - IDLE_MINUTES.minutes()))
        .get()
        .await?;
    let count = idle.len();
    for mut session in idle {
        archive(&mut session).await?;
    }
    AssistantSession::query()
        .filter(AssistantSession::hidden_at.lt(now - (HIDDEN_DAYS * 24).hours()))
        .delete()
        .await?;
    Ok(count)
}

/// Messages whose text holds `query`, newest first, in sessions the owner has not hidden.
pub async fn search(user_id: u64, query: &str) -> laravel::Result<Vec<(AssistantMessage, AssistantSession)>> {
    let query: String = query.trim().chars().take(SEARCH_MAX).collect();
    if query.chars().count() < 2 {
        return Ok(Vec::new());
    }
    let sessions = AssistantSession::query()
        .filter(AssistantSession::user_id.eq(user_id))
        .filter(AssistantSession::hidden_at.is_null())
        .get()
        .await?;
    let ids: Vec<u64> = sessions.iter().map(|session| session.id).collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let found = AssistantMessage::query()
        .filter(AssistantMessage::session_id.is_in(ids))
        .filter(AssistantMessage::body.contains(query))
        .order_by(AssistantMessage::id.desc())
        .limit(SEARCH_HITS)
        .get()
        .await?;
    Ok(found
        .into_iter()
        .filter_map(|message| {
            let session = sessions
                .iter()
                .find(|session| session.id == message.session_id)?
                .clone();
            Some((message, session))
        })
        .collect())
}

/// A session's name: its title, or its first words.
pub fn fallback_title(first_line: &str) -> String {
    let line = first_line.lines().next().unwrap_or_default().trim();
    let mut title: String = line.chars().take(TITLE_MAX).collect();
    if line.chars().count() > TITLE_MAX {
        title = title.trim_end().chars().take(TITLE_MAX - 1).collect::<String>() + "…";
    }
    title
}

/// Names an archived session from its transcript, falling back to the owner's first line.
#[derive(Queueable)]
pub struct TitleSession {
    pub session_id: u64,
}

#[derive(serde::Deserialize)]
struct Titled {
    title: String,
    #[serde(default)]
    summary: Option<String>,
}

const TITLE_PROMPT: &str = "You name a conversation between a person and their assistant. Give a title of at most 8 words in sentence case, and a one-sentence summary. Answer as {\"title\": \"...\", \"summary\": \"...\"}.";

#[job(tries = 1, timeout = 2.minutes())]
impl TitleSession {
    async fn handle(self) -> laravel::Result<()> {
        let Some(mut session) = AssistantSession::find(self.session_id).await? else {
            return Ok(());
        };
        if session.title.is_some() {
            return Ok(());
        }
        let messages = AssistantMessage::query()
            .filter(AssistantMessage::session_id.eq(session.id))
            .filter(AssistantMessage::status.eq(AssistantStatus::Done))
            .order_by(AssistantMessage::id)
            .limit(40)
            .get()
            .await?;
        let Some(first) = messages.iter().find(|message| message.role == AssistantRole::Owner) else {
            return Ok(());
        };
        let fallback = fallback_title(&first.body);
        let mut transcript = String::new();
        for message in &messages {
            let who = match message.role {
                AssistantRole::Owner => "Owner",
                AssistantRole::Assistant => "Assistant",
            };
            transcript.push_str(&format!("{who}: {}\n", message.body));
        }
        let transcript: String = transcript.chars().take(4000).collect();
        let named = match guard::check(&transcript) {
            Some(_) => None,
            None => llm::ask(Purpose::AssistantTitle)
                .system(TITLE_PROMPT)
                .user(transcript)
                .json()
                .send()
                .await
                .ok()
                .and_then(|answer| answer.json::<Titled>().ok()),
        };
        let (title, summary) = match named {
            Some(named) if !named.title.trim().is_empty() => (
                named.title.trim().chars().take(TITLE_MAX).collect::<String>(),
                named
                    .summary
                    .map(|summary| summary.trim().chars().take(SUMMARY_MAX).collect::<String>())
                    .filter(|summary| !summary.is_empty()),
            ),
            _ => (fallback, None),
        };
        update!(session {
            title: Some(title),
            summary: summary,
        })
        .await
    }
}

/// Whether owner free text on WhatsApp goes to the Assistant: a model is set up and the owner
/// left it on.
pub async fn answers_whatsapp() -> laravel::Result<bool> {
    let config = laravel::config().section::<crate::config::llm::Llm>().clone();
    Ok(config.configured() && crate::settings::get_bool("assistant.whatsapp").await?)
}

/// Sends a finished reply to WhatsApp, quoting the owner's message, with the card's buttons.
pub async fn to_whatsapp(message: &AssistantMessage) -> laravel::Result<()> {
    let text = whatsapp_text(message);
    let mut outgoing = Outgoing::new(text).quiet().alert(CARD);
    if let Some(wamid) = &message.wamid {
        outgoing = outgoing.reply_to(wamid.clone());
    }
    let buttons = card_buttons(message);
    if !buttons.is_empty() {
        outgoing = outgoing.card(CARD, message.id, buttons);
    }
    whatsapp::send(outgoing).await.map(|_| ())
}

fn whatsapp_text(message: &AssistantMessage) -> String {
    let sources: Vec<cite::Source> = message
        .sources_value()
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|source| {
            let kind = match source["kind"].as_str()? {
                "note" => "note",
                "task" => "task",
                "person" => "person",
                _ => "expense",
            };
            Some(cite::Source::new(
                kind,
                source["id"].as_u64()?,
                source["title"].as_str()?,
            ))
        })
        .collect();
    cite::plain(&message.body, &sources)
}

fn button(message: &AssistantMessage, action: &str, title: &str) -> WaButton {
    WaButton {
        id: ReplyId::format(CARD, message.id, action),
        title: title.into(),
    }
}

/// The buttons a reply's card offers right now, if any.
pub fn card_buttons(message: &AssistantMessage) -> Vec<WaButton> {
    let payload = message.payload_value();
    match (message.mode.as_str(), payload["state"].as_str()) {
        ("capture", Some("proposed")) => vec![
            button(message, "confirm", "Save"),
            button(message, "switch", capture::switch_label(&payload)),
            button(message, "cancel", "Cancel"),
        ],
        ("plan", Some("proposed")) => vec![
            button(message, "apply", "Apply plan"),
            button(message, "cancel", "Dismiss"),
        ],
        ("plan", Some("applied")) => vec![button(message, "undo", "Undo plan")],
        _ => Vec::new(),
    }
}

/// Acts on a card: a capture's confirm, switch or cancel, a plan's apply, undo or cancel.
/// Returns the short confirmation to show.
pub async fn act(message: &mut AssistantMessage, action: &str) -> laravel::Result<String> {
    let session = AssistantSession::find(message.session_id).await?;
    let user_id = session.map(|session| session.user_id).unwrap_or_default();
    match message.mode.as_str() {
        "capture" => capture::act(user_id, message, action).await,
        "plan" => plan::act(user_id, message, action).await,
        _ => Ok("That card no longer does anything.".into()),
    }
}

/// Files a reply in Notes as a markdown note, once. Returns the note's id.
pub async fn save_reply(message: &mut AssistantMessage) -> laravel::Result<Option<u64>> {
    if message.role != AssistantRole::Assistant || message.status != AssistantStatus::Done {
        return Ok(None);
    }
    let mut payload = match message.payload_value() {
        Value::Object(map) => Value::Object(map),
        _ => serde_json::json!({}),
    };
    if let Some(id) = payload["savedNoteId"].as_u64() {
        return Ok(Some(id));
    }
    let text = whatsapp_text(message);
    let note = crate::notes::capture_text(&text, "assistant-reply.md", None, None).await?;
    payload["savedNoteId"] = serde_json::json!(note.id);
    update!(message {
        payload: Some(Json(payload))
    })
    .await?;
    Ok(Some(note.id))
}

/// Assistant cards on WhatsApp: the buttons under a capture or a day plan.
pub struct AssistantCard;

#[async_trait]
impl CardHandler for AssistantCard {
    fn kind(&self) -> &'static str {
        CARD
    }

    async fn handle(&self, reference: &str, action: &str) -> laravel::Result<String> {
        let Ok(id) = reference.parse::<u64>() else {
            return Ok("That card is gone.".into());
        };
        let Some(mut message) = AssistantMessage::find(id).await? else {
            return Ok("That card is gone.".into());
        };
        act(&mut message, action).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_must_have_words_and_fit() {
        assert_eq!(check("  hello  ").unwrap(), "hello");
        assert!(check("   ").is_err());
        assert!(check(&"a".repeat(MAX_CHARS)).is_ok());
        assert!(check(&"a".repeat(MAX_CHARS + 1)).is_err());
    }

    #[test]
    fn fallback_titles_are_the_first_line_cut_short() {
        assert_eq!(fallback_title("Plan my day\nand more"), "Plan my day");
        let long = "word ".repeat(30);
        let title = fallback_title(&long);
        assert_eq!(title.chars().count(), TITLE_MAX);
        assert!(title.ends_with('…'));
    }
}
