//! Deadlines: calendar feeds the owner subscribes to, the events in them that count as
//! deadlines, and the reminders before each one. Shown inside Tasks.

use std::collections::HashMap;

use laravel::http::client::{self, reqwest};
use laravel::model::{create, update};
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;
use laravel::time::{Timestamp, ToSpan};
use sha2::{Digest, Sha256};

use crate::models::{DeadlineEvent, DeadlineFeed, DeadlineReminder, ReminderStatus, SyncStatus};

pub mod guard;
pub mod ics;
pub mod reminders;

pub const NAME_MAX: usize = 120;
/// Redirects to follow before giving up, each one checked by the guard.
const MAX_HOPS: usize = 5;
const ERROR_MAX: usize = 500;

/// Which events count as deadlines, from the phrases in Settings.
#[derive(Debug, Clone)]
pub struct Rules {
    track: Vec<String>,
    ignore: Vec<String>,
}

fn phrases(text: &str) -> Vec<String> {
    text.lines()
        .map(|line| line.trim().to_lowercase())
        .filter(|line| !line.is_empty())
        .collect()
}

/// True when `phrase` appears in `text` as whole words, plurals included, so "exam" finds
/// "Final exams" but not "example".
fn has_phrase(text: &str, phrase: &str) -> bool {
    text.match_indices(phrase).any(|(index, _)| {
        let starts_word = text[..index]
            .chars()
            .next_back()
            .is_none_or(|before| !before.is_alphanumeric());
        let rest = &text[index + phrase.len()..];
        let tail: String = rest.chars().take_while(|ch| ch.is_alphanumeric()).collect();
        starts_word && matches!(tail.as_str(), "" | "s" | "es" | "zes")
    })
}

impl Rules {
    pub fn new(track: &str, ignore: &str) -> Self {
        Rules {
            track: phrases(track),
            ignore: phrases(ignore),
        }
    }

    pub async fn load() -> laravel::Result<Self> {
        Ok(Rules::new(
            &crate::settings::get_str("deadlines.track_phrases").await?,
            &crate::settings::get_str("deadlines.ignore_phrases").await?,
        ))
    }

    /// Ignore phrases win, then a title ending in "- due", then the track phrases.
    pub fn is_deadline(&self, summary: &str) -> bool {
        let summary = summary.to_lowercase();
        let summary = summary.trim();
        if self.ignore.iter().any(|phrase| has_phrase(summary, phrase)) {
            return false;
        }
        if summary.ends_with("- due") {
            return true;
        }
        self.track.iter().any(|phrase| has_phrase(summary, phrase))
    }
}

/// When an event is due. An all-day event is due at the last second of its day in the feed's
/// timezone, so "Last day to withdraw" counts the whole day.
pub fn due_at(start: &ics::When, source: &TimeZone) -> laravel::Result<Timestamp> {
    match start {
        ics::When::At(at) => Ok(*at),
        ics::When::Day(date) => date
            .at(23, 59, 59, 0)
            .to_zoned_datetime(source.clone())
            .map(|zoned| zoned.timestamp())
            .map_err(|error| laravel::Error::msg(error.to_string())),
    }
}

fn utc_midnight(date: &Date) -> laravel::Result<Timestamp> {
    date.at(0, 0, 0, 0)
        .to_zoned_datetime(TimeZone::UTC)
        .map(|zoned| zoned.timestamp())
        .map_err(|error| laravel::Error::msg(error.to_string()))
}

fn instant(when: &ics::When) -> laravel::Result<Timestamp> {
    match when {
        ics::When::At(at) => Ok(*at),
        ics::When::Day(date) => utc_midnight(date),
    }
}

