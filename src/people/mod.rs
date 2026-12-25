//! People: the owner's contacts in one list. Channels, addresses, dates that repeat each year,
//! relationships, groups, and how long since the last contact against a chosen cadence.

use laravel::db;
use laravel::model::{create, update};
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;
use laravel::time::{Timestamp, ToSpan};
use serde::Serialize;

use crate::models::{
    ContactEvent, PeopleReminder, Person, PersonChannel, Relationship, RelationshipType, Task, TaskStatus,
};

pub mod reminders;

pub const TRASH_DAYS: i64 = 30;
/// Past this share of the cadence a person is due soon; past all of it, overdue.
pub const SOON_RATIO: f64 = 0.75;
pub const SEARCH_FUZZY_CAP: u64 = 5000;
pub const CADENCE_PRESETS: [i32; 5] = [7, 14, 30, 60, 90];

pub const CHANNEL_KINDS: &[(&str, &str)] = &[
    ("email", "Email"),
    ("phone", "Phone"),
    ("whatsapp", "WhatsApp"),
    ("telegram", "Telegram"),
    ("signal", "Signal"),
    ("url", "Website"),
    ("github", "GitHub"),
    ("linkedin", "LinkedIn"),
    ("x", "X"),
    ("other", "Other"),
];

pub const DATE_KINDS: &[(&str, &str)] = &[
    ("birthday", "Birthday"),
    ("anniversary", "Anniversary"),
    ("memorial", "Memorial"),
    ("custom", "Other"),
];

pub fn channel_kind(kind: &str) -> Option<&'static str> {
    CHANNEL_KINDS
        .iter()
        .find(|(key, _)| *key == kind)
        .map(|(_, label)| *label)
}

pub fn date_kind(kind: &str) -> Option<&'static str> {
    DATE_KINDS.iter().find(|(key, _)| *key == kind).map(|(_, label)| *label)
}

