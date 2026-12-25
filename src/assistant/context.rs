//! What a model reads before it answers: the recent turns, the notes that match, open tasks,
//! the people named, and spending when the turn is about money. Every line passes the code and
//! secret guard first, and is cut short, so no record floods the call.

use laravel::time::Timestamp;
use laravel::time::tz::TimeZone;

use crate::expenses;
use crate::models::{
    AssistantMessage, AssistantRole, AssistantStatus, Expense, ExpenseCategory, Person, Task, TaskStatus,
};
use crate::money::format_minor;
use crate::notes::search;

use super::cite::Source;
use super::guard;
use super::intent::Intent;

pub const HISTORY_TURNS: u64 = 8;
pub const HISTORY_CHARS: usize = 1500;
pub const NOTES: u64 = 6;
pub const NOTE_CHARS: usize = 600;
pub const TASKS: u64 = 15;
pub const PEOPLE: usize = 6;
pub const EXPENSES: u64 = 10;

/// The context for one turn and the records the reply may cite.
#[derive(Debug, Default)]
pub struct Context {
    pub text: String,
    pub sources: Vec<Source>,
}

impl Context {
    fn section(&mut self, title: &str, lines: Vec<String>) {
        let lines: Vec<String> = lines.into_iter().filter(|line| guard::check(line).is_none()).collect();
        if lines.is_empty() {
            return;
        }
        self.text.push_str(&format!("## {title}\n"));
        for line in lines {
            self.text.push_str(&line);
            self.text.push('\n');
        }
        self.text.push('\n');
    }

    fn cite(&mut self, source: Source) -> String {
        let marker = source.marker();
        if !self.sources.contains(&source) {
            self.sources.push(source);
        }
        marker
    }
}

pub fn cut(text: &str, max: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        return flat;
    }
    let mut out: String = flat.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn when(at: Timestamp, zone: &TimeZone) -> String {
    at.to_zoned_datetime(zone.clone())
        .strftime("%a %-d %b %H:%M")
        .to_string()
}

/// Builds the context for a turn in `session_id`, answering `question` with `intent`.
pub async fn build(session_id: u64, before: u64, question: &str, intent: Intent) -> laravel::Result<Context> {
    let zone = crate::settings::timezone().await?;
    let mut context = Context::default();
    let now = laravel::now().timestamp();
    context.text.push_str(&format!(
        "Now: {} ({}).\n\n",
        now.to_zoned_datetime(zone.clone()).strftime("%A %-d %B %Y, %H:%M"),
        zone.iana_name().unwrap_or("UTC")
    ));

    history(&mut context, session_id, before).await?;
    if matches!(intent, Intent::Notes | Intent::General | Intent::People) {
        notes(&mut context, question).await?;
    }
    tasks(&mut context, &zone).await?;
    if intent == Intent::People {
        people(&mut context, question).await?;
    }
    if intent == Intent::Spend {
        spending(&mut context, &zone).await?;
    }
    Ok(context)
}

async fn history(context: &mut Context, session_id: u64, before: u64) -> laravel::Result<()> {
    let mut turns = AssistantMessage::query()
        .filter(AssistantMessage::session_id.eq(session_id))
        .filter(AssistantMessage::id.lt(before))
        .filter(AssistantMessage::status.eq(AssistantStatus::Done))
        .filter(AssistantMessage::mode.ne("error"))
        .order_by(AssistantMessage::id.desc())
        .limit(HISTORY_TURNS + 1)
        .get()
        .await?;
    // The newest owner turn is the question itself...
    if turns.first().is_some_and(|turn| turn.role == AssistantRole::Owner) {
        turns.remove(0);
    }
    turns.truncate(HISTORY_TURNS as usize);
    turns.reverse();
    let lines = turns
        .iter()
        .map(|turn| {
            let who = match turn.role {
                AssistantRole::Owner => "Owner",
                AssistantRole::Assistant => "Assistant",
            };
            format!("{who}: {}", cut(&turn.body, HISTORY_CHARS))
        })
        .collect();
    context.section("Earlier in this conversation", lines);
    Ok(())
}

