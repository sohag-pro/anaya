//! `GET /search?q=`: the command palette's lookup across tasks, notes, people and expenses.

use laravel::auth::Authenticated;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::{Expense, Note, Task, TaskStatus, User};
use crate::money::amount::format_minor;

/// Hits per kind, so one busy kind can't crowd out the rest.
const PER_KIND: u64 = 5;
/// Shorter text matches too much to be useful.
const MIN_CHARS: usize = 2;

#[laravel::query]
pub struct SearchQuery {
    q: Option<String>,
}

fn hit(kind: &str, title: &str, detail: Option<String>, href: String) -> Value {
    json!({ "kind": kind, "title": title, "detail": detail, "href": href })
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<SearchQuery>,
) -> laravel::Result<Json<Value>> {
    let q = query.q.unwrap_or_default().trim().to_owned();
    if q.chars().count() < MIN_CHARS {
        return Ok(Json(json!({ "hits": [] })));
    }
    let mut hits = Vec::new();
    let tasks = Task::query()
        .filter(Task::user_id.eq(user.id))
        .filter(Task::status.is_not_in(TaskStatus::CLOSED))
        .filter(Task::title.contains(&q))
        .order_by(Task::id.desc())
        .limit(PER_KIND)
        .get()
        .await?;
    for task in &tasks {
        hits.push(hit("task", &task.title, None, format!("/tasks?task={}", task.id)));
    }
    let notes = Note::query()
        .filter(Note::deleted_at.is_null())
        .filter(Note::title.contains(&q))
        .order_by(Note::id.desc())
        .limit(PER_KIND)
        .get()
        .await?;
    for note in &notes {
        hits.push(hit(
            "note",
            note.title.as_deref().unwrap_or("Untitled note"),
            None,
            format!("/notes/{}", note.id),
        ));
    }
    for person in crate::people::search(&q, PER_KIND as usize).await? {
        hits.push(hit(
            "person",
            &person.display_name,
            None,
            format!("/people/{}", person.id),
        ));
    }
    let expenses = Expense::query()
        .filter(Expense::merchant.contains(&q))
        .order_by(Expense::spent_on.desc())
        .limit(PER_KIND)
        .get()
        .await?;
    for expense in &expenses {
        let amount = format_minor(expense.amount_minor, &expense.currency);
        let amount = if expense.currency == "BDT" {
            format!("৳{amount}")
        } else {
            format!("{} {amount}", expense.currency)
        };
        let detail = format!("{amount} · {}", expense.spent_on.strftime("%-d %b %Y"));
        hits.push(hit(
            "expense",
            expense.merchant.as_deref().unwrap_or("Expense"),
            Some(detail),
            format!("/money?focus={}", expense.id),
        ));
    }
    Ok(Json(json!({ "hits": hits })))
}
