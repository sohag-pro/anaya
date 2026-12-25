//! Button cards. A card's buttons carry ids shaped `kind:reference:action`. When the owner taps
//! one, the reply is matched to the card Anaya recorded and handed to the handler registered for
//! its kind. Each module adds its handler to [`HANDLERS`] when it moves onto WhatsApp.

use async_trait::async_trait;

use crate::models::{Task, WaButton, WaDirection, WhatsAppMessage};
use crate::tasks::{self, Action, Snooze};

use super::Outgoing;

/// A tapped button's id, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyId {
    pub kind: String,
    pub reference: String,
    pub action: String,
}

fn part_ok(part: &str) -> bool {
    !part.is_empty()
        && part.len() <= 64
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

impl ReplyId {
    /// Reads `kind:reference:action`. Anything else, or a kind with no handler, is refused.
    pub fn parse(id: &str) -> Option<ReplyId> {
        let mut parts = id.splitn(3, ':');
        let (kind, reference, action) = (parts.next()?, parts.next()?, parts.next()?);
        if ![kind, reference, action].into_iter().all(part_ok) || handler(kind).is_none() {
            return None;
        }
        Some(ReplyId {
            kind: kind.to_owned(),
            reference: reference.to_owned(),
            action: action.to_owned(),
        })
    }

    pub fn format(kind: &str, reference: impl std::fmt::Display, action: &str) -> String {
        format!("{kind}:{reference}:{action}")
    }
}

/// What a module does when the owner taps one of its card's buttons.
#[async_trait]
pub trait CardHandler: Sync {
    /// The first part of every button id on this module's cards.
    fn kind(&self) -> &'static str;
    /// Acts on the tap and returns the short confirmation sent back.
    async fn handle(&self, reference: &str, action: &str) -> laravel::Result<String>;
}

/// Every card kind Anaya sends.
pub static HANDLERS: &[&dyn CardHandler] = &[
    &TaskCard,
    &crate::assistant::AssistantCard,
    &crate::campaigns::cards::CampaignCardHandler,
];

pub fn handler(kind: &str) -> Option<&'static dyn CardHandler> {
    HANDLERS.iter().copied().find(|handler| handler.kind() == kind)
}

/// Routes a tapped button. The card must be one Anaya sent with that kind and reference, so an
/// id typed by hand or copied from an old chat does nothing. Returns the answer to send.
pub async fn route(reply_id: &str, context: Option<&str>) -> laravel::Result<String> {
    let Some(reply) = ReplyId::parse(reply_id) else {
        return Ok("That button no longer does anything.".into());
    };
    let mut cards = WhatsAppMessage::query()
        .filter(WhatsAppMessage::direction.eq(WaDirection::Out))
        .filter(WhatsAppMessage::card_kind.eq(reply.kind.as_str()))
        .filter(WhatsAppMessage::card_ref.eq(reply.reference.as_str()));
    if let Some(context) = context {
        cards = cards.filter(WhatsAppMessage::wamid.eq(context));
    }
    if cards.count().await? == 0 {
        return Ok("That card has expired. Open Anaya to act on it.".into());
    }
    let handler = handler(&reply.kind).expect("parse checked the kind");
    handler.handle(&reply.reference, &reply.action).await
}

/// Task cards: mark a task done or snooze it for an hour.
pub struct TaskCard;

pub const TASK: &str = "task";

#[async_trait]
impl CardHandler for TaskCard {
    fn kind(&self) -> &'static str {
        TASK
    }

    async fn handle(&self, reference: &str, action: &str) -> laravel::Result<String> {
        let Ok(id) = reference.parse::<u64>() else {
            return Ok("That task is gone.".into());
        };
        let Some(mut task) = Task::find(id).await? else {
            return Ok("That task is gone.".into());
        };
        let title: String = task.title.chars().take(80).collect();
        Ok(match action {
            "done" => {
                if tasks::apply(&mut task, Action::Done).await? {
                    format!("Done: {title}")
                } else {
                    format!("Already closed: {title}")
                }
            }
            "snooze" => {
                if tasks::snooze(&mut task, Snooze::OneHour).await? {
                    format!("Snoozed for an hour: {title}")
                } else {
                    format!("Already closed: {title}")
                }
            }
            _ => "That button no longer does anything.".into(),
        })
    }
}

/// A reminder card for a task, with Done and Snooze buttons. Ready for the task reminders to use.
pub fn task_reminder(task: &Task) -> Outgoing {
    let mut text = format!("Reminder: {}", task.title);
    if let Some(notes) = task.notes.as_deref().map(str::trim).filter(|notes| !notes.is_empty()) {
        text.push_str("\n\n");
        text.push_str(&notes.chars().take(400).collect::<String>());
    }
    Outgoing::new(text).card(
        TASK,
        task.id,
        vec![
            WaButton {
                id: ReplyId::format(TASK, task.id, "done"),
                title: "Done".into(),
            },
            WaButton {
                id: ReplyId::format(TASK, task.id, "snooze"),
                title: "Snooze 1 hour".into(),
            },
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reply_ids_have_three_safe_parts_and_a_known_kind() {
        assert_eq!(
            ReplyId::parse("task:42:done"),
            Some(ReplyId {
                kind: "task".into(),
                reference: "42".into(),
                action: "done".into(),
            })
        );
        assert_eq!(ReplyId::format("task", 42, "done"), "task:42:done");
        assert!(ReplyId::parse("gate:1:merge").is_none(), "no handler for gate yet");
        assert!(ReplyId::parse("task:42").is_none());
        assert!(ReplyId::parse("task::done").is_none());
        assert!(ReplyId::parse("task:4 2:done").is_none());
        assert!(ReplyId::parse("task:42:done:extra").is_none());
    }

    #[test]
    fn every_handler_kind_is_unique() {
        for (index, handler) in HANDLERS.iter().enumerate() {
            assert!(HANDLERS[index + 1..].iter().all(|other| other.kind() != handler.kind()));
            assert!(part_ok(handler.kind()));
        }
    }
}
