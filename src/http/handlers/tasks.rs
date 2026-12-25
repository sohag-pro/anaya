//! The Tasks screen: the inbox of proposed tasks, the active list and what is done.

use laravel::auth::Authenticated;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};

use crate::models::TaskSource;
use crate::models::{Priority, Task, TaskStatus, User};
use crate::tasks::extract::{ClarifyTask, ExtractTasks};
use crate::tasks::{self, Action, Draft, Snooze};

const DONE_LIMIT: u64 = 100;

#[laravel::input]
#[validate(authenticated)]
pub struct TaskForm {
    #[validate(required.message("Give the task a title."), max_length(500))]
    title: String,
    #[validate(max_length(10_000))]
    notes: Option<String>,
    due_at: Option<Timestamp>,
    #[validate(required)]
    priority: Priority,
}

impl TaskForm {
    fn draft(&self) -> Draft {
        Draft {
            title: self.title.trim().to_owned(),
            notes: self
                .notes
                .as_deref()
                .map(str::trim)
                .filter(|notes| !notes.is_empty())
                .map(str::to_owned),
            due_at: self.due_at,
            priority: self.priority,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Inbox,
    Active,
    Deadlines,
    Done,
}

impl View {
    fn parse(name: Option<&str>) -> Self {
        match name {
            Some("inbox") => View::Inbox,
            Some("done") => View::Done,
            Some("deadlines") => View::Deadlines,
            _ => View::Active,
        }
    }

    fn name(self) -> &'static str {
        match self {
            View::Inbox => "inbox",
            View::Active => "active",
            View::Deadlines => "deadlines",
            View::Done => "done",
        }
    }
}

fn present(task: &Task) -> Value {
    json!({
        "id": task.id,
        "title": task.title,
        "notes": task.notes,
        "dueAt": task.due_at,
        "priority": task.priority,
        "status": task.status,
        "source": task.source_type,
        "completedAt": task.completed_at,
        "createdAt": task.created_at,
        "question": task.question,
        "confidence": task.confidence,
        "sourceId": task.source_id,
    })
}

async fn count(user: &User, statuses: &[TaskStatus]) -> laravel::Result<u64> {
    Task::query()
        .filter(Task::user_id.eq(user.id))
        .filter(Task::status.is_in(statuses.iter().copied()))
        .count()
        .await
}

#[laravel::query]
pub struct TaskFilters {
    view: Option<String>,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(filters): Query<TaskFilters>,
) -> laravel::Result<Page> {
    let view = View::parse(filters.view.as_deref());
    let base = Task::query().filter(Task::user_id.eq(user.id));
    let list = match view {
        View::Inbox => {
            base.filter(Task::status.is_in(TaskStatus::INBOX))
                .order_by(Task::created_at.desc())
                .get()
                .await?
        }
        // Dated tasks first, soonest first. Postgres sorts nulls last when ascending.
        View::Active => {
            base.filter(Task::status.is_in(TaskStatus::ACTIVE))
                .order_by(Task::due_at)
                .order_by(Task::priority)
                .order_by(Task::created_at)
                .get()
                .await?
        }
        View::Done => {
            base.filter(Task::status.is_in(TaskStatus::CLOSED))
                .order_by(Task::updated_at.desc())
                .limit(DONE_LIMIT)
                .get()
                .await?
        }
        View::Deadlines => Vec::new(),
    };
    let deadlines = match view {
        View::Deadlines => Some(crate::http::handlers::deadlines::list(&user).await?),
        _ => None,
    };
    let now = laravel::now().timestamp();
    let overdue = Task::query()
        .filter(Task::user_id.eq(user.id))
        .filter(Task::status.is_in(TaskStatus::ACTIVE))
        .filter(Task::due_at.lt(now))
        .count()
        .await?;

    Ok(inertia::render(
        "Tasks/Index",
        props! {
            view => view.name(),
            tasks => list.iter().map(present).collect::<Vec<_>>(),
            counts => json!({
                "inbox": count(&user, &TaskStatus::INBOX).await?,
                "active": count(&user, &TaskStatus::ACTIVE).await?,
                "overdue": overdue,
            }),
            timezone => crate::settings::get_str("general.timezone").await?,
            deadlines => deadlines,
        },
    ))
}

async fn owned(user: &User, id: u64) -> laravel::Result<Task> {
    match Task::find(id).await? {
        Some(task) if task.user_id == user.id => Ok(task),
        _ => laravel::abort!(404),
    }
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    form: ValidRequest<TaskForm>,
) -> laravel::Result<Redirect> {
    tasks::create(user.id, form.draft()).await?;
    Ok(Redirect::back().with("status", "Task added."))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<u64>,
    form: ValidRequest<TaskForm>,
) -> laravel::Result<Redirect> {
    let mut task = owned(&user, id).await?;
    tasks::edit(&mut task, form.draft()).await?;
    Ok(Redirect::back().with("status", "Task saved."))
}

pub async fn act(
    Authenticated(user): Authenticated<User>,
    Params((id, action)): Params<(u64, String)>,
) -> laravel::Result<Redirect> {
    let Some(action) = Action::parse(&action) else {
        laravel::abort!(404)
    };
    let mut task = owned(&user, id).await?;
    let status = if tasks::apply(&mut task, action).await? {
        match action {
            Action::Approve => "Added to your tasks.",
            Action::Start => "Started.",
            Action::Done => "Done.",
            Action::Discard => "Discarded.",
            Action::Reopen => "Reopened.",
        }
    } else {
        "That task already moved on."
    };
    Ok(Redirect::back().with("status", status))
}

pub async fn snooze(
    Authenticated(user): Authenticated<User>,
    Params((id, preset)): Params<(u64, String)>,
) -> laravel::Result<Redirect> {
    let Some(preset) = Snooze::parse(&preset) else {
        laravel::abort!(404)
    };
    let mut task = owned(&user, id).await?;
    let status = if tasks::snooze(&mut task, preset).await? {
        "Snoozed."
    } else {
        "Only open tasks can be snoozed."
    };
    Ok(Redirect::back().with("status", status))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let task = owned(&user, id).await?;
    Task::query().filter(Task::id.eq(task.id)).delete().await?;
    Ok(Redirect::back().with("status", "Task deleted."))
}

#[laravel::input]
#[validate(authenticated)]
pub struct ExtractForm {
    #[validate(required.message("Paste the text to read."), max_length(80_000))]
    text: String,
}

/// `POST /tasks/extract`: reads pasted text in the background and proposes tasks.
pub async fn extract(
    Authenticated(user): Authenticated<User>,
    form: ValidRequest<ExtractForm>,
) -> laravel::Result<Redirect> {
    let text = form.text.trim().to_owned();
    if text.is_empty() {
        return Ok(Redirect::back().with("error", "Paste the text to read."));
    }
    ExtractTasks {
        user_id: user.id,
        text,
        source: TaskSource::Chat,
        source_id: None,
    }
    .dispatch()
    .await?;
    Ok(Redirect::back().with("status", "Reading it now. Tasks it finds appear here to approve."))
}

#[laravel::input]
#[validate(authenticated)]
pub struct ClarifyForm {
    #[validate(required.message("Answer the question."), max_length(2000))]
    answer: String,
}

/// `POST /tasks/{id}/clarify`: answers the model's question and reads the text again.
pub async fn clarify(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<u64>,
    form: ValidRequest<ClarifyForm>,
) -> laravel::Result<Redirect> {
    let task = owned(&user, id).await?;
    if task.status != TaskStatus::NeedsClarification {
        return Ok(Redirect::back().with("error", "That question was already answered."));
    }
    ClarifyTask {
        task_id: task.id,
        answer: form.answer.trim().to_owned(),
    }
    .dispatch()
    .await?;
    Ok(Redirect::back().with("status", "Thanks. Reading it again."))
}
