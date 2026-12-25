//! Deadline reminders: a push a week, five, three and two days, a day and twelve hours before
//! each tracked deadline, grouped when several fall due together, plus a morning list of the
//! week ahead.

use std::collections::BTreeMap;

use laravel::model::{create, update};
use laravel::time::tz::TimeZone;
use laravel::time::{Timestamp, ToSpan};

use crate::models::{DeadlineEvent, DeadlineFeed, DeadlineReminder, Override, ReminderStatus};
use crate::push::{self, Notification};

/// The rung's label and its minutes before the due time.
pub const LADDER: [(&str, i64); 6] = [
    ("7d", 10_080),
    ("5d", 7_200),
    ("3d", 4_320),
    ("2d", 2_880),
    ("1d", 1_440),
    ("12h", 720),
];
const CHANNEL: &str = "push";
const BATCH: u64 = 100;
/// How many deadlines a notification lists before "and N more".
const LIST_MAX: usize = 6;

/// Replaces the event's pending reminders with the rungs still ahead, when it is tracked.
pub async fn schedule(event: &DeadlineEvent, now: Timestamp) -> laravel::Result<()> {
    cancel_pending(event.id).await?;
    if !event.armed() || event.canceled_at.is_some() {
        return Ok(());
    }
    for (lead, minutes) in LADDER {
        let fire_at = event.due_at - minutes.minutes();
        if fire_at > now {
            create!(DeadlineReminder {
                deadline_event_id: event.id,
                fire_at: fire_at,
                lead: lead.to_owned(),
                channel: CHANNEL.to_owned(),
                status: ReminderStatus::Pending,
            })
            .await?;
        }
    }
    Ok(())
}

pub async fn cancel_pending(event_id: u64) -> laravel::Result<()> {
    DeadlineReminder::query()
        .filter(DeadlineReminder::deadline_event_id.eq(event_id))
        .filter(DeadlineReminder::status.eq(ReminderStatus::Pending))
        .update()
        .status(ReminderStatus::Cancelled)
        .await?;
    Ok(())
}

/// Tracks or ignores one event, whatever the phrases say, and reschedules its reminders.
pub async fn set_override(event: &mut DeadlineEvent, choice: Override) -> laravel::Result<()> {
    update!(event {
        user_override: Some(choice)
    })
    .await?;
    schedule(event, laravel::now().timestamp()).await
}

pub fn lead_words(lead: &str) -> &'static str {
    match lead {
        "7d" => "1 week",
        "5d" => "5 days",
        "3d" => "3 days",
        "2d" => "2 days",
        "1d" => "1 day",
        _ => "12 hours",
    }
}

/// A course code at the start of the location, such as "HIS 1010" in "HIS 1010 Week 3".
pub fn course_code(location: Option<&str>) -> Option<String> {
    let text = location?.trim_start();
    let letters = text.chars().take_while(|ch| ch.is_ascii_uppercase()).count();
    if !(2..=5).contains(&letters) {
        return None;
    }
    let rest = &text[letters..];
    let gap = usize::from(rest.starts_with(' '));
    let digits = rest[gap..].chars().take_while(char::is_ascii_digit).count();
    if !(3..=4).contains(&digits) {
        return None;
    }
    Some(text[..letters + gap + digits].to_owned())
}

fn line(event: &DeadlineEvent) -> String {
    match course_code(event.location.as_deref()) {
        Some(code) => format!("{} · {code}", event.summary),
        None => event.summary.clone(),
    }
}

fn when(at: Timestamp, tz: &TimeZone) -> String {
    at.to_zoned_datetime(tz.clone())
        .strftime("%a %-d %b, %H:%M")
        .to_string()
}

fn list(lines: impl IntoIterator<Item = String>, total: usize) -> String {
    let mut body: Vec<String> = lines.into_iter().take(LIST_MAX).collect();
    if total > LIST_MAX {
        body.push(format!("and {} more", total - LIST_MAX));
    }
    body.join("\n")
}