fn fingerprint(event: &ics::Event) -> String {
    let mut hash = Sha256::new();
    for part in [
        event.summary.as_str(),
        event.description.as_deref().unwrap_or(""),
        event.location.as_deref().unwrap_or(""),
        &format!("{:?}", event.start),
        &format!("{:?}", event.end),
        &event.sequence.to_string(),
        event.last_modified.as_deref().unwrap_or(""),
    ] {
        hash.update(part.as_bytes());
        hash.update([0x1f]);
    }
    hex::encode(hash.finalize())
}

/// What a sync changed.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    pub created: usize,
    pub updated: usize,
    pub canceled: usize,
}

enum Fetched {
    NotModified,
    Body {
        text: String,
        etag: Option<String>,
        last_modified: Option<String>,
    },
}

/// Fetches the feed, following redirects by hand so the guard checks every hop. Error text never
/// includes the address: it is a private link.
async fn fetch(feed: &DeadlineFeed) -> Result<Fetched, String> {
    let mut url = guard::normalize(&feed.url).map_err(str::to_owned)?;
    for _ in 0..=MAX_HOPS {
        guard::check(&url).await.map_err(str::to_owned)?;
        let mut request = client::get(url.as_str())
            .redact_url()
            .accept("text/calendar, text/plain;q=0.8, */*;q=0.5")
            .timeout(30.seconds())
            .configure_transport(|transport| transport.redirect(reqwest::redirect::Policy::none()));
        if let Some(etag) = &feed.http_etag {
            request = request.header("If-None-Match", etag);
        }
        if let Some(modified) = &feed.http_last_modified {
            request = request.header("If-Modified-Since", modified);
        }
        let response = request.await.map_err(|error| {
            if error.is_timeout() {
                "The calendar server took too long to answer.".to_owned()
            } else {
                "Couldn't reach the calendar server.".to_owned()
            }
        })?;
        if response.status() == 304 {
            return Ok(Fetched::NotModified);
        }
        if response.redirect() {
            let location = response
                .header("location")
                .ok_or_else(|| "The calendar server sent a redirect with no address.".to_owned())?;
            url = url
                .join(location)
                .map_err(|_| "The calendar server redirected to an address Anaya can't read.".to_owned())?;
            if !matches!(url.scheme(), "https" | "http") {
                return Err("The calendar server redirected to an address Anaya can't read.".to_owned());
            }
            continue;
        }
        if !response.successful() {
            return Err(format!(
                "The calendar server answered HTTP {}.",
                response.status().as_u16()
            ));
        }
        return Ok(Fetched::Body {
            text: response.text().into_owned(),
            etag: response.header("etag").map(str::to_owned),
            last_modified: response.header("last-modified").map(str::to_owned),
        });
    }
    Err("The calendar server redirected too many times.".to_owned())
}

fn clip(text: String, max: usize) -> String {
    if text.chars().count() <= max {
        text
    } else {
        text.chars().take(max).collect()
    }
}

async fn record_error(feed: &mut DeadlineFeed, message: String) -> laravel::Result<()> {
    tracing::warn!(feed = feed.id, "deadlines sync failed");
    let now = laravel::now().timestamp();
    update!(feed {
        last_synced_at: Some(now),
        last_sync_status: Some(SyncStatus::Error),
        last_sync_error: Some(clip(message, ERROR_MAX)),
    })
    .await
}

