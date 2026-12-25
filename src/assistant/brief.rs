//! Briefs: what needs the owner, gathered from Tasks, the Claude limits, Money and People. A
//! morning and an evening brief arrive on weekdays at 10:00 and 17:00 in the owner's timezone,
//! as a push and a message in the Assistant; "Brief me" asks for one now. A model writes a few
//! sentences on top of the facts; without one the facts stand alone.

use laravel::db::Json;
use laravel::model::create;
use laravel::time::tz::TimeZone;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

use crate::expenses;
use crate::llm::{self, Purpose};
use crate::models::{AssistantBrief, AssistantRole, Person, Task, TaskStatus};
use crate::money::format_minor;
use crate::push::{self, Notification};

use super::answer::Reply;
use super::{coach, guard};

pub const MORNING_HOUR: i8 = 10;
pub const EVENING_HOUR: i8 = 17;
/// Tasks listed per line before the rest are counted.
const LISTED: usize = 5;

/// What a brief says, before it is written up.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Facts {
    pub overdue: Vec<String>,
    pub today: Vec<String>,
    pub tomorrow: Vec<String>,
    pub inbox: u64,
    pub done_since: u64,
    pub limits: Vec<String>,
    pub spent_today: i64,
    pub spent_month: i64,
    pub pending_expenses: i64,
    pub people_due: Vec<String>,
    /// Friday evening only: tasks done and money spent this week.
    pub week: Option<(u64, i64)>,
}

impl Facts {
    /// How many things wait on the owner.
    pub fn waiting(&self) -> usize {
        self.overdue.len() + self.inbox as usize + self.pending_expenses.max(0) as usize
    }
}

fn listed(label: &str, titles: &[String]) -> Option<String> {
    if titles.is_empty() {
        return None;
    }
    let shown: Vec<&str> = titles.iter().take(LISTED).map(String::as_str).collect();
    let mut line = format!("{label} ({}): {}", titles.len(), shown.join("; "));
    if titles.len() > LISTED {
        line.push_str(&format!("; and {} more", titles.len() - LISTED));
    }
    Some(line)
}

fn taka(minor: i64) -> String {
    format!("৳{}", format_minor(minor, "BDT"))
}

