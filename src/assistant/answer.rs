//! The reply pipeline. One job fills in a pending reply: it decides the intent, runs the brief,
//! the limit outlook, a capture, a day plan or a chat answer, and sends the reply to WhatsApp
//! when the turn came from there.

use laravel::db::Json;
use laravel::model::update;
use laravel::queue::{Queueable, job};
use serde_json::{Value, json};

use crate::llm::{self, Purpose};
use crate::models::{AssistantMessage, AssistantRole, AssistantSession, AssistantStatus, Person};

use super::cite::{self, Source};
use super::intent::{self, Intent};
use super::{brief, capture, coach, context, guard, plan};

/// A reply before it is stored.
#[derive(Debug, Clone)]
pub struct Reply {
    pub body: String,
    pub mode: &'static str,
    pub sources: Vec<Source>,
    pub payload: Option<Value>,
    pub provider: Option<String>,
    pub model: Option<String>,
}

impl Reply {
    pub fn new(mode: &'static str, body: impl Into<String>) -> Self {
        Self {
            body: body.into(),
            mode,
            sources: Vec::new(),
            payload: None,
            provider: None,
            model: None,
        }
    }

    pub fn error(body: impl Into<String>) -> Self {
        Self::new("error", body)
    }

    pub fn payload(mut self, payload: Value) -> Self {
        self.payload = Some(payload);
        self
    }

    pub fn sources_json(&self) -> Option<Json<Value>> {
        (!self.sources.is_empty()).then(|| Json(json!(self.sources)))
    }
}

/// What the owner reads when the guard stops a turn.
pub const GUARDED: &str =
    "That looks like code or a secret, so it was not sent to a model. Ask about it without pasting it.";

/// Fills in one pending reply.
#[derive(Queueable)]
pub struct Answer {
    pub message_id: u64,
}

#[job(tries = 1, timeout = 5.minutes())]
impl Answer {
    async fn handle(self) -> laravel::Result<()> {
        let Some(mut message) = AssistantMessage::find(self.message_id).await? else {
            return Ok(());
        };
        if message.status != AssistantStatus::Pending {
            return Ok(());
        }
        let Some(session) = AssistantSession::find(message.session_id).await? else {
            return Ok(());
        };
        let question = AssistantMessage::query()
            .filter(AssistantMessage::session_id.eq(session.id))
            .filter(AssistantMessage::role.eq(AssistantRole::Owner))
            .filter(AssistantMessage::id.lt(message.id))
            .order_by(AssistantMessage::id.desc())
            .first()
            .await?;
        let reply = match question {
            Some(question) => match respond(&session, &question, message.id).await {
                Ok(reply) => reply,
                Err(error) => {
                    tracing::warn!(%error, "the Assistant could not answer");
                    Reply::error("Something went wrong while answering. Try again.")
                }
            },
            None => Reply::error("There was nothing to answer."),
        };
        let status = if reply.mode == "error" {
            AssistantStatus::Failed
        } else {
            AssistantStatus::Done
        };
        update!(message {
            body: reply.body.clone(),
            status: status,
            mode: reply.mode,
            sources: reply.sources_json(),
            payload: reply.payload.clone().map(Json),
            provider: reply.provider.clone(),
            model: reply.model.clone(),
        })
        .await?;
        if message.channel == super::Channel::WhatsApp.key() {
            super::to_whatsapp(&message).await?;
        }
        Ok(())
    }
}

/// Names of people the owner keeps, folded, so a mention routes to People.
async fn known_names() -> laravel::Result<Vec<String>> {
    let people = Person::query()
        .filter(Person::deleted_at.is_null())
        .limit(1000)
        .get()
        .await?;
    Ok(people
        .into_iter()
        .flat_map(|person| [Some(person.display_name), person.nickname])
        .flatten()
        .map(|name| name.to_lowercase())
        .collect())
}

/// Answers one owner turn.
pub async fn respond(session: &AssistantSession, question: &AssistantMessage, reply_id: u64) -> laravel::Result<Reply> {
    let text = question.body.trim();
    let names = known_names().await?;
    let intent = match intent::route(text, &names) {
        Intent::General | Intent::Spend if capture::is_typed_spend(text).await? => Intent::Capture,
        intent => intent,
    };
    match intent {
        Intent::Brief => brief::now(session.user_id).await,
        Intent::Limits => coach::outlook().await,
        Intent::Plan => plan::propose(session.user_id).await,
        Intent::Capture => {
            if guard::check(text).is_some() {
                return Ok(Reply::error(GUARDED));
            }
            match capture::propose(text, &question.channel).await? {
                Some(reply) => Ok(reply),
                None => chat(session, reply_id, text, Intent::General).await,
            }
        }
        Intent::Spend | Intent::Notes | Intent::People | Intent::General => chat(session, reply_id, text, intent).await,
    }
}

const SYSTEM: &str = "You are Anaya's Assistant, the private helper of one person who runs their life and work from Anaya. Anaya has these modules: Tasks, Calendar, Notes, People, Money, SMS, WhatsApp, Mail, Repositories, Internet, Power, Car, Server, Services and Backups.

Answer in plain, short sentences. Use the context you are given: the owner's notes, open tasks, people and spending. When a sentence rests on a record from the context, put that record's marker, such as [[note:12]] or [[task:3]], right after the sentence. Never invent a marker or cite a record you were not given. If the context does not answer the question, say so in one sentence, then answer from general knowledge if you can. Tokens such as ⟦PHONE_1⟧ stand for private details: repeat them exactly and never guess what they hide. Never output JSON.";

/// A chat answer grounded in the context for `intent`.
pub async fn chat(session: &AssistantSession, reply_id: u64, text: &str, intent: Intent) -> laravel::Result<Reply> {
    if guard::check(text).is_some() {
        return Ok(Reply::error(GUARDED));
    }
    let question = text
        .strip_prefix(intent::NOTES_PREFIX)
        .map(str::trim)
        .filter(|rest| !rest.is_empty())
        .unwrap_or(text);
    let context = context::build(session.id, reply_id, question, intent).await?;
    let user = format!("{}## Question\n{question}", context.text);
    let answer = match llm::ask(Purpose::AssistantAnswer)
        .system(SYSTEM)
        .user(user)
        .send()
        .await
    {
        Ok(answer) => answer,
        Err(error) => return Ok(Reply::error(error.0)),
    };
    let (body, cited) = cite::keep(&answer.text, &context.sources);
    if body.is_empty() {
        return Ok(Reply::error("The model's answer was empty. Try again."));
    }
    let from_notes = cited.iter().any(|source| source.kind == "note");
    let mode = match (intent, from_notes) {
        (_, true) => "notes",
        (Intent::Notes, false) => "general",
        _ => "chat",
    };
    Ok(Reply {
        body,
        mode,
        sources: cited,
        payload: None,
        provider: Some(answer.provider),
        model: Some(answer.model),
    })
}