/// Lowercase without accents, so "José" finds "jose".
pub fn fold(text: &str) -> String {
    deunicode::deunicode(text).to_lowercase()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cadence {
    OnTrack,
    Soon,
    Overdue,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CadenceState {
    pub state: Cadence,
    pub every_days: i32,
    /// When the clock started: the last contact, else when the cadence was set.
    pub since: Timestamp,
    /// When the person goes overdue, or went.
    pub due_at: Timestamp,
}

pub fn cadence(person: &Person, now: Timestamp) -> Option<CadenceState> {
    let every = person.contact_every_days.filter(|days| *days > 0)?;
    let since = person
        .last_contact_at
        .or(person.cadence_set_at)
        .unwrap_or(person.created_at);
    let span = i64::from(every) * 86_400;
    let elapsed = (now.as_second() - since.as_second()) as f64;
    let ratio = elapsed / span as f64;
    let state = if ratio > 1.0 {
        Cadence::Overdue
    } else if ratio >= SOON_RATIO {
        Cadence::Soon
    } else {
        Cadence::OnTrack
    };
    Some(CadenceState {
        state,
        every_days: every,
        since,
        due_at: since + (i64::from(every) * 24).hours(),
    })
}

fn leap(year: i16) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// The date in a given year. February 29 falls on the 28th in other years.
pub fn in_year(year: i16, month: i8, day: i8) -> Option<Date> {
    let day = if month == 2 && day == 29 && !leap(year) {
        28
    } else {
        day
    };
    Date::new(year, month, day).ok()
}

/// The next time a yearly date comes round, today included.
pub fn next_occurrence(month: i16, day: i16, today: Date) -> Option<Date> {
    let (month, day) = (i8::try_from(month).ok()?, i8::try_from(day).ok()?);
    let this_year = in_year(today.year(), month, day)?;
    if this_year >= today {
        Some(this_year)
    } else {
        in_year(today.year() + 1, month, day)
    }
}

/// How many years on the next occurrence marks, when the first year is known.
pub fn turns(year: Option<i32>, occurrence: Date) -> Option<i32> {
    year.map(|year| i32::from(occurrence.year()) - year)
        .filter(|years| *years >= 0)
}

pub fn today(zone: &TimeZone) -> Date {
    Timestamp::now().to_zoned_datetime(zone.clone()).date()
}

fn digits(value: &str) -> String {
    value.chars().filter(char::is_ascii_digit).collect()
}

/// A link that opens the channel: wa.me, t.me, mailto and the like. None when the value doesn't fit.
pub fn quick_link(kind: &str, value: &str) -> Option<String> {
    let value = value.trim();
    let handle = value.trim_start_matches('@');
    Some(match kind {
        "whatsapp" if digits(value).len() >= 7 => format!("https://wa.me/{}", digits(value)),
        "telegram" if !handle.is_empty() => format!("https://t.me/{handle}"),
        "signal" if digits(value).len() >= 7 => format!("https://signal.me/#p/+{}", digits(value)),
        "email" if value.contains('@') => format!("mailto:{value}"),
        "phone" if digits(value).len() >= 7 => {
            let plus = if value.starts_with('+') { "+" } else { "" };
            format!("tel:{plus}{}", digits(value))
        }
        "github" if !handle.is_empty() && !handle.contains('/') => format!("https://github.com/{handle}"),
        "url" | "linkedin" | "x" | "other" if value.starts_with("https://") || value.starts_with("http://") => {
            value.to_owned()
        }
        _ => return None,
    })
}

/// Rebuilds the folded text search reads: names, nickname, organization, title and channels.
pub async fn refresh_search(person: &mut Person) -> laravel::Result<()> {
    let channels = PersonChannel::query()
        .filter(PersonChannel::person_id.eq(person.id))
        .get()
        .await?;
    let mut parts: Vec<&str> = vec![person.display_name.as_str()];
    for part in [
        &person.first_name,
        &person.last_name,
        &person.nickname,
        &person.organization,
        &person.job_title,
    ]
    .into_iter()
    .flatten()
    {
        parts.push(part);
    }
    let values: Vec<String> = channels.iter().map(|channel| channel.value.clone()).collect();
    let blob = fold(&format!("{} {}", parts.join(" "), values.join(" ")));
    update!(person { search_blob: blob }).await?;
    Ok(())
}

fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut previous = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let current = row[j + 1];
            row[j + 1] = if ca == *cb {
                previous
            } else {
                1 + previous.min(row[j]).min(row[j + 1])
            };
            previous = current;
        }
    }
    row[b.len()]
}

/// Whether every token is close to some word of the name: one edit for short tokens, two otherwise.
pub fn fuzzy_match(tokens: &[String], name: &str) -> bool {
    let words: Vec<String> = fold(name).split_whitespace().map(str::to_owned).collect();
    tokens.iter().all(|token| {
        let limit = if token.chars().count() <= 4 { 1 } else { 2 };
        words
            .iter()
            .any(|word| word.starts_with(token.as_str()) || levenshtein(token, word) <= limit)
    })
}