/// One notification for the deadlines on the same rung with the same due time.
pub fn notification(lead: &str, due: Timestamp, events: &[DeadlineEvent], tz: &TimeZone) -> Notification {
    let words = lead_words(lead);
    let (title, body) = match events {
        [one] => (format!("Due in {words}: {}", one.summary), {
            let mut body = format!("Due {}", when(due, tz));
            if let Some(code) = course_code(one.location.as_deref()) {
                body.push_str(&format!(" · {code}"));
            }
            body
        }),
        many => (
            format!("{} deadlines due in {words}", many.len()),
            format!("Due {}\n{}", when(due, tz), list(many.iter().map(line), many.len())),
        ),
    };
    Notification::new(title, body, "/tasks?view=deadlines".to_owned())
        .tag("deadlines", due.as_second().unsigned_abs())
        .urgent()
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tick {
    pub sent: usize,
    pub failed: usize,
    pub cancelled: usize,
}

/// Runs every minute: sends the reminders that are due, one notification per group.
pub async fn tick() -> laravel::Result<Tick> {
    let now = laravel::now().timestamp();
    let due = DeadlineReminder::query()
        .filter(DeadlineReminder::status.eq(ReminderStatus::Pending))
        .filter(DeadlineReminder::fire_at.le(now))
        .order_by(DeadlineReminder::fire_at)
        .limit(BATCH)
        .get()
        .await?;
    let mut result = Tick::default();
    if due.is_empty() {
        return Ok(result);
    }
    let tz = crate::settings::timezone().await?;

    // (owner, rung, due time) -> the reminders and their events.
    let mut groups: BTreeMap<(u64, String, i64), Vec<(DeadlineReminder, DeadlineEvent)>> = BTreeMap::new();
    for mut reminder in due {
        let event = DeadlineEvent::find(reminder.deadline_event_id).await?;
        let feed = match &event {
            Some(event) => DeadlineFeed::find(event.deadline_feed_id).await?,
            None => None,
        };
        match (event, feed) {
            (Some(event), Some(feed)) if event.armed() && event.canceled_at.is_none() && event.due_at > now => {
                let key = (feed.user_id, reminder.lead.clone(), event.due_at.as_second());
                groups.entry(key).or_default().push((reminder, event));
            }
            _ => {
                update!(reminder {
                    status: ReminderStatus::Cancelled
                })
                .await?;
                result.cancelled += 1;
            }
        }
    }

    for ((user_id, lead, _), members) in groups {
        let due = members[0].1.due_at;
        let events: Vec<DeadlineEvent> = members.iter().map(|(_, event)| event.clone()).collect();
        let delivered = push::notify(user_id, &notification(&lead, due, &events, &tz)).await > 0;
        for (mut reminder, _) in members {
            if delivered {
                update!(reminder {
                    status: ReminderStatus::Sent,
                    sent_at: Some(laravel::now().timestamp()),
                })
                .await?;
                result.sent += 1;
            } else {
                update!(reminder {
                    status: ReminderStatus::Failed,
                    error: Some("No browser took the notification.".to_owned()),
                })
                .await?;
                result.failed += 1;
            }
        }
    }
    Ok(result)
}

/// The tracked deadlines due in the next seven days for one owner, soonest first.
pub async fn week_ahead(user_id: u64, now: Timestamp) -> laravel::Result<Vec<DeadlineEvent>> {
    let feeds: Vec<u64> = DeadlineFeed::query()
        .filter(DeadlineFeed::user_id.eq(user_id))
        .get()
        .await?
        .into_iter()
        .map(|feed| feed.id)
        .collect();
    if feeds.is_empty() {
        return Ok(Vec::new());
    }
    Ok(DeadlineEvent::query()
        .filter(DeadlineEvent::deadline_feed_id.is_in(feeds))
        .filter(DeadlineEvent::canceled_at.is_null())
        .filter(DeadlineEvent::due_at.gt(now))
        .filter(DeadlineEvent::due_at.le(now + 168.hours()))
        .order_by(DeadlineEvent::due_at)
        .get()
        .await?
        .into_iter()
        .filter(DeadlineEvent::armed)
        .collect())
}

/// The morning list. Runs hourly and sends only in the owner's chosen hour.
pub async fn digest() -> laravel::Result<usize> {
    if !crate::settings::get_bool("deadlines.digest").await? {
        return Ok(0);
    }
    let tz = crate::settings::timezone().await?;
    let now = laravel::now().timestamp();
    let hour = i64::from(now.to_zoned_datetime(tz.clone()).hour());
    if hour != crate::settings::get_int("deadlines.digest_hour").await? {
        return Ok(0);
    }
    let mut owners: Vec<u64> = DeadlineFeed::query()
        .get()
        .await?
        .into_iter()
        .map(|feed| feed.user_id)
        .collect();
    owners.sort_unstable();
    owners.dedup();

    let mut sent = 0;
    for user_id in owners {
        let events = week_ahead(user_id, now).await?;
        if events.is_empty() {
            continue;
        }
        let title = match events.len() {
            1 => "1 deadline in the next 7 days".to_owned(),
            n => format!("{n} deadlines in the next 7 days"),
        };
        let body = list(
            events
                .iter()
                .map(|event| format!("{} · {}", line(event), when(event.due_at, &tz))),
            events.len(),
        );
        let notification = Notification::new(title, body, "/tasks?view=deadlines".to_owned()).tag("deadlines", "week");
        if push::notify(user_id, &notification).await > 0 {
            sent += 1;
        }
    }
    Ok(sent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn course_codes_come_from_the_start_of_the_location() {
        assert_eq!(course_code(Some("HIS 1010 Week 3")).as_deref(), Some("HIS 1010"));
        assert_eq!(course_code(Some("  CS1102 lab")).as_deref(), Some("CS1102"));
        assert_eq!(course_code(Some("Room 4")), None);
        assert_eq!(course_code(Some("A 101")), None);
        assert_eq!(course_code(None), None);
    }
}
