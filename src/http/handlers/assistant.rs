//! The Assistant screen: the conversation, the session list, archive search, card actions and
//! the Assistant's settings.

use laravel::auth::Authenticated;
use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};

use crate::assistant::{self, Channel, intent};
use crate::models::{AssistantBrief, AssistantMessage, AssistantSession, User};

#[laravel::query]
pub struct IndexQuery {
    session: Option<u64>,
    ask: Option<String>,
    brief: Option<u64>,
    q: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AskForm {
    #[validate(required.message("Write something first."), max_length(2000))]
    text: String,
    session_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct TitleForm {
    #[validate(max_length(60))]
    title: Option<String>,
}

fn session_json(session: &AssistantSession) -> Value {
    json!({
        "id": session.id,
        "title": session.title,
        "summary": session.summary,
        "lastMessageAt": session.last_message_at,
        "createdAt": session.created_at,
        "archived": session.archived_at.is_some(),
        "messageCount": session.message_count,
    })
}

fn message_json(message: &AssistantMessage) -> Value {
    let actions: Vec<Value> = assistant::card_buttons(message)
        .into_iter()
        .filter_map(|button| {
            let action = button.id.rsplit(':').next()?.to_owned();
            Some(json!({ "action": action, "label": button.title }))
        })
        .collect();
    json!({
        "id": message.id,
        "role": message.role,
        "body": message.body,
        "status": message.status,
        "mode": message.mode,
        "sources": message.sources_value(),
        "payload": message.payload_value(),
        "channel": message.channel,
        "actions": actions,
        "createdAt": message.created_at,
    })
}

async fn owned_session(user: &User, id: u64) -> laravel::Result<AssistantSession> {
    match AssistantSession::find(id).await? {
        Some(session) if session.user_id == user.id && session.hidden_at.is_none() => Ok(session),
        _ => laravel::abort!(404),
    }
}

async fn owned_message(user: &User, id: u64) -> laravel::Result<AssistantMessage> {
    let Some(message) = AssistantMessage::find(id).await? else {
        laravel::abort!(404)
    };
    owned_session(user, message.session_id).await?;
    Ok(message)
}

/// The session the page opens on: the one asked for, the brief's, or the open one.
async fn shown(user: &User, query: &IndexQuery) -> laravel::Result<(Option<AssistantSession>, Option<u64>)> {
    if let Some(id) = query.session {
        return Ok((Some(owned_session(user, id).await?), None));
    }
    if let Some(id) = query.brief
        && let Some(mut brief) = AssistantBrief::find(id).await?
        && brief.user_id == user.id
    {
        if brief.seen_at.is_none() {
            update!(brief {
                seen_at: Some(laravel::now().timestamp())
            })
            .await?;
        }
        let message = match brief.message_id {
            Some(id) => AssistantMessage::find(id as u64).await?,
            None => None,
        };
        if let Some(message) = message
            && let Some(session) = AssistantSession::find(message.session_id).await?
            && session.hidden_at.is_none()
        {
            return Ok((Some(session), Some(message.id)));
        }
    }
    Ok((assistant::open(user.id).await?, None))
}

/// `GET /assistant`.
pub async fn index(Authenticated(user): Authenticated<User>, Query(query): Query<IndexQuery>) -> laravel::Result<Page> {
    let sessions = AssistantSession::query()
        .filter(AssistantSession::user_id.eq(user.id))
        .filter(AssistantSession::hidden_at.is_null())
        .filter(AssistantSession::message_count.gt(0))
        .order_by(AssistantSession::last_message_at.desc())
        .order_by(AssistantSession::id.desc())
        .limit(assistant::RAIL)
        .get()
        .await?;
    let (current, highlight) = shown(&user, &query).await?;
    let messages = match &current {
        Some(session) => {
            let mut rows = AssistantMessage::query()
                .filter(AssistantMessage::session_id.eq(session.id))
                .order_by(AssistantMessage::id.desc())
                .limit(assistant::HISTORY)
                .get()
                .await?;
            rows.reverse();
            rows
        }
        None => Vec::new(),
    };
    let q = query.q.as_deref().map(str::trim).filter(|q| !q.is_empty());
    let hits = match q {
        Some(q) => assistant::search(user.id, q)
            .await?
            .iter()
            .map(|(message, session)| {
                json!({
                    "messageId": message.id,
                    "sessionId": session.id,
                    "sessionTitle": session.title,
                    "role": message.role,
                    "body": assistant::context::cut(&message.body, 160),
                    "createdAt": message.created_at,
                })
            })
            .collect::<Vec<_>>(),
        None => Vec::new(),
    };
    let ask = query
        .ask
        .as_deref()
        .map(|text| text.chars().take(assistant::MAX_CHARS).collect::<String>());
    Ok(inertia::render(
        "Assistant/Index",
        props! {
            configured => laravel::config().section::<crate::config::llm::Llm>().configured(),
            sessions => sessions.iter().map(session_json).collect::<Vec<_>>(),
            current => current.as_ref().map(session_json),
            messages => messages.iter().map(message_json).collect::<Vec<_>>(),
            highlight => highlight,
            prompts => intent::PROMPTS.iter().map(|(label, _)| *label).collect::<Vec<_>>(),
            notesPrefix => intent::NOTES_PREFIX,
            maxChars => assistant::MAX_CHARS,
            ask => ask,
            search => json!({ "q": q, "hits": hits }),
        },
    ))
}

/// `POST /assistant/messages`: a turn from the page. Writing into an archived session opens it
/// again first.
pub async fn store(Authenticated(user): Authenticated<User>, form: ValidRequest<AskForm>) -> laravel::Result<Redirect> {
    if let Some(id) = form.session_id {
        let mut session = owned_session(&user, id).await?;
        let open = assistant::open(user.id).await?;
        if open.is_none_or(|open| open.id != session.id) {
            assistant::restore(&mut session).await?;
        }
    }
    match assistant::intake(user.id, Channel::Web, &form.text, None).await? {
        Ok(turn) => Ok(Redirect::to(format!("/assistant?session={}", turn.session.id))),
        Err(refused) => Ok(Redirect::back().with("error", refused.0)),
    }
}

/// `POST /assistant/sessions`: starts a new conversation.
pub async fn create(Authenticated(user): Authenticated<User>) -> laravel::Result<Redirect> {
    let session = assistant::fresh(user.id).await?;
    Ok(Redirect::to(format!("/assistant?session={}", session.id)))
}

/// `PUT /assistant/sessions/{id}`: renames a conversation.
pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<u64>,
    form: ValidRequest<TitleForm>,
) -> laravel::Result<Redirect> {
    let mut session = owned_session(&user, id).await?;
    assistant::retitle(&mut session, form.title.as_deref().unwrap_or_default()).await?;
    Ok(Redirect::back().with("status", "Renamed."))
}

/// `POST /assistant/sessions/{id}/{action}`: archive, restore or hide a conversation.
pub async fn session_act(
    Authenticated(user): Authenticated<User>,
    Params((id, action)): Params<(u64, String)>,
) -> laravel::Result<Redirect> {
    let mut session = owned_session(&user, id).await?;
    match action.as_str() {
        "archive" => {
            assistant::archive(&mut session).await?;
            Ok(Redirect::to("/assistant").with("status", "Moved to the archive."))
        }
        "restore" => {
            assistant::restore(&mut session).await?;
            Ok(Redirect::to(format!("/assistant?session={}", session.id)).with("status", "Opened again."))
        }
        "hide" => {
            assistant::hide(&mut session).await?;
            Ok(Redirect::to("/assistant").with("status", "Removed from the list."))
        }
        _ => laravel::abort!(404),
    }
}

/// `POST /assistant/messages/{id}/{action}`: a card's button, or Save to Notes.
pub async fn message_act(
    Authenticated(user): Authenticated<User>,
    Params((id, action)): Params<(u64, String)>,
) -> laravel::Result<Redirect> {
    let mut message = owned_message(&user, id).await?;
    if action == "save" {
        return Ok(match assistant::save_reply(&mut message).await? {
            Some(_) => Redirect::back().with("status", "Saved to Notes."),
            None => Redirect::back().with("error", "Only a finished reply can be saved."),
        });
    }
    if !matches!(action.as_str(), "confirm" | "switch" | "cancel" | "apply" | "undo") {
        laravel::abort!(404)
    }
    let said = assistant::act(&mut message, &action).await?;
    Ok(Redirect::back().with("status", said))
}

/// `GET /settings/assistant`.
pub async fn settings() -> laravel::Result<Page> {
    Ok(inertia::render(
        "Settings/Assistant",
        props! {
            configured => laravel::config().section::<crate::config::llm::Llm>().configured(),
            settings => Value::Object(crate::settings::section("assistant").await?),
        },
    ))
}