fn escape_like(token: &str) -> String {
    token.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

/// People matching every word of the query, exact name starts first, then by latest contact. With
/// few hits a typo-tolerant pass over names fills in.
pub async fn search(query: &str, limit: usize) -> laravel::Result<Vec<Person>> {
    let tokens: Vec<String> = fold(query).split_whitespace().map(str::to_owned).collect();
    let mut builder = Person::query().filter(Person::deleted_at.is_null());
    for token in &tokens {
        builder = builder.filter(Person::search_blob.like(format!("%{}%", escape_like(token))));
    }
    let mut found = builder.get().await?;
    let folded_query = fold(query.trim());
    found.sort_by(|a, b| {
        let prefix = |person: &Person| !fold(&person.display_name).starts_with(&folded_query);
        prefix(a)
            .cmp(&prefix(b))
            .then(b.last_contact_at.cmp(&a.last_contact_at))
            .then(a.display_name.cmp(&b.display_name))
    });
    if found.len() < 5 && !tokens.is_empty() {
        let everyone = Person::query()
            .filter(Person::deleted_at.is_null())
            .limit(SEARCH_FUZZY_CAP)
            .get()
            .await?;
        for person in everyone {
            if found.iter().any(|seen| seen.id == person.id) {
                continue;
            }
            let names = [Some(&person.display_name), person.nickname.as_ref()];
            if names.into_iter().flatten().any(|name| fuzzy_match(&tokens, name)) {
                found.push(person);
            }
        }
    }
    found.truncate(limit);
    Ok(found)
}

/// The newest contact, recomputed from the log so removing an entry moves it back.
pub async fn recompute_last_contact(person: &mut Person) -> laravel::Result<()> {
    let latest = ContactEvent::query()
        .filter(ContactEvent::person_id.eq(person.id))
        .order_by(ContactEvent::occurred_at.desc())
        .first()
        .await?
        .map(|event| event.occurred_at);
    update!(person {
        last_contact_at: latest
    })
    .await?;
    Ok(())
}

/// Logs contact and closes any open check-in task for this person.
pub async fn log_contact(
    person: &mut Person,
    kind: &str,
    occurred_at: Timestamp,
    summary: Option<String>,
    task_id: Option<u64>,
) -> laravel::Result<ContactEvent> {
    let event = create!(ContactEvent {
        person_id: person.id,
        kind: kind.to_owned(),
        occurred_at: occurred_at,
        summary: summary,
        task_id: task_id,
    })
    .await?;
    recompute_last_contact(person).await?;
    reminders::close_contact(person, task_id).await?;
    Ok(event)
}

pub async fn unlog(event: ContactEvent) -> laravel::Result<()> {
    let person_id = event.person_id;
    event.delete().await?;
    if let Some(mut person) = Person::find(person_id).await? {
        recompute_last_contact(&mut person).await?;
    }
    Ok(())
}

/// Called when a task changes status: a check-in task marked done logs contact, and reopening it
/// takes that contact back.
pub async fn on_task_status(task: &Task) -> laravel::Result<()> {
    let Some(reminder) = PeopleReminder::query()
        .filter(PeopleReminder::task_id.eq(task.id))
        .filter(PeopleReminder::kind.eq("contact"))
        .first()
        .await?
    else {
        return Ok(());
    };
    if reminder.superseded_at.is_some() {
        return Ok(());
    }
    let logged = ContactEvent::query()
        .filter(ContactEvent::task_id.eq(task.id))
        .first()
        .await?;
    match (task.status, logged) {
        (TaskStatus::Done, None) => {
            if let Some(mut person) = Person::find(reminder.person_id).await? {
                log_contact(
                    &mut person,
                    "task",
                    Timestamp::now(),
                    Some(task.title.clone()),
                    Some(task.id),
                )
                .await?;
            }
        }
        (TaskStatus::Done, Some(_)) => {}
        (_, Some(event)) => unlog(event).await?,
        (_, None) => {}
    }
    Ok(())
}

/// Moves a person to the trash with their open reminders.
pub async fn trash(person: &mut Person) -> laravel::Result<()> {
    update!(person {
        deleted_at: Some(Timestamp::now())
    })
    .await?;
    reminders::supersede(person.id, None).await
}

pub async fn restore(person: &mut Person) -> laravel::Result<()> {
    update!(person {
        deleted_at: None::<Timestamp>
    })
    .await?;
    Ok(())
}

/// Deletes people trashed more than thirty days ago.
pub async fn purge_trash() -> laravel::Result<u64> {
    let cutoff = Timestamp::now() - (TRASH_DAYS * 24).hours();
    Person::query()
        .filter(Person::deleted_at.is_not_null())
        .filter(Person::deleted_at.lt(cutoff))
        .delete()
        .await
}

/// Records that `to` is `from`'s `kind`, keeping symmetric pairs in one order. False when it is a
/// duplicate or a loop.
pub async fn link(from: u64, to: u64, kind: &RelationshipType) -> laravel::Result<bool> {
    if from == to {
        return Ok(false);
    }
    let (from, to) = if kind.is_symmetric {
        (from.min(to), from.max(to))
    } else {
        (from, to)
    };
    let (from_id, to_id, type_id) = (from as i64, to as i64, kind.id as i64);
    let now = Timestamp::now();
    let written = db::query!(
        "INSERT INTO relationships (from_person_id, to_person_id, relationship_type_id, created_at, updated_at)
         VALUES ({from_id}, {to_id}, {type_id}, {now}, {now})
         ON CONFLICT DO NOTHING"
    )
    .insert()
    .await?
    .rows_affected();
    Ok(written > 0)
}

/// One edge as seen from `person`: the other person and the label that reads from here.
pub struct Edge {
    pub id: u64,
    pub other: u64,
    pub label: String,
}

pub async fn edges(person_id: u64) -> laravel::Result<Vec<Edge>> {
    let types = RelationshipType::query().get().await?;
    let rows = Relationship::query()
        .filter(laravel::db::any([
            Relationship::from_person_id.eq(person_id),
            Relationship::to_person_id.eq(person_id),
        ]))
        .get()
        .await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let kind = types.iter().find(|kind| kind.id == row.relationship_type_id)?;
            // A stored edge reads "to is from's <label>": a Parent edge from Sam to Ana says Ana is
            // Sam's parent, so from Ana's side Sam is her child.
            let (other, label) = if row.from_person_id == person_id {
                (row.to_person_id, kind.label.clone())
            } else {
                (row.from_person_id, kind.inverse_label.clone())
            };
            Some(Edge {
                id: row.id,
                other,
                label,
            })
        })
        .collect())
}

