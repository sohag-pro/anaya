//! Tasks: the one place that changes a task's status, so every screen and channel follows the
//! same rules and reminders stay in step.

use laravel::model::{create, update};
use laravel::time::Timestamp;
use laravel::time::tz::TimeZone;

use crate::models::{Priority, Task, TaskSource, TaskStatus};

pub mod extract;
pub mod reminders;

pub const TITLE_MAX: usize = 500;
pub const NOTES_MAX: usize = 10_000;

/// The sidebar badge: tasks waiting for a decision in the inbox plus open tasks past their due time.
pub async fn badge(user_id: u64) -> laravel::Result<u64> {
    let inbox = Task::query()
        .filter(Task::user_id.eq(user_id))
        .filter(Task::status.is_in(TaskStatus::INBOX))
        .count()
        .await?;
    let overdue = Task::query()
        .filter(Task::user_id.eq(user_id))
        .filter(Task::status.is_in(TaskStatus::ACTIVE))
        .filter(Task::due_at.lt(laravel::now().timestamp()))
        .count()
        .await?;
    Ok(inbox + overdue)
}

/// What the owner typed into the task form.
#[derive(Debug, Clone)]
pub struct Draft {
    pub title: String,
    pub notes: Option<String>,
    pub due_at: Option<Timestamp>,
    pub priority: Priority,
}

pub async fn create(user_id: u64, draft: Draft) -> laravel::Result<Task> {
    let task = create!(Task {
        user_id: user_id,
        title: draft.title,
        notes: draft.notes,
        due_at: draft.due_at,
        priority: draft.priority,
        status: TaskStatus::Todo,
        source_type: TaskSource::Manual,
        overdue_nags: 0,
        clarify_rounds: 0_i16,
    })
    .await?;
    reminders::schedule(&task).await?;
    Ok(task)
}

pub async fn edit(task: &mut Task, draft: Draft) -> laravel::Result<()> {
    let due_changed = task.due_at != draft.due_at;
    update!(task {
        title: draft.title,
        notes: draft.notes,
        due_at: draft.due_at,
        priority: draft.priority,
    })
    .await?;
    if due_changed {
        reset_overdue(task).await?;
    }
    reminders::schedule(task).await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Accept a proposed task onto the list.
    Approve,
    Start,
    Done,
    Discard,
    /// Bring a done or discarded task back.
    Reopen,
}

impl Action {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "approve" => Action::Approve,
            "start" => Action::Start,
            "done" => Action::Done,
            "discard" => Action::Discard,
            "reopen" => Action::Reopen,
            _ => return None,
        })
    }

    fn target(self, from: TaskStatus) -> Option<TaskStatus> {
        use TaskStatus::*;
        match (self, from) {
            (Action::Approve, Proposed) => Some(Todo),
            (Action::Start, Todo | Snoozed) => Some(Doing),
            (Action::Done, Todo | Doing | Snoozed) => Some(Done),
            (Action::Discard, Proposed | NeedsClarification | Todo | Doing | Snoozed) => Some(Discarded),
            (Action::Reopen, Done | Discarded) => Some(Todo),
            _ => None,
        }
    }
}

