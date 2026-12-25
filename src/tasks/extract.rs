//! Tasks found in free text: meeting transcripts, "remember to" notes, a note's text. A model
//! proposes tasks for the owner to approve, or asks one short question first. Text is masked by
//! the gateway before it leaves.

use laravel::model::{create, update};
use laravel::queue::{Queueable, job};
use laravel::time::Timestamp;
use laravel::time::tz::TimeZone;
use serde::Deserialize;

use crate::llm::{self, LlmError, Purpose};
use crate::models::{Priority, Task, TaskSource, TaskStatus};

pub const MAX_SOURCE_CHARS: usize = 80_000;
pub const MAX_QUESTION_CHARS: usize = 160;
/// After this many questions the model must decide.
pub const MAX_ROUNDS: i16 = 3;
const TITLE_CHARS: usize = 120;

/// Strips WebVTT and SRT scaffolding so a transcript reads as "Speaker: words" lines.
pub fn preclean(text: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut in_note = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.eq_ignore_ascii_case("WEBVTT") || line.starts_with("WEBVTT ") {
            continue;
        }
        if line.starts_with("NOTE") {
            in_note = true;
            continue;
        }
        if in_note {
            if line.is_empty() {
                in_note = false;
            }
            continue;
        }
        if line.contains("-->") || (!line.is_empty() && line.chars().all(|c| c.is_ascii_digit())) {
            continue;
        }
        match speaker(line) {
            Some((who, words)) => {
                // Cues are split by blank lines; the same speaker carries on across them.
                let prefix = format!("{who}: ");
                let last = lines.iter().rposition(|l| !l.is_empty());
                match last {
                    Some(at) if lines[at].starts_with(&prefix) => {
                        lines.truncate(at + 1);
                        lines[at].push(' ');
                        lines[at].push_str(&words);
                    }
                    _ => lines.push(format!("{prefix}{words}")),
                }
            }
            None => lines.push(line.to_owned()),
        }
    }
    let joined = lines.join("\n");
    let mut out = String::with_capacity(joined.len());
    let mut blanks = 0;
    for ch in joined.chars() {
        if ch == '\n' {
            blanks += 1;
            if blanks > 2 {
                continue;
            }
        } else {
            blanks = 0;
        }
        out.push(ch);
    }
    out.trim().to_owned()
}

/// `<v Ana>Words</v>` as ("Ana", "Words").
fn speaker(line: &str) -> Option<(String, String)> {
    let rest = line.strip_prefix("<v ")?;
    let (who, words) = rest.split_once('>')?;
    let words = words.trim_end_matches("</v>").trim();
    Some((who.trim().to_owned(), words.to_owned()))
}

#[derive(Debug, Deserialize)]
struct Output {
    clarification: Option<String>,
    tasks: Option<Vec<Item>>,
}

#[derive(Debug, Deserialize)]
struct Item {
    title: Option<String>,
    notes: Option<String>,
    due_at: Option<String>,
    priority: Option<String>,
    confidence: Option<f64>,
}

