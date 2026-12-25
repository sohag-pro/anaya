//! People reminders, as tasks: a yearly date coming up, and a person overdue for contact. Each
//! occurrence opens one task. A task the owner closed is never opened again for that occurrence;
//! one People itself superseded, after an edit, may be.

use laravel::model::{create, update};
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;

use super::{Cadence, cadence, date_kind, next_occurrence, turns};
use crate::models::{PeopleReminder, Person, PersonDate, Priority, Task, TaskSource, TaskStatus};
use crate::tasks::{self, Action};

fn short_day(day: Date) -> String {
    day.strftime("%-d %b").to_string()
}

fn at(day: Date, hour: i8, zone: &TimeZone) -> Option<Timestamp> {
    day.at(hour, 0, 0, 0)
        .to_zoned_datetime(zone.clone())
        .ok()
        .map(|zoned| zoned.timestamp())
}

pub fn date_title(name: &str, kind: &str, title: Option<&str>, year: Option<i32>, occurrence: Date) -> String {
    let what = match (kind, title) {
        ("custom", Some(title)) => title.to_owned(),
        (kind, _) => date_kind(kind).unwrap_or("Date").to_lowercase(),
    };
    let mut title = if kind == "custom" {
        format!("{name} · {what}")
    } else {
        format!("{name}'s {what}")
    };
    if let Some(years) = turns(year, occurrence).filter(|years| *years > 0) {
        title.push_str(&match kind {
            "birthday" => format!(" · turns {years}"),
            _ => format!(" · {years} years"),
        });
    }
    title.push_str(&format!(" · {}", short_day(occurrence)));
    title
}

fn is_open(task: &Task) -> bool {
    TaskStatus::ACTIVE.contains(&task.status) || TaskStatus::INBOX.contains(&task.status)
}

/// Opens the task for an occurrence unless it already has one. Returns whether it opened one.
async fn ensure(
    owner: u64,
    person: &Person,
    key: String,
    kind: &str,
    title: String,
    due_at: Option<Timestamp>,
) -> laravel::Result<bool> {
    let existing = PeopleReminder::query()
        .filter(PeopleReminder::key.eq(key.clone()))
        .first()
        .await?;
    if existing
        .as_ref()
        .is_some_and(|reminder| reminder.superseded_at.is_none())
    {
        return Ok(false);
    }
    let mut task = tasks::create(
        owner,
        tasks::Draft {
            title,
            notes: None,
            due_at,
            priority: Priority::P2,
        },
    )
    .await?;
    update!(task {
        source_type: TaskSource::Person,
        source_id: Some(person.id as i64),
    })
    .await?;
    match existing {
        Some(mut reminder) => {
            update!(reminder {
                task_id: Some(task.id),
                superseded_at: None::<Timestamp>,
            })
            .await?;
        }
        None => {
            create!(PeopleReminder {
                person_id: person.id,
                key: key,
                kind: kind.to_owned(),
                task_id: Some(task.id),
            })
            .await?;
        }
    }
    Ok(true)
}

/// Checks one person's dates and cadence. Returns how many tasks it opened.
pub async fn check_person(owner: u64, person: &Person, zone: &TimeZone) -> laravel::Result<usize> {
    if person.deleted_at.is_some() {
        return Ok(0);
    }
    let today = super::today(zone);
    let mut opened = 0;
    let dates = PersonDate::query()
        .filter(PersonDate::person_id.eq(person.id))
        .filter(PersonDate::remind.eq(true))
        .get()
        .await?;
    for date in dates {
        let Some(occurrence) = next_occurrence(date.month, date.day, today) else {
            continue;
        };
        let days = today.until(occurrence).map(|span| span.get_days()).unwrap_or(0);
        if days > date.lead_days.max(0) {
            continue;
        }
        let key = format!("date:{}:{occurrence}", date.id);
        let title = date_title(
            &person.display_name,
            &date.kind,
            date.title.as_deref(),
            date.year,
            occurrence,
        );
        if ensure(owner, person, key, "date", title, at(occurrence, 9, zone)).await? {
            opened += 1;
        }
    }

    if let Some(state) = cadence(person, Timestamp::now()).filter(|state| state.state == Cadence::Overdue) {
        let went = state.due_at.to_zoned_datetime(zone.clone()).date();
        let open = PeopleReminder::query()
            .filter(PeopleReminder::person_id.eq(person.id))
            .filter(PeopleReminder::kind.eq("contact"))
            .filter(PeopleReminder::superseded_at.is_null())
            .get()
            .await?;
        let mut has_open = false;
        for reminder in &open {
            if let Some(task_id) = reminder.task_id
                && Task::find(task_id).await?.is_some_and(|task| is_open(&task))
            {
                has_open = true;
            }
        }
        if !has_open {
            let due = at(today, 18, zone)
                .filter(|due| *due > Timestamp::now())
                .unwrap_or_else(Timestamp::now);
            let key = format!("contact:{}:{went}", person.id);
            let title = format!("Check in with {}", person.display_name);
            if ensure(owner, person, key, "contact", title, Some(due)).await? {
                opened += 1;
            }
        }
    }
    Ok(opened)
}

