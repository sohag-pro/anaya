//! The reminder ladder: a push a week, three days, a day, three hours, an hour, half an hour and
//! five minutes before a task is due, then nags with a growing gap while it stays overdue.

use laravel::model::{create, update};
use laravel::time::tz::TimeZone;
use laravel::time::{Timestamp, ToSpan};

use crate::models::{Priority, ReminderStatus, Task, TaskReminder, TaskStatus};
use crate::push::{self, Notification};

/// Minutes before the due time.
pub const LADDER: [i64; 7] = [10_080, 4_320, 1_440, 180, 60, 30, 5];
/// The longest gap between two overdue nags.
pub const MAX_NAG_GAP_HOURS: i64 = 24;
const CHANNEL: &str = "push";
const BATCH: u64 = 100;

/// Replaces the task's pending reminders with the ladder from now to its due time.
pub async fn schedule(task: &Task) -> laravel::Result<()> {
    cancel(task.id).await?;
    let (Some(due), true) = (task.due_at, task.status.is_active()) else {
        return Ok(());
    };
    let now = laravel::now().timestamp();
    for minutes in LADDER {
        let fire_at = due - minutes.minutes();
        if fire_at > now {
            pending(task.id, fire_at).await?;
        }
    }
    Ok(())
}

pub async fn cancel(task_id: u64) -> laravel::Result<()> {
    TaskReminder::query()
        .filter(TaskReminder::task_id.eq(task_id))
        .filter(TaskReminder::status.eq(ReminderStatus::Pending))
        .update()
        .status(ReminderStatus::Cancelled)
        .await?;
    Ok(())
}

async fn pending(task_id: u64, fire_at: Timestamp) -> laravel::Result<TaskReminder> {
    create!(TaskReminder {
        task_id: task_id,
        fire_at: fire_at,
        channel: CHANNEL.to_owned(),
        status: ReminderStatus::Pending,
    })
    .await
}

/// The gap after `nags` overdue nags: 1, 2, 4, 8 and 16 hours, then a day.
pub fn nag_gap_hours(nags: i32) -> i64 {
    2_i64.saturating_pow(nags.clamp(0, 30) as u32).min(MAX_NAG_GAP_HOURS)
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tick {
    pub nagged: usize,
    pub sent: usize,
    pub failed: usize,
}

/// Runs every minute: queues a nag for each overdue task whose gap has passed, then sends every
/// reminder that is due. A task gets one notification per tick even if several were due.
pub async fn tick() -> laravel::Result<Tick> {
    let mut result = Tick {
        nagged: nag_overdue().await?,
        ..Tick::default()
    };
    let now = laravel::now().timestamp();
    let due = TaskReminder::query()
        .filter(TaskReminder::status.eq(ReminderStatus::Pending))
        .filter(TaskReminder::fire_at.le(now))
        .order_by(TaskReminder::fire_at)
        .limit(BATCH)
        .get()
        .await?;
    if due.is_empty() {
        return Ok(result);
    }
    let tz = crate::settings::timezone().await?;

    let mut seen = Vec::new();
    // Newest first, so the one that goes out is the closest to the due time.
    for mut reminder in due.into_iter().rev() {
        if seen.contains(&reminder.task_id) {
            update!(reminder {
                status: ReminderStatus::Cancelled
            })
            .await?;
            continue;
        }
        seen.push(reminder.task_id);
        let Some(task) = Task::find(reminder.task_id).await? else {
            continue;
        };
        if !task.status.is_active() {
            cancel(task.id).await?;
            continue;
        }
        let notification = notification(&task, now, &tz);
        if push::notify(task.user_id, &notification).await > 0 {
            update!(reminder {
                status: ReminderStatus::Sent,
                sent_at: Some(laravel::now().timestamp())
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
    Ok(result)
}

async fn nag_overdue() -> laravel::Result<usize> {
    let now = laravel::now().timestamp();
    let overdue = Task::query()
        .filter(Task::status.is_in(TaskStatus::ACTIVE))
        .filter(Task::due_at.lt(now))
        .get()
        .await?;
    let mut nagged = 0;
    for mut task in overdue {
        if let Some(last) = task.last_overdue_nag_at
            && now < last + nag_gap_hours(task.overdue_nags - 1).hours()
        {
            continue;
        }
        let waiting = TaskReminder::query()
            .filter(TaskReminder::task_id.eq(task.id))
            .filter(TaskReminder::status.eq(ReminderStatus::Pending))
            .count()
            .await?;
        if waiting > 0 {
            continue;
        }
        pending(task.id, now).await?;
        update!(task {
            overdue_nags: task.overdue_nags + 1,
            last_overdue_nag_at: Some(now)
        })
        .await?;
        nagged += 1;
    }
    Ok(nagged)
}

/// "Due in 3 hours · Mon 28 Dec, 14:00", or "Overdue since Mon 28 Dec, 14:00".
pub fn notification(task: &Task, now: Timestamp, tz: &TimeZone) -> Notification {
    let title = match task.priority {
        Priority::P0 | Priority::P1 => format!("{} · {}", task.priority.label(), cut(&task.title, 120)),
        _ => cut(&task.title, 120),
    };
    let mut body = match task.due_at {
        Some(due) => {
            let when = due
                .to_zoned_datetime(tz.clone())
                .strftime("%a %-d %b, %H:%M")
                .to_string();
            if due > now {
                format!("Due in {} · {when}", in_words(due.duration_since(now).as_secs() / 60))
            } else {
                format!("Overdue since {when}")
            }
        }
        None => "No due date".to_owned(),
    };
    if let Some(first) = task
        .notes
        .as_deref()
        .and_then(|notes| notes.lines().find(|line| !line.trim().is_empty()))
    {
        body.push('\n');
        body.push_str(&cut(first.trim(), 120));
    }
    Notification::new(title, body, format!("/tasks?task={}", task.id))
        .tag("tasks", task.id)
        .urgent()
        .whatsapp(crate::whatsapp::cards::task_reminder(task).alert("tasks"))
}

/// Rounds to the ladder's units: "5 minutes", "1 hour", "3 days", "1 week".
pub fn in_words(minutes: i64) -> String {
    let plural = |n: i64, unit: &str| {
        if n == 1 {
            format!("1 {unit}")
        } else {
            format!("{n} {unit}s")
        }
    };
    match minutes.max(1) {
        m if m < 60 => plural(m, "minute"),
        m if m < 1_440 => plural((m + 30) / 60, "hour"),
        m if m < 10_080 => plural((m + 720) / 1_440, "day"),
        m => plural((m + 5_040) / 10_080, "week"),
    }
}

fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_owned()
    } else {
        let mut short: String = text.chars().take(max - 1).collect();
        short.push('…');
        short
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nag_gap_doubles_up_to_a_day() {
        let gaps: Vec<i64> = (0..7).map(nag_gap_hours).collect();
        assert_eq!(gaps, [1, 2, 4, 8, 16, 24, 24]);
        assert_eq!(nag_gap_hours(-1), 1);
        assert_eq!(nag_gap_hours(i32::MAX), 24);
    }

    #[test]
    fn durations_read_in_the_ladders_units() {
        assert_eq!(in_words(5), "5 minutes");
        assert_eq!(in_words(1), "1 minute");
        assert_eq!(in_words(60), "1 hour");
        assert_eq!(in_words(180), "3 hours");
        assert_eq!(in_words(1_440), "1 day");
        assert_eq!(in_words(4_320), "3 days");
        assert_eq!(in_words(10_080), "1 week");
    }
}