/// The facts as sections of short lines.
pub fn facts_text(facts: &Facts) -> String {
    let mut sections: Vec<(&str, Vec<String>)> = Vec::new();
    let mut tasks: Vec<String> = [
        listed("Overdue", &facts.overdue),
        listed("Due today", &facts.today),
        listed("Due tomorrow", &facts.tomorrow),
    ]
    .into_iter()
    .flatten()
    .collect();
    if facts.inbox > 0 {
        tasks.push(format!("Waiting for a decision in the inbox: {}", facts.inbox));
    }
    if facts.done_since > 0 {
        tasks.push(format!("Done since the last brief: {}", facts.done_since));
    }
    if tasks.is_empty() {
        tasks.push("Nothing due. The list is clear.".into());
    }
    sections.push(("Tasks", tasks));
    if !facts.limits.is_empty() {
        sections.push(("Claude limits", facts.limits.clone()));
    }
    let mut money = vec![format!(
        "Spent today {}, this month {}",
        taka(facts.spent_today),
        taka(facts.spent_month)
    )];
    if facts.pending_expenses > 0 {
        money.push(format!("Expenses waiting to be logged: {}", facts.pending_expenses));
    }
    sections.push(("Money", money));
    if let Some(line) = listed("Due for a catch-up", &facts.people_due) {
        sections.push(("People", vec![line]));
    }
    if let Some((done, spent)) = facts.week {
        sections.push((
            "This week",
            vec![format!("Tasks done: {done}. Spent: {}.", taka(spent))],
        ));
    }
    sections
        .into_iter()
        .map(|(title, lines)| {
            format!(
                "{title}\n{}",
                lines
                    .iter()
                    .map(|line| format!("- {line}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn local_day_bounds(zone: &TimeZone, offset_days: i64) -> laravel::Result<(Timestamp, Timestamp)> {
    let today = expenses::today(zone);
    let day = today
        .checked_add(offset_days.days())
        .map_err(|error| laravel::Error::msg(error.to_string()))?;
    let start = day
        .at(0, 0, 0, 0)
        .to_zoned_datetime(zone.clone())
        .map_err(|error| laravel::Error::msg(error.to_string()))?
        .timestamp();
    Ok((start, start + 24.hours()))
}

async fn due_between(user_id: u64, from: Option<Timestamp>, to: Timestamp) -> laravel::Result<Vec<String>> {
    let mut query = Task::query()
        .filter(Task::user_id.eq(user_id))
        .filter(Task::status.is_in(TaskStatus::ACTIVE))
        .filter(Task::due_at.lt(to));
    if let Some(from) = from {
        query = query.filter(Task::due_at.ge(from));
    }
    let found = query.order_by(Task::due_at).limit(50).get().await?;
    Ok(found
        .into_iter()
        .map(|task| task.title.chars().take(80).collect())
        .collect())
}

/// Gathers what a brief says. `since` is when the last brief went out.
pub async fn facts(user_id: u64, since: Timestamp, week: bool) -> laravel::Result<Facts> {
    let zone = crate::settings::timezone().await?;
    let now = laravel::now().timestamp();
    let (today_start, today_end) = local_day_bounds(&zone, 0)?;
    let (_, tomorrow_end) = local_day_bounds(&zone, 1)?;
    let overdue = due_between(user_id, None, now).await?;
    let today = due_between(user_id, Some(now.max(today_start)), today_end).await?;
    let tomorrow = due_between(user_id, Some(today_end), tomorrow_end).await?;
    let inbox = Task::query()
        .filter(Task::user_id.eq(user_id))
        .filter(Task::status.is_in(TaskStatus::INBOX))
        .count()
        .await?;
    let done_since = Task::query()
        .filter(Task::user_id.eq(user_id))
        .filter(Task::status.eq(TaskStatus::Done))
        .filter(Task::completed_at.ge(since))
        .count()
        .await?;
    let limits = match coach::read().await? {
        Some(windows) => windows
            .iter()
            .map(|(window, forecast)| coach::line(window, forecast, now))
            .collect(),
        None => Vec::new(),
    };
    let summary = expenses::stats::summary(expenses::today(&zone)).await?;
    let people = Person::query()
        .filter(Person::deleted_at.is_null())
        .filter(Person::contact_every_days.is_not_null())
        .get()
        .await?;
    let people_due = people
        .iter()
        .filter(|person| {
            crate::people::cadence(person, now).is_some_and(|state| state.state == crate::people::Cadence::Overdue)
        })
        .map(|person| person.display_name.clone())
        .collect();
    let week = if week {
        let week_start = now - 7.days();
        let done = Task::query()
            .filter(Task::user_id.eq(user_id))
            .filter(Task::status.eq(TaskStatus::Done))
            .filter(Task::completed_at.ge(week_start))
            .count()
            .await?;
        let start = expenses::today(&zone)
            .checked_sub(6.days())
            .map_err(|error| laravel::Error::msg(error.to_string()))?;
        let spent = expenses::stats::spent_between(start, expenses::today(&zone)).await?;
        Some((done, spent))
    } else {
        None
    };
    Ok(Facts {
        overdue,
        today,
        tomorrow,
        inbox,
        done_since,
        limits,
        spent_today: summary["today"].as_i64().unwrap_or(0),
        spent_month: summary["month"].as_i64().unwrap_or(0),
        pending_expenses: summary["pending"].as_i64().unwrap_or(0),
        people_due,
        week,
    })
}

const PROMPT: &str = "You brief one person on their day from the facts below. Write at most four short, plain sentences: what needs them first, then anything worth a heads-up. No lists, headings or markdown. Do not repeat every fact; the facts are shown under your sentences.";

/// The brief's text: a few sentences from a model, then the facts.
pub async fn write(kind: &str, facts: &Facts) -> laravel::Result<(String, Option<(String, String)>)> {
    let listing = facts_text(facts);
    if guard::check(&listing).is_some() {
        return Ok((listing, None));
    }
    let asked = llm::ask(Purpose::AssistantBrief)
        .system(format!("{PROMPT}\n\nThis is the {kind} brief."))
        .user(listing.clone())
        .send()
        .await;
    Ok(match asked {
        Ok(answer) if !answer.text.trim().is_empty() => (
            format!("{}\n\n{listing}", answer.text.trim()),
            Some((answer.provider, answer.model)),
        ),
        _ => (listing, None),
    })
}

async fn last_brief_at(user_id: u64) -> laravel::Result<Timestamp> {
    let last = AssistantBrief::query()
        .filter(AssistantBrief::user_id.eq(user_id))
        .order_by(AssistantBrief::id.desc())
        .first()
        .await?;
    Ok(last
        .map(|brief| brief.created_at)
        .unwrap_or_else(|| laravel::now().timestamp() - 12.hours()))
}

/// "Brief me": a brief as a chat reply, with no push.
pub async fn now(user_id: u64) -> laravel::Result<Reply> {
    let facts = facts(user_id, last_brief_at(user_id).await?, false).await?;
    let (body, source) = write("on-demand", &facts).await?;
    let mut reply = Reply::new("brief", body).payload(json!({ "kind": "now", "waiting": facts.waiting() }));
    if let Some((provider, model)) = source {
        reply.provider = Some(provider);
        reply.model = Some(model);
    }
    Ok(reply)
}

/// Which brief is due at a local weekday and hour, if any.
pub fn due_kind(weekday: i8, hour: i8) -> Option<&'static str> {
    if !(1..=5).contains(&weekday) {
        return None;
    }
    match hour {
        MORNING_HOUR => Some("morning"),
        EVENING_HOUR => Some("evening"),
        _ => None,
    }
}

/// Sends the brief due this hour, once per kind and day. Runs hourly.
pub async fn tick() -> laravel::Result<Option<AssistantBrief>> {
    let zone = crate::settings::timezone().await?;
    let local = laravel::now().timestamp().to_zoned_datetime(zone.clone());
    let Some(kind) = due_kind(local.weekday().to_monday_one_offset(), local.hour()) else {
        return Ok(None);
    };
    send(kind).await
}

/// Builds, stores and pushes a brief of `kind` for today.
pub async fn send(kind: &str) -> laravel::Result<Option<AssistantBrief>> {
    if !crate::settings::get_bool("assistant.briefs").await? {
        return Ok(None);
    }
    let Some(owner) = crate::internet::alerts::owner().await? else {
        return Ok(None);
    };
    let zone = crate::settings::timezone().await?;
    let local = laravel::now().timestamp().to_zoned_datetime(zone.clone());
    let day = local.date();
    let exists = AssistantBrief::query()
        .filter(AssistantBrief::user_id.eq(owner.id))
        .filter(AssistantBrief::kind.eq(kind))
        .filter(AssistantBrief::day.eq(day))
        .count()
        .await?;
    if exists > 0 {
        return Ok(None);
    }
    let week = kind == "evening" && local.weekday().to_monday_one_offset() == 5;
    let facts = facts(owner.id, last_brief_at(owner.id).await?, week).await?;
    let (body, source) = write(kind, &facts).await?;
    let mut session = super::active(owner.id).await?;
    let mut reply = Reply::new("brief", body.clone()).payload(json!({ "kind": kind, "waiting": facts.waiting() }));
    if let Some((provider, model)) = source {
        reply.provider = Some(provider);
        reply.model = Some(model);
    }
    let message = super::post(
        &mut session,
        AssistantRole::Assistant,
        &body,
        super::Channel::Web,
        Some(&reply),
    )
    .await?;
    let data: Value = json!({ "waiting": facts.waiting(), "overdue": facts.overdue.len(), "inbox": facts.inbox });
    let brief = create!(AssistantBrief {
        user_id: owner.id,
        kind: kind,
        day: day,
        body: body.clone(),
        data: Some(Json(data)),
        message_id: Some(message.id as i64),
        delivered_at: Some(laravel::now().timestamp()),
        seen_at: None::<Timestamp>,
    })
    .await?;
    let mut title = if kind == "morning" {
        "Morning brief".to_owned()
    } else {
        "Evening brief".to_owned()
    };
    if facts.waiting() > 0 {
        title.push_str(&format!(" · {} waiting on you", facts.waiting()));
    }
    let first = body.lines().next().unwrap_or_default();
    let notification = Notification::new(
        title,
        super::context::cut(first, 180),
        format!("/assistant?brief={}", brief.id),
    )
    .tag("assistant-brief", kind);
    push::notify(owner.id, &notification).await;
    Ok(Some(brief))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn briefs_come_on_weekday_mornings_and_evenings() {
        assert_eq!(due_kind(1, 10), Some("morning"));
        assert_eq!(due_kind(5, 17), Some("evening"));
        assert_eq!(due_kind(6, 10), None);
        assert_eq!(due_kind(3, 11), None);
    }

    #[test]
    fn facts_read_as_short_sections() {
        let facts = Facts {
            overdue: vec!["Pay rent".into()],
            today: (1..=7).map(|n| format!("Task {n}")).collect(),
            inbox: 2,
            spent_today: 45_000,
            spent_month: 1_200_000,
            people_due: vec!["Maya".into()],
            ..Facts::default()
        };
        let text = facts_text(&facts);
        assert!(text.starts_with(
            "Tasks\n- Overdue (1): Pay rent\n- Due today (7): Task 1; Task 2; Task 3; Task 4; Task 5; and 2 more"
        ));
        assert!(text.contains("- Waiting for a decision in the inbox: 2"));
        assert!(text.contains("Money\n- Spent today ৳450.00, this month ৳12,000.00"));
        assert!(text.contains("People\n- Due for a catch-up (1): Maya"));
        assert_eq!(facts.waiting(), 3);
    }
}