/// The sidebar count: people overdue for contact.
pub async fn badge() -> laravel::Result<u64> {
    let now = Timestamp::now();
    let people = Person::query()
        .filter(Person::deleted_at.is_null())
        .filter(Person::contact_every_days.is_not_null())
        .get()
        .await?;
    Ok(people
        .iter()
        .filter(|person| cadence(person, now).is_some_and(|state| state.state == Cadence::Overdue))
        .count() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> Date {
        text.parse().unwrap()
    }

    #[test]
    fn a_yearly_date_comes_round() {
        assert_eq!(next_occurrence(3, 1, day("2026-12-25")), Some(day("2027-03-01")));
        assert_eq!(next_occurrence(12, 25, day("2026-12-25")), Some(day("2026-12-25")));
        assert_eq!(next_occurrence(2, 29, day("2026-12-25")), Some(day("2027-02-28")));
        assert_eq!(next_occurrence(2, 29, day("2027-12-25")), Some(day("2028-02-29")));
        assert_eq!(turns(Some(1990), day("2027-03-01")), Some(37));
        assert_eq!(turns(None, day("2027-03-01")), None);
    }

    #[test]
    fn channels_open_in_their_apps() {
        assert_eq!(
            quick_link("whatsapp", "+880 1700-000000").as_deref(),
            Some("https://wa.me/8801700000000")
        );
        assert_eq!(
            quick_link("telegram", "@sample").as_deref(),
            Some("https://t.me/sample")
        );
        assert_eq!(
            quick_link("phone", "+1 555 0100 222").as_deref(),
            Some("tel:+15550100222")
        );
        assert_eq!(
            quick_link("email", "a@example.com").as_deref(),
            Some("mailto:a@example.com")
        );
        assert_eq!(quick_link("url", "example.com"), None);
        assert_eq!(
            quick_link("url", "https://example.com").as_deref(),
            Some("https://example.com")
        );
        assert_eq!(quick_link("phone", "123"), None);
    }

    #[test]
    fn search_folds_and_forgives_typos() {
        assert_eq!(fold("José Ñuñez"), "jose nunez");
        assert!(fuzzy_match(&["jon".into()], "John Appleseed"));
        assert!(fuzzy_match(&["aplesed".into()], "John Appleseed"));
        assert!(!fuzzy_match(&["zed".into()], "John Appleseed"));
        assert_eq!(levenshtein("kitten", "sitting"), 3);
    }
}
