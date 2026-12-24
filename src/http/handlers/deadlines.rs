//! Deadlines: the list inside Tasks, the track and ignore switch, and the feeds in Settings.

use laravel::auth::Authenticated;
use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;
use laravel::time::ToSpan;
use laravel::validation::{InvalidInput, ValidRequest};
use serde_json::{Value, json};

use crate::deadlines::{self, guard, reminders};
use crate::models::{DeadlineEvent, DeadlineFeed, Override, User};
use crate::settings;

const UPCOMING_LIMIT: u64 = 200;
const PAST_LIMIT: u64 = 20;
/// How far back the list keeps deadlines that have passed.
const PAST_HOURS: i64 = 14 * 24;

fn present(event: &DeadlineEvent) -> Value {
    json!({
        "id": event.id,
        "summary": event.summary,
        "location": event.location,
        "course": reminders::course_code(event.location.as_deref()),
        "dueAt": event.due_at,
        "allDay": event.all_day,
        "tracked": event.armed(),
        "matched": event.is_deadline,
        "override": event.user_override,
    })
}

async fn feed_ids(user: &User) -> laravel::Result<Vec<u64>> {
    Ok(DeadlineFeed::query()
        .filter(DeadlineFeed::user_id.eq(user.id))
        .get()
        .await?
        .into_iter()
        .map(|feed| feed.id)
        .collect())
}

/// The `deadlines` prop of the Tasks screen.
pub async fn list(user: &User) -> laravel::Result<Value> {
    let feeds = feed_ids(user).await?;
    if feeds.is_empty() {
        return Ok(json!({ "feeds": 0, "upcoming": [], "past": [] }));
    }
    let now = laravel::now().timestamp();
    let live = || {
        DeadlineEvent::query()
            .filter(DeadlineEvent::deadline_feed_id.is_in(feeds.clone()))
            .filter(DeadlineEvent::canceled_at.is_null())
    };
    let upcoming = live()
        .filter(DeadlineEvent::due_at.gt(now))
        .order_by(DeadlineEvent::due_at)
        .limit(UPCOMING_LIMIT)
        .get()
        .await?;
    let past: Vec<DeadlineEvent> = live()
        .filter(DeadlineEvent::due_at.le(now))
        .filter(DeadlineEvent::due_at.gt(now - PAST_HOURS.hours()))
        .order_by(DeadlineEvent::due_at.desc())
        .limit(PAST_LIMIT * 3)
        .get()
        .await?
        .into_iter()
        .filter(DeadlineEvent::armed)
        .take(PAST_LIMIT as usize)
        .collect();
    Ok(json!({
        "feeds": feeds.len(),
        "upcoming": upcoming.iter().map(present).collect::<Vec<_>>(),
        "past": past.iter().map(present).collect::<Vec<_>>(),
    }))
}

async fn owned_event(user: &User, id: u64) -> laravel::Result<DeadlineEvent> {
    if let Some(event) = DeadlineEvent::find(id).await?
        && let Some(feed) = DeadlineFeed::find(event.deadline_feed_id).await?
        && feed.user_id == user.id
    {
        return Ok(event);
    }
    laravel::abort!(404)
}

async fn owned_feed(user: &User, id: u64) -> laravel::Result<DeadlineFeed> {
    match DeadlineFeed::find(id).await? {
        Some(feed) if feed.user_id == user.id => Ok(feed),
        _ => laravel::abort!(404),
    }
}

/// `POST /deadlines/{id}/{choice}`: track or ignore one event, whatever the phrases say.
pub async fn choose(
    Authenticated(user): Authenticated<User>,
    Params((id, choice)): Params<(u64, String)>,
) -> laravel::Result<Redirect> {
    let choice = match choice.as_str() {
        "track" => Override::Armed,
        "ignore" => Override::Muted,
        _ => laravel::abort!(404),
    };
    let mut event = owned_event(&user, id).await?;
    reminders::set_override(&mut event, choice).await?;
    let message = match choice {
        Override::Armed => "Tracking it. Reminders are on.",
        Override::Muted => "Ignored. No reminders for this one.",
    };
    Ok(Redirect::back().with("status", message))
}

fn feed_json(feed: &DeadlineFeed) -> Value {
    json!({
        "id": feed.id,
        "name": feed.name,
        "timezone": feed.source_timezone,
        "status": feed.last_sync_status,
        "error": feed.last_sync_error,
        "eventCount": feed.event_count,
        "lastSyncedAt": feed.last_synced_at,
    })
}

/// Settings → Deadlines.
pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let feeds = DeadlineFeed::query()
        .filter(DeadlineFeed::user_id.eq(user.id))
        .order_by(DeadlineFeed::created_at)
        .get()
        .await?;
    Ok(inertia::render(
        "Settings/Deadlines",
        props! {
            feeds => feeds.iter().map(feed_json).collect::<Vec<_>>(),
            values => settings::section("deadlines").await?,
            timezone => settings::get_str("general.timezone").await?,
        },
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct FeedForm {
    #[validate(required.message("Give the feed a name."), max_length(120))]
    name: String,
    #[validate(required.message("Paste the calendar address."), max_length(2000))]
    url: String,
    timezone: Option<String>,
}

fn synced(total: i32) -> String {
    match total {
        0 => "Synced. The feed has no events yet.".to_owned(),
        1 => "Synced. 1 event in the feed.".to_owned(),
        n => format!("Synced. {n} events in the feed."),
    }
}

fn invalid(field: &str, message: &str) -> InvalidInput {
    let mut errors = InvalidInput::new();
    errors.add(field, message);
    errors
}

/// `POST /settings/deadlines/feeds`: subscribes to a feed and syncs it straight away.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    form: ValidRequest<FeedForm>,
) -> laravel::Result<Redirect> {
    let url = guard::normalize(&form.url).map_err(|message| invalid("url", message))?;
    guard::check(&url).await.map_err(|message| invalid("url", message))?;
    let timezone = match form.timezone.as_deref().map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) if laravel::time::tz::TimeZone::get(name).is_ok() => name.to_owned(),
        Some(_) => return Err(invalid("timezone", "Choose a timezone from the list.").into()),
        None => settings::get_str("general.timezone").await?,
    };
    let mut feed = create!(DeadlineFeed {
        user_id: user.id,
        name: form.name.trim().to_owned(),
        url: url.as_str(),
        source_timezone: timezone,
        active: true,
        event_count: 0,
    })
    .await?;
    let status = match deadlines::sync(&mut feed).await? {
        Ok(_) => format!("Feed added. {}", synced(feed.event_count)),
        Err(error) => format!("Feed added, but the first sync failed. {error}"),
    };
    Ok(Redirect::back().with("status", status))
}

/// `POST /settings/deadlines/feeds/{id}/sync`.
pub async fn sync(Authenticated(user): Authenticated<User>, Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let mut feed = owned_feed(&user, id).await?;
    let status = match deadlines::sync(&mut feed).await? {
        Ok(_) => synced(feed.event_count),
        Err(error) => format!("Sync failed. {error}"),
    };
    Ok(Redirect::back().with("status", status))
}

/// `DELETE /settings/deadlines/feeds/{id}`: the feed, its events and their reminders.
pub async fn destroy(Authenticated(user): Authenticated<User>, Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let feed = owned_feed(&user, id).await?;
    deadlines::remove(feed).await?;
    Ok(Redirect::back().with("status", "Feed removed."))
}