/// Moves the task if the action applies to its status. Returns whether it moved.
pub async fn apply(task: &mut Task, action: Action) -> laravel::Result<bool> {
    let Some(status) = action.target(task.status) else {
        return Ok(false);
    };
    let completed_at = (status == TaskStatus::Done)
        .then(laravel::now)
        .map(|now| now.timestamp());
    update!(task {
        status: status,
        completed_at: completed_at
    })
    .await?;
    if action == Action::Reopen {
        reset_overdue(task).await?;
    }
    reminders::schedule(task).await?;
    if task.source_type == crate::models::TaskSource::Person {
        // Boxed: closing a check-in task can close another through People.
        Box::pin(crate::people::on_task_status(task)).await?;
    }
    Ok(true)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Snooze {
    OneHour,
    ThreeHours,
    /// 09:00 tomorrow in the owner's timezone.
    Tomorrow,
    /// 09:00 next Monday in the owner's timezone.
    NextWeek,
}

impl Snooze {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "1h" => Snooze::OneHour,
            "3h" => Snooze::ThreeHours,
            "tomorrow" => Snooze::Tomorrow,
            "next_week" => Snooze::NextWeek,
            _ => return None,
        })
    }

    pub fn target(self, now: Timestamp, tz: &TimeZone) -> laravel::Result<Timestamp> {
        use laravel::time::ToSpan;
        let local = now.to_zoned_datetime(tz.clone());
        let nine = |days: i64| -> laravel::Result<Timestamp> {
            let date = local
                .date()
                .checked_add(days.days())
                .map_err(|error| laravel::Error::msg(error.to_string()))?;
            let zoned = date
                .at(9, 0, 0, 0)
                .to_zoned_datetime(tz.clone())
                .map_err(|error| laravel::Error::msg(error.to_string()))?;
            Ok(zoned.timestamp())
        };
        match self {
            Snooze::OneHour => Ok(now + 1.hour()),
            Snooze::ThreeHours => Ok(now + 3.hours()),
            Snooze::Tomorrow => nine(1),
            Snooze::NextWeek => {
                let weekday = i64::from(local.weekday().to_monday_one_offset());
                nine(8 - weekday)
            }
        }
    }
}

/// Moves the due time to the preset and keeps the task off the overdue nags until then.
pub async fn snooze(task: &mut Task, preset: Snooze) -> laravel::Result<bool> {
    if !task.status.is_active() {
        return Ok(false);
    }
    let tz = crate::settings::timezone().await?;
    let due = preset.target(laravel::now().timestamp(), &tz)?;
    update!(task {
        status: TaskStatus::Snoozed,
        due_at: Some(due)
    })
    .await?;
    reset_overdue(task).await?;
    reminders::schedule(task).await?;
    Ok(true)
}

async fn reset_overdue(task: &mut Task) -> laravel::Result<()> {
    if task.overdue_nags != 0 || task.last_overdue_nag_at.is_some() {
        update!(task {
            overdue_nags: 0,
            last_overdue_nag_at: None::<Timestamp>
        })
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    #[test]
    fn snooze_presets_land_on_nine_in_the_owners_timezone() {
        let dhaka = TimeZone::get("Asia/Dhaka").unwrap();
        // Saturday 26 December 2026, 22:30 in Dhaka (UTC+6).
        let now = at("2026-12-26T16:30:00Z");

        assert_eq!(Snooze::OneHour.target(now, &dhaka).unwrap(), at("2026-12-26T17:30:00Z"));
        assert_eq!(
            Snooze::ThreeHours.target(now, &dhaka).unwrap(),
            at("2026-12-26T19:30:00Z")
        );
        // Sunday 27 December, 09:00 Dhaka.
        assert_eq!(
            Snooze::Tomorrow.target(now, &dhaka).unwrap(),
            at("2026-12-27T03:00:00Z")
        );
        // Monday 28 December, 09:00 Dhaka.
        assert_eq!(
            Snooze::NextWeek.target(now, &dhaka).unwrap(),
            at("2026-12-28T03:00:00Z")
        );
    }

    #[test]
    fn next_week_from_a_monday_is_the_following_monday() {
        let utc = TimeZone::UTC;
        let monday = at("2026-12-28T08:00:00Z");
        assert_eq!(
            Snooze::NextWeek.target(monday, &utc).unwrap(),
            at("2027-01-04T09:00:00Z")
        );
    }

    #[test]
    fn actions_only_apply_to_the_statuses_they_name() {
        use TaskStatus::*;
        assert_eq!(Action::Approve.target(Proposed), Some(Todo));
        assert_eq!(Action::Approve.target(NeedsClarification), None);
        assert_eq!(Action::Done.target(Proposed), None);
        assert_eq!(Action::Done.target(Snoozed), Some(Done));
        assert_eq!(Action::Reopen.target(Todo), None);
        assert_eq!(Action::Reopen.target(Discarded), Some(Todo));
        assert_eq!(Action::Start.target(Doing), None);
    }
}