async fn notes(context: &mut Context, question: &str) -> laravel::Result<()> {
    let found = search::notes(question, None, NOTES).await?;
    let mut lines = Vec::new();
    for note in found {
        let title = note
            .ai_title
            .clone()
            .or_else(|| note.title.clone())
            .unwrap_or_else(|| format!("Note {}", note.id));
        let body = [
            note.ai_summary.as_deref(),
            note.user_notes.as_deref(),
            note.raw_text.as_deref(),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
        let line = format!("{title}: {}", cut(&body, NOTE_CHARS));
        if guard::check(&line).is_some() {
            continue;
        }
        let marker = context.cite(Source::new("note", note.id, title));
        lines.push(format!("{marker} {line}"));
    }
    context.section("Notes that may answer it", lines);
    Ok(())
}

async fn tasks(context: &mut Context, zone: &TimeZone) -> laravel::Result<()> {
    let open = Task::query()
        .filter(Task::status.is_in(TaskStatus::ACTIVE))
        .order_by(Task::due_at)
        .order_by(Task::priority)
        .limit(TASKS)
        .get()
        .await?;
    let mut lines = Vec::new();
    for task in open {
        let due = task
            .due_at
            .map(|at| format!(", due {}", when(at, zone)))
            .unwrap_or_default();
        let line = format!("{} ({}{due})", cut(&task.title, 160), task.priority.label());
        if guard::check(&line).is_some() {
            continue;
        }
        let marker = context.cite(Source::new("task", task.id, task.title.clone()));
        lines.push(format!("{marker} {line}"));
    }
    context.section("Open tasks", lines);
    Ok(())
}

async fn people(context: &mut Context, question: &str) -> laravel::Result<()> {
    let mut found = crate::people::search(question, PEOPLE).await.unwrap_or_default();
    if found.is_empty() {
        found = Person::query()
            .filter(Person::deleted_at.is_null())
            .filter(Person::contact_every_days.is_not_null())
            .order_by(Person::last_contact_at)
            .limit(PEOPLE as u64)
            .get()
            .await?;
    }
    let now = laravel::now().timestamp();
    let mut lines = Vec::new();
    for person in found {
        let mut line = person.display_name.clone();
        if let Some(org) = person.organization.as_deref().filter(|org| !org.is_empty()) {
            line.push_str(&format!(", {org}"));
        }
        if let Some(state) = crate::people::cadence(&person, now) {
            let label = match state.state {
                crate::people::Cadence::OnTrack => "in touch",
                crate::people::Cadence::Soon => "due for a catch-up soon",
                crate::people::Cadence::Overdue => "overdue for a catch-up",
            };
            line.push_str(&format!(", {label} (every {} days)", state.every_days));
        }
        if let Some(bio) = person.bio.as_deref().filter(|bio| !bio.is_empty()) {
            line.push_str(&format!(": {}", cut(bio, 300)));
        }
        let marker = context.cite(Source::new("person", person.id, person.display_name.clone()));
        lines.push(format!("{marker} {line}"));
    }
    context.section("People", lines);
    Ok(())
}

async fn spending(context: &mut Context, zone: &TimeZone) -> laravel::Result<()> {
    let today = expenses::today(zone);
    let summary = expenses::stats::summary(today).await?;
    let taka = |key: &str| format!("৳{}", format_minor(summary[key].as_i64().unwrap_or(0), "BDT"));
    let mut lines = vec![
        format!("Spent this month: {}", taka("month")),
        format!("Same point last month: {}", taka("previous")),
        format!("Spent today: {}", taka("today")),
        format!("Waiting to be logged: {}", summary["pending"].as_i64().unwrap_or(0)),
    ];
    for line in expenses::stats::budgets(today).await? {
        let budget = line.category.monthly_budget_minor.unwrap_or(0);
        lines.push(format!(
            "Budget {}: ৳{} of ৳{}",
            line.category.name,
            format_minor(line.spent, "BDT"),
            format_minor(budget, "BDT")
        ));
    }
    context.section("Money", lines);

    let recent = Expense::query()
        .filter(Expense::status.eq("logged"))
        .order_by(Expense::spent_on.desc())
        .order_by(Expense::id.desc())
        .limit(EXPENSES)
        .get()
        .await?;
    let categories = ExpenseCategory::query().get().await?;
    let mut lines = Vec::new();
    for expense in recent {
        let category = expense
            .category_id
            .and_then(|id| categories.iter().find(|category| category.id == id))
            .map(|category| category.name.clone())
            .unwrap_or_else(|| "Uncategorised".into());
        let what = expense
            .merchant
            .clone()
            .or_else(|| expense.note.clone())
            .unwrap_or_else(|| "Expense".into());
        let amount = format!(
            "{} {}",
            expense.currency,
            format_minor(expense.amount_minor, &expense.currency)
        );
        let title = format!("{what}, {amount}");
        let marker = context.cite(Source::new("expense", expense.id, title.clone()));
        lines.push(format!("{marker} {} {title} ({category})", expense.spent_on));
    }
    context.section("Recent expenses", lines);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::cut;

    #[test]
    fn cuts_collapse_space_and_mark_the_end() {
        assert_eq!(cut("a  b\n c", 10), "a b c");
        assert_eq!(cut("abcdefghij", 5), "abcd…");
    }
}