/// A task as the model proposed it, checked.
#[derive(Debug, Clone, PartialEq)]
pub struct Proposal {
    pub title: String,
    pub notes: Option<String>,
    pub due_at: Option<Timestamp>,
    pub priority: Priority,
    pub confidence: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Reading {
    Tasks(Vec<Proposal>),
    Question(String),
}

fn priority(text: Option<&str>) -> Priority {
    match text.map(|p| p.trim().to_lowercase()).as_deref() {
        Some("p0") => Priority::P0,
        Some("p1") => Priority::P1,
        Some("p3") => Priority::P3,
        _ => Priority::P2,
    }
}

/// An ISO date and time. Without an offset it is read in the owner's zone. Past times are
/// dropped: the model never invents a due date, and an old one is no use.
fn due(text: Option<&str>, zone: &TimeZone, now: Timestamp) -> Option<Timestamp> {
    let text = text?.trim();
    if text.is_empty() {
        return None;
    }
    let at = text.parse::<Timestamp>().ok().or_else(|| {
        // A bare date means the morning of that day, not midnight.
        let civil = if text.len() == 10 {
            text.parse::<laravel::time::civil::Date>()
                .ok()
                .map(|d| d.at(9, 0, 0, 0))?
        } else {
            text.parse::<laravel::time::civil::DateTime>().ok()?
        };
        civil.to_zoned_datetime(zone.clone()).ok().map(|z| z.timestamp())
    })?;
    (at > now).then_some(at)
}

fn clip(text: &str, chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= chars {
        return trimmed.to_owned();
    }
    let mut out: String = trimmed.chars().take(chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Checks the model's answer. A question wins only when it lists no tasks.
pub fn read(answer: &str, zone: &TimeZone, now: Timestamp) -> Result<Reading, LlmError> {
    let output: Output =
        llm::parse_json(answer).ok_or_else(|| LlmError("The model's answer wasn't the JSON asked for.".into()))?;
    let tasks: Vec<Proposal> = output
        .tasks
        .unwrap_or_default()
        .into_iter()
        .filter_map(|item| {
            let title = item.title.as_deref().map(str::trim).filter(|t| !t.is_empty())?;
            Some(Proposal {
                title: clip(title, TITLE_CHARS),
                notes: item
                    .notes
                    .as_deref()
                    .map(str::trim)
                    .filter(|n| !n.is_empty())
                    .map(|n| clip(n, 2000)),
                due_at: due(item.due_at.as_deref(), zone, now),
                priority: priority(item.priority.as_deref()),
                confidence: item.confidence.unwrap_or(0.5).clamp(0.0, 1.0),
            })
        })
        .collect();
    if tasks.is_empty()
        && let Some(question) = output.clarification.as_deref().map(str::trim).filter(|q| !q.is_empty())
    {
        return Ok(Reading::Question(clip(question, MAX_QUESTION_CHARS)));
    }
    Ok(Reading::Tasks(tasks))
}

fn system(now: Timestamp, zone: &TimeZone, may_ask: bool) -> String {
    let local = now.to_zoned_datetime(zone.clone());
    let ask = if may_ask {
        "If the text is too unclear to act on, you may instead answer {\"clarification\": \"one short question\"} \
         of at most 160 characters. Prefer proposing tasks over asking."
    } else {
        "Do not ask a question: decide from what you have."
    };
    format!(
        "You find tasks for one person in a piece of text. Reply with one JSON object and nothing else: \
         {{\"tasks\": [{{\"title\": \"...\", \"notes\": \"...\", \"due_at\": \"ISO 8601 with offset or null\", \
         \"priority\": \"p0|p1|p2|p3\", \"confidence\": 0.0}}]}}. {ask}\n\
         Rules: only real things to do, not information. Titles start with a verb, at most 120 characters. \
         Never invent a date: due_at is null unless the text gives or clearly implies one, and relative dates \
         count from now, {now} ({zone}). Priority: p0 urgent or today, p1 a hard deadline within 48 hours or \
         said to be important, p2 normal, p3 nice to have. In a meeting, the reader's own commitments come \
         first; another speaker's commitments are p3 with their name in square brackets at the start of the \
         title. Confidence is honest: 0.9 or more only when the task and its date are both unambiguous. \
         Informational text gives {{\"tasks\": []}}.",
        now = local.strftime("%Y-%m-%dT%H:%M:%S%:z"),
        zone = zone.iana_name().unwrap_or("UTC"),
    )
}

async fn ask(text: &str, may_ask: bool) -> Result<Reading, LlmError> {
    let zone = crate::settings::timezone()
        .await
        .map_err(|error| LlmError(error.to_string()))?;
    let now = Timestamp::now();
    let source: String = preclean(text).chars().take(MAX_SOURCE_CHARS).collect();
    let answer = llm::ask(Purpose::TaskExtract)
        .system(system(now, &zone, may_ask))
        .user(source)
        .json()
        .send()
        .await?;
    read(&answer.text, &zone, now)
}

async fn propose(
    user_id: u64,
    proposals: Vec<Proposal>,
    source: TaskSource,
    source_id: Option<i64>,
) -> laravel::Result<Vec<Task>> {
    let mut made = Vec::new();
    for proposal in proposals {
        let task = create!(Task {
            user_id: user_id,
            title: proposal.title,
            notes: proposal.notes,
            due_at: proposal.due_at,
            priority: proposal.priority,
            status: TaskStatus::Proposed,
            source_type: source,
            source_id: source_id,
            overdue_nags: 0,
            clarify_rounds: 0_i16,
            confidence: Some(proposal.confidence),
        })
        .await?;
        made.push(task);
    }
    Ok(made)
}

/// What one reading left in the inbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Proposed(usize),
    Asked,
    Nothing,
    Failed(String),
}

/// Reads `text` and leaves proposed tasks, or one question, in the inbox.
pub async fn extract(user_id: u64, text: &str, source: TaskSource, source_id: Option<i64>) -> laravel::Result<Outcome> {
    match ask(text, true).await {
        Ok(Reading::Tasks(proposals)) if proposals.is_empty() => Ok(Outcome::Nothing),
        Ok(Reading::Tasks(proposals)) => Ok(Outcome::Proposed(
            propose(user_id, proposals, source, source_id).await?.len(),
        )),
        Ok(Reading::Question(question)) => {
            create!(Task {
                user_id: user_id,
                title: "Tasks to confirm".to_owned(),
                due_at: None::<Timestamp>,
                priority: Priority::P2,
                status: TaskStatus::NeedsClarification,
                source_type: source,
                source_id: source_id,
                overdue_nags: 0,
                question: Some(question),
                source_text: Some(text.chars().take(MAX_SOURCE_CHARS).collect::<String>()),
                clarify_rounds: 1_i16,
            })
            .await?;
            Ok(Outcome::Asked)
        }
        Err(error) => Ok(Outcome::Failed(error.0)),
    }
}

/// Answers the model's question on a placeholder task and reads the text again.
pub async fn clarify(mut task: Task, answer: &str) -> laravel::Result<Outcome> {
    if task.status != TaskStatus::NeedsClarification {
        return Ok(Outcome::Nothing);
    }
    let history = format!(
        "{}\n\nQuestion: {}\nAnswer: {}",
        task.source_text.clone().unwrap_or_default(),
        task.question.clone().unwrap_or_default(),
        answer.trim()
    );
    let may_ask = task.clarify_rounds < MAX_ROUNDS;
    match ask(&history, may_ask).await {
        Ok(Reading::Question(question)) => {
            let rounds = task.clarify_rounds + 1;
            update!(task {
                question: Some(question),
                source_text: Some(history),
                clarify_rounds: rounds
            })
            .await?;
            Ok(Outcome::Asked)
        }
        Ok(Reading::Tasks(proposals)) => {
            let mut proposals = proposals.into_iter();
            let Some(first) = proposals.next() else {
                update!(task {
                    status: TaskStatus::Discarded,
                    question: None::<String>
                })
                .await?;
                return Ok(Outcome::Nothing);
            };
            update!(task {
                title: first.title,
                notes: first.notes,
                due_at: first.due_at,
                priority: first.priority,
                confidence: Some(first.confidence),
                status: TaskStatus::Proposed,
                question: None::<String>,
            })
            .await?;
            let rest = propose(task.user_id, proposals.collect(), task.source_type, task.source_id).await?;
            Ok(Outcome::Proposed(rest.len() + 1))
        }
        Err(error) => Ok(Outcome::Failed(error.0)),
    }
}

/// Sends a push when a background reading finishes, so the owner knows to look.
async fn tell(user_id: u64, outcome: &Outcome) {
    let (title, body) = match outcome {
        Outcome::Proposed(1) => (
            "1 task to approve".to_owned(),
            "Open Tasks to approve or discard it.".to_owned(),
        ),
        Outcome::Proposed(n) => (
            format!("{n} tasks to approve"),
            "Open Tasks to approve or discard them.".to_owned(),
        ),
        Outcome::Asked => (
            "A question about your tasks".to_owned(),
            "Answer it in Tasks.".to_owned(),
        ),
        Outcome::Nothing => return,
        Outcome::Failed(reason) => ("Couldn't find tasks".to_owned(), reason.clone()),
    };
    let notification = crate::push::Notification::new(title, body, "/tasks");
    crate::push::notify(user_id, &notification).await;
}

#[derive(Queueable)]
pub struct ExtractTasks {
    pub user_id: u64,
    pub text: String,
    pub source: TaskSource,
    pub source_id: Option<i64>,
}

#[job(tries = 1, timeout = 5.minutes())]
impl ExtractTasks {
    async fn handle(self) -> laravel::Result<()> {
        let outcome = extract(self.user_id, &self.text, self.source, self.source_id).await?;
        tell(self.user_id, &outcome).await;
        Ok(())
    }
}

#[derive(Queueable)]
pub struct ClarifyTask {
    pub task_id: u64,
    pub answer: String,
}

#[job(tries = 1, timeout = 5.minutes())]
impl ClarifyTask {
    async fn handle(self) -> laravel::Result<()> {
        let Some(task) = Task::find(self.task_id).await? else {
            return Ok(());
        };
        let user_id = task.user_id;
        let outcome = clarify(task, &self.answer).await?;
        tell(user_id, &outcome).await;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zone() -> TimeZone {
        TimeZone::get("Asia/Dhaka").unwrap()
    }

    #[test]
    fn transcripts_lose_their_scaffolding() {
        let vtt = "WEBVTT\n\nNOTE written by a tool\nignore me\n\n1\n00:00:01.000 --> 00:00:03.000\n<v Ana>I will send the deck</v>\n\n2\n00:00:03.000 --> 00:00:05.000\n<v Ana>by Friday.</v>\n\n3\n00:00:05.000 --> 00:00:06.000\n<v Sam>Thanks.</v>";
        let clean = preclean(vtt);
        assert!(clean.contains("Ana: I will send the deck by Friday."), "{clean}");
        assert!(clean.contains("Sam: Thanks."));
        assert!(!clean.contains("-->"));
        assert!(!clean.contains("ignore me"));
        assert!(!clean.contains("WEBVTT"));
    }

    #[test]
    fn answers_are_checked() {
        let now: Timestamp = "2026-12-25T06:00:00Z".parse().unwrap();
        let answer = r#"{"tasks": [
            {"title": "  Send the deck  ", "due_at": "2026-12-26T17:00:00+06:00", "priority": "P1", "confidence": 1.4},
            {"title": "", "priority": "p0"},
            {"title": "Book the room", "due_at": "2020-01-01T00:00:00Z"},
            {"title": "Call the bank", "due_at": "2026-12-27"}
        ]}"#;
        let Reading::Tasks(tasks) = read(answer, &zone(), now).unwrap() else {
            panic!("tasks")
        };
        assert_eq!(tasks.len(), 3);
        assert_eq!(tasks[0].title, "Send the deck");
        assert_eq!(tasks[0].priority, Priority::P1);
        assert_eq!(tasks[0].confidence, 1.0);
        assert!(tasks[0].due_at.is_some());
        assert_eq!(tasks[1].due_at, None, "a past date is dropped");
        assert_eq!(tasks[1].priority, Priority::P2);
        assert_eq!(
            tasks[2].due_at,
            Some("2026-12-27T03:00:00Z".parse().unwrap()),
            "a bare date is 09:00 local"
        );
    }

    #[test]
    fn a_question_counts_only_without_tasks() {
        let now = Timestamp::now();
        let long = "x".repeat(400);
        let answer = format!(r#"{{"clarification": "{long}"}}"#);
        let Reading::Question(q) = read(&answer, &zone(), now).unwrap() else {
            panic!("question")
        };
        assert_eq!(q.chars().count(), MAX_QUESTION_CHARS);
        let both = r#"{"clarification": "Which Friday?", "tasks": [{"title": "Send it"}]}"#;
        assert!(matches!(read(both, &zone(), now).unwrap(), Reading::Tasks(t) if t.len() == 1));
        assert!(read("not json", &zone(), now).is_err());
    }
}
