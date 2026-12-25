//! The Calendar screen: calendar feed events, tracked deadlines and dated tasks on one month.

use laravel::auth::Authenticated;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

use crate::models::{DeadlineEvent, DeadlineFeed, Task, TaskStatus, User};

/// The most items a month may hold, so a runaway feed can't flood the page.
const MONTH_LIMIT: u64 = 1000;
const UPCOMING: usize = 8;

#[laravel::query]
pub struct CalendarQuery {
    /// `YYYY-MM`.
    month: Option<String>,
    /// `YYYY-MM-DD`.
    day: Option<Date>,
}

pub(crate) fn start_of(day: Date, zone: &TimeZone) -> Timestamp {
    day.at(0, 0, 0, 0)
        .to_zoned_datetime(zone.clone())
        .map(|zoned| zoned.timestamp())
        .unwrap_or_else(|_| Timestamp::now())
}

pub(crate) fn local_day(at: Timestamp, zone: &TimeZone) -> Date {
    at.to_zoned_datetime(zone.clone()).date()
}

fn parse_month(text: Option<&str>) -> Option<Date> {
    let text = text?.trim();
    let (year, month) = text.split_once('-')?;
    Date::new(year.parse().ok()?, month.parse().ok()?, 1).ok()
}

fn event_json(event: &DeadlineEvent, feed: Option<&DeadlineFeed>, zone: &TimeZone) -> Value {
    let deadline = event.armed();
    // A deadline sits on its due moment; any other event on its start.
    let at = if deadline { event.due_at } else { event.starts_at };
    json!({
        "key": format!("event-{}", event.id),
        "kind": if deadline { "deadline" } else { "event" },
        "id": event.id,
        "title": event.summary,
        "at": at,
        "day": local_day(at, zone).to_string(),
        "endsAt": event.ends_at,
        "allDay": event.all_day,
        "location": event.location,
        "source": feed.map(|feed| feed.name.clone()),
        "done": false,
    })
}

fn task_json(task: &Task, at: Timestamp, zone: &TimeZone) -> Value {
    json!({
        "key": format!("task-{}", task.id),
        "kind": "task",
        "id": task.id,
        "title": task.title,
        "at": at,
        "day": local_day(at, zone).to_string(),
        "endsAt": null,
        "allDay": false,
        "location": null,
        "source": null,
        "done": task.status == TaskStatus::Done,
    })
}

pub(crate) async fn items(user: &User, from: Timestamp, to: Timestamp, zone: &TimeZone) -> laravel::Result<Vec<Value>> {
    let feeds = DeadlineFeed::query()
        .filter(DeadlineFeed::user_id.eq(user.id))
        .filter(DeadlineFeed::active.eq(true))
        .get()
        .await?;
    let ids: Vec<u64> = feeds.iter().map(|feed| feed.id).collect();
    let mut out: Vec<(Timestamp, Value)> = Vec::new();
    if !ids.is_empty() {
        let events = DeadlineEvent::query()
            .filter(DeadlineEvent::deadline_feed_id.is_in(ids))
            .filter(DeadlineEvent::canceled_at.is_null())
            .filter(
                (DeadlineEvent::starts_at.ge(from) & DeadlineEvent::starts_at.lt(to))
                    | (DeadlineEvent::due_at.ge(from) & DeadlineEvent::due_at.lt(to)),
            )
            .order_by(DeadlineEvent::starts_at)
            .limit(MONTH_LIMIT)
            .get()
            .await?;
        for event in &events {
            let feed = feeds.iter().find(|feed| feed.id == event.deadline_feed_id);
            let at = if event.armed() { event.due_at } else { event.starts_at };
            if at >= from && at < to {
                out.push((at, event_json(event, feed, zone)));
            }
        }
    }
    let tasks = Task::query()
        .filter(Task::user_id.eq(user.id))
        .filter(Task::status.is_not_in([TaskStatus::Proposed, TaskStatus::NeedsClarification]))
        .filter(Task::due_at.ge(from))
        .filter(Task::due_at.lt(to))
        .order_by(Task::due_at)
        .limit(MONTH_LIMIT)
        .get()
        .await?;
    for task in &tasks {
        if let Some(at) = task.due_at {
            out.push((at, task_json(task, at, zone)));
        }
    }
    out.sort_by_key(|(at, _)| *at);
    Ok(out.into_iter().map(|(_, item)| item).collect())
}

/// `GET /calendar`.
pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<CalendarQuery>,
) -> laravel::Result<Page> {
    let zone = crate::settings::timezone().await?;
    let now = Timestamp::now();
    let today = local_day(now, &zone);
    let month = parse_month(query.month.as_deref())
        .or_else(|| query.day.map(|day| day.first_of_month()))
        .unwrap_or_else(|| today.first_of_month());
    let selected = query
        .day
        .filter(|day| day.first_of_month() == month)
        .unwrap_or(if today.first_of_month() == month { today } else { month });
    // The grid shows the edges of the months on either side.
    let from = start_of(month.saturating_sub(7.days()), &zone);
    let to = start_of(month.last_of_month().saturating_add(8.days()), &zone);
    let month_items = items(&user, from, to, &zone).await?;
    let upcoming: Vec<Value> = items(&user, now, now + (30 * 24).hours(), &zone)
        .await?
        .into_iter()
        .filter(|item| !item["done"].as_bool().unwrap_or(false))
        .take(UPCOMING)
        .collect();
    let feeds = DeadlineFeed::query()
        .filter(DeadlineFeed::user_id.eq(user.id))
        .count()
        .await?;
    Ok(inertia::render(
        "Calendar/Index",
        props! {
            today => today.to_string(),
            month => month.strftime("%Y-%m").to_string(),
            selected => selected.to_string(),
            timezone => zone.iana_name().unwrap_or("UTC").to_owned(),
            items => month_items,
            upcoming => upcoming,
            feeds => feeds,
        },
    ))
}