/// The daily pass over everyone.
pub async fn tick() -> laravel::Result<usize> {
    let Some(owner) = crate::internet::alerts::owner().await? else {
        return Ok(0);
    };
    let zone = crate::settings::timezone().await?;
    let people = Person::query().filter(Person::deleted_at.is_null()).get().await?;
    let mut opened = 0;
    for person in &people {
        opened += check_person(owner.id, person, &zone).await?;
    }
    Ok(opened)
}

/// Re-checks one person now, after an edit.
pub async fn recheck(person: &Person) -> laravel::Result<usize> {
    let Some(owner) = crate::internet::alerts::owner().await? else {
        return Ok(0);
    };
    check_person(owner.id, person, &crate::settings::timezone().await?).await
}

async fn supersede_rows(rows: Vec<PeopleReminder>) -> laravel::Result<()> {
    for mut reminder in rows {
        if let Some(task_id) = reminder.task_id
            && let Some(mut task) = Task::find(task_id).await?
            && is_open(&task)
        {
            update!(reminder {
                superseded_at: Some(Timestamp::now())
            })
            .await?;
            tasks::apply(&mut task, Action::Discard).await?;
        }
    }
    Ok(())
}

/// Discards this person's open reminder tasks, of one kind or all, so a later check may open fresh
/// ones.
pub async fn supersede(person_id: u64, kind: Option<&str>) -> laravel::Result<()> {
    let mut query = PeopleReminder::query().filter(PeopleReminder::person_id.eq(person_id));
    if let Some(kind) = kind {
        query = query.filter(PeopleReminder::kind.eq(kind));
    }
    supersede_rows(query.get().await?).await
}

/// Discards the open reminder for one date that changed or went away.
pub async fn supersede_date(person_id: u64, date_id: u64) -> laravel::Result<()> {
    let prefix = format!("date:{date_id}:");
    let rows = PeopleReminder::query()
        .filter(PeopleReminder::person_id.eq(person_id))
        .filter(PeopleReminder::kind.eq("date"))
        .get()
        .await?
        .into_iter()
        .filter(|reminder| reminder.key.starts_with(&prefix))
        .collect();
    supersede_rows(rows).await
}

/// Contact happened, so any open check-in task is done. `except` is the task that logged it.
pub async fn close_contact(person: &Person, except: Option<u64>) -> laravel::Result<()> {
    let rows = PeopleReminder::query()
        .filter(PeopleReminder::person_id.eq(person.id))
        .filter(PeopleReminder::kind.eq("contact"))
        .filter(PeopleReminder::superseded_at.is_null())
        .get()
        .await?;
    for mut reminder in rows {
        let Some(task_id) = reminder.task_id.filter(|id| Some(*id) != except) else {
            continue;
        };
        if let Some(mut task) = Task::find(task_id).await?
            && is_open(&task)
        {
            // Marked first, so the task hook doesn't log this contact a second time.
            update!(reminder {
                superseded_at: Some(Timestamp::now())
            })
            .await?;
            tasks::apply(&mut task, Action::Done).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_read_plainly() {
        let day: Date = "2027-03-01".parse().unwrap();
        assert_eq!(
            date_title("Sam Rivera", "birthday", None, Some(1990), day),
            "Sam Rivera's birthday · turns 37 · 1 Mar"
        );
        assert_eq!(
            date_title("Sam Rivera", "custom", Some("Moved to the city"), None, day),
            "Sam Rivera · Moved to the city · 1 Mar"
        );
        assert_eq!(
            date_title("Sam Rivera", "anniversary", None, Some(2020), day),
            "Sam Rivera's anniversary · 7 years · 1 Mar"
        );
    }
}