/// Pulls the feed and brings its events in step: new ones are added, changed or returning ones
/// are updated, and ones gone from the feed are cancelled. The outer error is a database
/// failure; the inner one is what went wrong with the feed, already saved on it.
pub async fn sync(feed: &mut DeadlineFeed) -> laravel::Result<Result<Counts, String>> {
    let fetched = match fetch(feed).await {
        Ok(fetched) => fetched,
        Err(message) => {
            record_error(feed, message.clone()).await?;
            return Ok(Err(message));
        }
    };
    let now = laravel::now().timestamp();
    let (text, etag, last_modified) = match fetched {
        Fetched::NotModified => {
            update!(feed {
                last_synced_at: Some(now),
                last_sync_status: Some(SyncStatus::Unchanged),
                last_sync_error: None::<String>,
            })
            .await?;
            return Ok(Ok(Counts::default()));
        }
        Fetched::Body {
            text,
            etag,
            last_modified,
        } => (text, etag, last_modified),
    };
    let source = TimeZone::get(&feed.source_timezone).unwrap_or(TimeZone::UTC);
    let parsed = match ics::parse(&text, &source) {
        Ok(parsed) => parsed,
        Err(error) => {
            record_error(feed, error.to_string()).await?;
            return Ok(Err(error.to_string()));
        }
    };

    let counts = apply(feed, parsed, &source, now).await?;
    let live = DeadlineEvent::query()
        .filter(DeadlineEvent::deadline_feed_id.eq(feed.id))
        .filter(DeadlineEvent::canceled_at.is_null())
        .count()
        .await?;
    update!(feed {
        last_synced_at: Some(now),
        last_sync_status: Some(SyncStatus::Ok),
        last_sync_error: None::<String>,
        event_count: i32::try_from(live).unwrap_or(i32::MAX),
        http_etag: etag,
        http_last_modified: last_modified,
    })
    .await?;
    Ok(Ok(counts))
}

async fn apply(
    feed: &DeadlineFeed,
    parsed: Vec<ics::Event>,
    source: &TimeZone,
    now: Timestamp,
) -> laravel::Result<Counts> {
    let rules = Rules::load().await?;
    let mut existing: HashMap<String, DeadlineEvent> = DeadlineEvent::query()
        .filter(DeadlineEvent::deadline_feed_id.eq(feed.id))
        .get()
        .await?
        .into_iter()
        .map(|event| (event.uid.clone(), event))
        .collect();
    let mut counts = Counts::default();

    for incoming in parsed {
        let hash = fingerprint(&incoming);
        let is_deadline = rules.is_deadline(&incoming.summary);
        let due = due_at(&incoming.start, source)?;
        let starts_at = instant(&incoming.start)?;
        let ends_at = incoming.end.as_ref().map(instant).transpose()?;
        let all_day = matches!(incoming.start, ics::When::Day(_));
        let summary = clip(incoming.summary.clone(), 500);
        let location = incoming.location.clone().map(|text| clip(text, 500));

        match existing.remove(&incoming.uid) {
            Some(mut event) => {
                let changed = event.raw_hash != hash || event.canceled_at.is_some();
                if changed {
                    update!(event {
                        summary: summary,
                        description: incoming.description,
                        location: location,
                        starts_at: starts_at,
                        ends_at: ends_at,
                        all_day: all_day,
                        due_at: due,
                        sequence: incoming.sequence,
                        source_last_modified: incoming.last_modified,
                        is_deadline: is_deadline,
                        canceled_at: None::<Timestamp>,
                        raw_hash: hash,
                    })
                    .await?;
                    counts.updated += 1;
                    reminders::schedule(&event, now).await?;
                } else if event.is_deadline != is_deadline {
                    // The phrases in Settings changed since the last sync.
                    update!(event {
                        is_deadline: is_deadline
                    })
                    .await?;
                    reminders::schedule(&event, now).await?;
                }
            }
            None => {
                let event = create!(DeadlineEvent {
                    deadline_feed_id: feed.id,
                    uid: clip(incoming.uid, 255),
                    summary: summary,
                    description: incoming.description,
                    location: location,
                    starts_at: starts_at,
                    ends_at: ends_at,
                    all_day: all_day,
                    due_at: due,
                    sequence: incoming.sequence,
                    source_last_modified: incoming.last_modified,
                    is_deadline: is_deadline,
                    raw_hash: hash,
                })
                .await?;
                counts.created += 1;
                reminders::schedule(&event, now).await?;
            }
        }
    }

    for (_, mut gone) in existing {
        if gone.canceled_at.is_none() {
            update!(gone { canceled_at: Some(now) }).await?;
            reminders::cancel_pending(gone.id).await?;
            counts.canceled += 1;
        }
    }
    Ok(counts)
}

