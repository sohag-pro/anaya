//! What the owner can do with a mail from the Mail page: propose a task, mark it read, archive
//! it, or mute its sender. Each action is logged on the mail.

use laravel::db::Json;
use laravel::model::update;
use laravel::time::Timestamp;

use super::gate;
use super::imap::{Imap, Login};
use super::process::sender;
use crate::models::{MailAccount, MailAction, MailMessage, Priority, RuleKind, Task, TaskSource, TaskStatus};
use crate::tasks;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Task,
    Read,
    Archive,
    Mute,
}

impl Action {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "task" => Self::Task,
            "read" => Self::Read,
            "archive" => Self::Archive,
            "mute" => Self::Mute,
            _ => return None,
        })
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::Read => "read",
            Self::Archive => "archive",
            Self::Mute => "mute",
        }
    }
}

/// How an action went, as the message the page shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Done(String),
    Refused(String),
}

async fn log(mail: &mut MailMessage, action: Action) -> laravel::Result<()> {
    let mut list = mail.action_list();
    list.push(MailAction {
        action: action.key().to_owned(),
        at: Timestamp::now(),
    });
    update!(mail {
        actions: Some(Json(list))
    })
    .await
}

fn title(mail: &MailMessage) -> String {
    mail.subject
        .clone()
        .filter(|subject| !subject.trim().is_empty())
        .unwrap_or_else(|| format!("Mail from {}", sender(mail)))
}

/// The notes of a task proposed from a mail: who sent it, the summary and a link back.
pub fn task_notes(mail: &MailMessage, base_url: &str) -> String {
    let from = match (&mail.from_name, &mail.from_email) {
        (Some(name), Some(email)) => format!("From: {name} <{email}>"),
        _ => format!("From: {}", sender(mail)),
    };
    let mut parts = vec![from];
    if let Some(summary) = mail.summary.as_deref().filter(|summary| !summary.is_empty()) {
        parts.push(summary.to_owned());
    }
    parts.push(format!("{}/mail?open={}", base_url.trim_end_matches('/'), mail.id));
    parts.join("\n\n")
}

async fn propose(mail: &mut MailMessage) -> laravel::Result<Outcome> {
    if let Some(task_id) = mail.task_id
        && Task::find(task_id).await?.is_some()
    {
        return Ok(Outcome::Refused(format!("Already in Tasks: {}", title(mail))));
    }
    let Some(owner) = crate::internet::alerts::owner().await? else {
        return Ok(Outcome::Refused("There's no one to give the task to yet.".to_owned()));
    };
    let base = laravel::config().app.url.clone();
    let mut task = tasks::create(
        owner.id,
        tasks::Draft {
            title: title(mail).chars().take(tasks::TITLE_MAX).collect(),
            notes: Some(task_notes(mail, &base)),
            due_at: None,
            priority: Priority::P2,
        },
    )
    .await?;
    update!(task {
        status: TaskStatus::Proposed,
        source_type: TaskSource::Email,
        source_id: Some(mail.id as i64),
    })
    .await?;
    update!(mail { task_id: Some(task.id) }).await?;
    Ok(Outcome::Done(format!(
        "Proposed in Tasks: {}. Approve it there.",
        title(mail)
    )))
}

async fn account(mail: &MailMessage) -> laravel::Result<Option<MailAccount>> {
    MailAccount::find(mail.mail_account_id).await
}

/// Runs an action on a mail.
pub async fn run(imap: &dyn Imap, mail: &mut MailMessage, action: Action) -> laravel::Result<Outcome> {
    let outcome = match action {
        Action::Task => propose(mail).await?,
        Action::Mute => match mail.from_email.as_deref().and_then(gate::normalize_pattern) {
            Some(address) => {
                super::add_rule(RuleKind::Mute, &address).await?;
                Outcome::Done(format!("Muted {address}. Undo it under Rules."))
            }
            None => Outcome::Refused("This mail has no sender address to mute.".to_owned()),
        },
        Action::Read | Action::Archive => {
            let Some(account) = account(mail).await? else {
                return Ok(Outcome::Refused("Its inbox was removed.".to_owned()));
            };
            let uid = u32::try_from(mail.uid).unwrap_or_default();
            let login = Login::of(&account);
            let result = if action == Action::Read {
                imap.mark_read(&login, uid).await
            } else {
                imap.archive(&login, uid).await
            };
            match result {
                Ok(()) if action == Action::Read => Outcome::Done(format!("Marked read: {}", title(mail))),
                Ok(()) => Outcome::Done(format!("Archived: {}", title(mail))),
                Err(error) => Outcome::Refused(format!("The mail server refused: {error}")),
            }
        }
    };
    if matches!(outcome, Outcome::Done(_)) {
        log(mail, action).await?;
    }
    Ok(outcome)
}