/// Applies the phrases in Settings to every live event of the owner's feeds, right after they change.
pub async fn reclassify(user_id: u64) -> laravel::Result<usize> {
    let feeds: Vec<u64> = DeadlineFeed::query()
        .filter(DeadlineFeed::user_id.eq(user_id))
        .get()
        .await?
        .into_iter()
        .map(|feed| feed.id)
        .collect();
    if feeds.is_empty() {
        return Ok(0);
    }
    let rules = Rules::load().await?;
    let now = laravel::now().timestamp();
    let events = DeadlineEvent::query()
        .filter(DeadlineEvent::deadline_feed_id.is_in(feeds))
        .filter(DeadlineEvent::canceled_at.is_null())
        .get()
        .await?;
    let mut changed = 0;
    for mut event in events {
        let is_deadline = rules.is_deadline(&event.summary);
        if event.is_deadline != is_deadline {
            update!(event {
                is_deadline: is_deadline
            })
            .await?;
            reminders::schedule(&event, now).await?;
            changed += 1;
        }
    }
    Ok(changed)
}

/// Syncs every active feed. Used by the schedule.
pub async fn sync_all() -> laravel::Result<()> {
    let feeds = DeadlineFeed::query()
        .filter(DeadlineFeed::active.eq(true))
        .get()
        .await?;
    for mut feed in feeds {
        // A feed's own failure is saved on it and shown in Settings, so only database errors stop the run.
        let _ = sync(&mut feed).await?;
    }
    Ok(())
}

/// Removes a feed with its events and their reminders.
pub async fn remove(feed: DeadlineFeed) -> laravel::Result<()> {
    let ids: Vec<u64> = DeadlineEvent::query()
        .filter(DeadlineEvent::deadline_feed_id.eq(feed.id))
        .get()
        .await?
        .into_iter()
        .map(|event| event.id)
        .collect();
    if !ids.is_empty() {
        DeadlineReminder::query()
            .filter(DeadlineReminder::deadline_event_id.is_in(ids))
            .filter(DeadlineReminder::status.eq(ReminderStatus::Pending))
            .update()
            .status(ReminderStatus::Cancelled)
            .await?;
    }
    feed.delete().await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> Rules {
        Rules::new(
            "assignment\nquiz\nexam\ndeadline\nlast day\nwithdrawal",
            "grades published\nfirst day of\nstarts\ndiscussion forum",
        )
    }

    #[test]
    fn the_rules_pick_out_deadlines() {
        let rules = rules();
        assert!(rules.is_deadline("Essay 2 - due"));
        assert!(rules.is_deadline("Graded Quiz Unit 4"));
        assert!(rules.is_deadline("Self-quiz 3"));
        assert!(rules.is_deadline("Final exams"));
        assert!(rules.is_deadline("Last day to request withdrawal"));
        assert!(!rules.is_deadline("Worked example"));
        assert!(!rules.is_deadline("Term starts"));
        assert!(!rules.is_deadline("Discussion forum: unit 2 assignment"));
        assert!(!rules.is_deadline("Grades published for the exam"));
        assert!(!rules.is_deadline("Coffee with the study group"));
    }

    #[test]
    fn an_all_day_event_is_due_at_the_end_of_its_day_in_the_feed_timezone() {
        let la = TimeZone::get("America/Los_Angeles").unwrap();
        let day = ics::When::Day(Date::new(2027, 1, 20).unwrap());
        assert_eq!(due_at(&day, &la).unwrap(), "2027-01-21T07:59:59Z".parse().unwrap());
        let at = ics::When::At("2027-01-15T07:59:00Z".parse().unwrap());
        assert_eq!(due_at(&at, &la).unwrap(), "2027-01-15T07:59:00Z".parse().unwrap());
    }
}
