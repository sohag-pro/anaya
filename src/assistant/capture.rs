//! Capture: a statement such as "remind me to renew the passport" or "spent 450 on lunch" becomes
//! a proposal card. Nothing is saved until the owner confirms; they may switch where it goes, or
//! cancel. A typed spend is read without a model; anything else asks one for a title and a due
//! time, and falls back to the words as typed.

use laravel::db::Json;
use laravel::model::update;
use laravel::time::Timestamp;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::expenses;
use crate::llm::{self, Purpose};
use crate::models::{AssistantMessage, Priority, TaskSource};
use crate::money::{self, format_minor};
use crate::tasks;

use super::answer::Reply;

/// Where a capture lands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Destination {
    Task,
    Note,
    Expense,
}

impl Destination {
    pub fn key(self) -> &'static str {
        match self {
            Destination::Task => "task",
            Destination::Note => "note",
            Destination::Expense => "expense",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        Some(match key {
            "task" => Destination::Task,
            "note" => Destination::Note,
            "expense" => Destination::Expense,
            _ => return None,
        })
    }

    /// Where Switch moves a capture.
    pub fn next(self) -> Self {
        match self {
            Destination::Task => Destination::Note,
            Destination::Note | Destination::Expense => Destination::Task,
        }
    }

    fn module(self) -> &'static str {
        match self {
            Destination::Task => "Tasks",
            Destination::Note => "Notes",
            Destination::Expense => "Money",
        }
    }
}

/// The capture a card proposes, kept in the reply's payload.
#[derive(Debug, Clone, PartialEq)]
pub struct Proposal {
    pub destination: Destination,
    pub title: String,
    pub text: String,
    pub due_at: Option<Timestamp>,
    pub priority: Priority,
    pub amount_minor: Option<i64>,
    pub currency: String,
}

impl Proposal {
    pub fn payload(&self, state: &str) -> Value {
        json!({
            "state": state,
            "destination": self.destination.key(),
            "title": self.title,
            "text": self.text,
            "dueAt": self.due_at,
            "priority": self.priority,
            "amountMinor": self.amount_minor,
            "currency": self.currency,
        })
    }

    pub fn from_payload(payload: &Value) -> Option<Self> {
        Some(Self {
            destination: Destination::parse(payload["destination"].as_str()?)?,
            title: payload["title"].as_str()?.to_owned(),
            text: payload["text"].as_str().unwrap_or_default().to_owned(),
            due_at: payload["dueAt"].as_str().and_then(|at| at.parse().ok()),
            priority: serde_json::from_value(payload["priority"].clone()).unwrap_or(Priority::P2),
            amount_minor: payload["amountMinor"].as_i64(),
            currency: payload["currency"].as_str().unwrap_or("BDT").to_owned(),
        })
    }

    /// The question on the card.
    pub fn question(&self) -> String {
        match self.destination {
            Destination::Task => format!("Add to Tasks: {}?", self.title),
            Destination::Note => format!("Save to Notes: {}?", self.title),
            Destination::Expense => format!("Log in Money: {}?", self.expense_line()),
        }
    }

    fn expense_line(&self) -> String {
        let amount = self.amount_minor.unwrap_or(0);
        let money = if self.currency == "BDT" {
            format!("৳{}", format_minor(amount, "BDT"))
        } else {
            format!("{} {}", self.currency, format_minor(amount, &self.currency))
        };
        format!("{money} {}", self.title)
    }
}

/// The label of the Switch button, naming where it moves the capture.
pub fn switch_label(payload: &Value) -> &'static str {
    match payload["destination"].as_str().and_then(Destination::parse) {
        Some(Destination::Task) => "Save as note",
        _ => "Make it a task",
    }
}

/// Words that start a statement and say nothing about it.
const LEADS: &[&str] = &[
    "please ",
    "remind me to ",
    "remind me ",
    "don't let me forget to ",
    "add a task to ",
    "add a task ",
    "add task ",
    "make a task to ",
    "make a note that ",
    "make a note ",
    "create a task to ",
    "todo ",
    "to-do ",
    "task: ",
    "i need to ",
    "i have to ",
    "note that ",
    "note ",
    "remember that ",
    "remember ",
    "save ",
    "add ",
];

/// The statement without its lead words, capitalised, at most 120 characters.
pub fn title_of(text: &str) -> String {
    let mut rest = text.trim();
    loop {
        let lower = rest.to_lowercase();
        match LEADS.iter().find(|lead| lower.starts_with(*lead)) {
            Some(lead) => rest = rest[lead.len()..].trim_start(),
            None => break,
        }
    }
    let rest = rest.trim_end_matches(['.', '!']).trim();
    let rest = if rest.is_empty() { text.trim() } else { rest };
    let mut chars = rest.chars();
    let title: String = match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    };
    title.chars().take(120).collect()
}

/// The destination the words point to, without a model.
pub fn guess(text: &str) -> Destination {
    let lower = text.trim().to_lowercase();
    let notes = ["note", "remember", "save", "make a note"];
    if notes.iter().any(|lead| lower.starts_with(lead)) {
        Destination::Note
    } else {
        Destination::Task
    }
}

#[derive(Deserialize)]
struct Read {
    destination: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    due_at: Option<String>,
    #[serde(default)]
    priority: Option<String>,
    #[serde(default)]
    amount: Option<f64>,
    #[serde(default)]
    currency: Option<String>,
}

const PROMPT: &str = "You file one statement from a person into their own app. Pick where it goes: \"task\" for something to do, \"note\" for something to remember, \"expense\" for money they spent, or \"none\" when it is a question or chat. Give a short title in sentence case (at most 12 words, without words like \"remind me to\"). For a task, give due_at as an ISO 8601 time with offset when the statement names a time or day, else null, and a priority: p0 urgent today, p1 a deadline within two days, p2 normal, p3 nice to have. For an expense, give the amount as a number and the currency code (BDT unless stated). Answer as {\"destination\": \"task\", \"title\": \"...\", \"due_at\": null, \"priority\": \"p2\", \"amount\": null, \"currency\": null}.";

/// Words in the ledger that mark a typed spend: category keywords and names.
async fn ledger_words() -> laravel::Result<Vec<String>> {
    let mut words = Vec::new();
    for category in expenses::categories().await? {
        words.push(category.name.to_lowercase());
        if let Some(keywords) = &category.keywords {
            words.extend(keywords.0.iter().map(|word| word.to_lowercase()));
        }
    }
    Ok(words)
}

/// Whether the text is a typed spend such as `450 lunch`, read without a model.
pub async fn is_typed_spend(text: &str) -> laravel::Result<bool> {
    let words = ledger_words().await?;
    let known: Vec<&str> = words.iter().map(String::as_str).collect();
    Ok(money::cash_spend(text, &known).is_some())
}

/// The proposal card for a statement, or None when it turns out to be chat.
pub async fn propose(text: &str, channel: &str) -> laravel::Result<Option<Reply>> {
    let words = ledger_words().await?;
    let known: Vec<&str> = words.iter().map(String::as_str).collect();
    if let Some(spend) = money::cash_spend(text, &known) {
        let proposal = Proposal {
            destination: Destination::Expense,
            title: title_of(&spend.words),
            text: text.to_owned(),
            due_at: None,
            priority: Priority::P2,
            amount_minor: Some(spend.amount_minor),
            currency: spend.currency,
        };
        return Ok(Some(card(&proposal, channel)));
    }
    let zone = crate::settings::timezone().await?;
    let now = laravel::now().timestamp().to_zoned_datetime(zone.clone());
    let system = format!("{PROMPT}\n\nNow: {}.", now.strftime("%A %Y-%m-%dT%H:%M:%S%:z"));
    let read = llm::ask(Purpose::AssistantCapture)
        .system(system)
        .user(text)
        .json()
        .send()
        .await
        .ok()
        .and_then(|answer| answer.json::<Read>().ok());
    let proposal = match read {
        Some(read) if read.destination == "none" => return Ok(None),
        Some(read) => from_read(text, read),
        None => Ok(Proposal {
            destination: guess(text),
            title: title_of(text),
            text: text.to_owned(),
            due_at: None,
            priority: Priority::P2,
            amount_minor: None,
            currency: "BDT".into(),
        }),
    };
    Ok(Some(match proposal {
        Ok(proposal) => card(&proposal, channel),
        Err(reason) => Reply::error(reason),
    }))
}

fn from_read(text: &str, read: Read) -> Result<Proposal, String> {
    let destination = Destination::parse(&read.destination).unwrap_or_else(|| guess(text));
    let title = read
        .title
        .map(|title| title.trim().chars().take(120).collect::<String>())
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| title_of(text));
    let currency = read
        .currency
        .map(|code| code.trim().to_uppercase())
        .filter(|code| code.len() == 3 && code.chars().all(|c| c.is_ascii_alphabetic()))
        .unwrap_or_else(|| "BDT".into());
    let amount_minor = match destination {
        Destination::Expense => {
            let amount = read
                .amount
                .filter(|amount| *amount > 0.0 && *amount <= expenses::MAX_MAJOR as f64)
                .ok_or("I could not tell the amount. Try it like this: 450 lunch.")?;
            Some((amount * 10_f64.powi(money::amount::exponent(&currency) as i32)).round() as i64)
        }
        _ => None,
    };
    let due_at = read
        .due_at
        .and_then(|at| at.parse::<Timestamp>().ok())
        .filter(|at| *at > laravel::now().timestamp());
    let priority = read
        .priority
        .and_then(|key| serde_json::from_value(Value::String(key.to_lowercase())).ok())
        .unwrap_or(Priority::P2);
    Ok(Proposal {
        destination,
        title,
        text: text.to_owned(),
        due_at,
        priority,
        amount_minor,
        currency,
    })
}

fn card(proposal: &Proposal, channel: &str) -> Reply {
    let mut payload = proposal.payload("proposed");
    payload["channel"] = json!(channel);
    Reply::new("capture", proposal.question()).payload(payload)
}

/// Confirms, switches or cancels a proposal. Returns what happened.
pub async fn act(user_id: u64, message: &mut AssistantMessage, action: &str) -> laravel::Result<String> {
    let mut payload = message.payload_value();
    if payload["state"].as_str() != Some("proposed") {
        return Ok("That was already handled.".into());
    }
    let Some(mut proposal) = Proposal::from_payload(&payload) else {
        return Ok("That card no longer does anything.".into());
    };
    let (body, said) = match action {
        "confirm" => {
            let (kind, id) = save(user_id, &proposal, payload["channel"].as_str() == Some("whatsapp")).await?;
            payload["state"] = json!("saved");
            payload["record"] = json!({ "kind": kind, "id": id });
            let said = match proposal.destination {
                Destination::Task => format!("Added to Tasks: {}", proposal.title),
                Destination::Note => format!("Saved to Notes: {}", proposal.title),
                Destination::Expense => format!("Logged in Money: {}", proposal.expense_line()),
            };
            (said.clone(), said)
        }
        "switch" => {
            if proposal.destination == Destination::Expense {
                proposal.amount_minor = None;
            }
            proposal.destination = proposal.destination.next();
            let channel = payload["channel"].clone();
            payload = proposal.payload("proposed");
            payload["channel"] = channel;
            (
                proposal.question(),
                format!("Moved to {}. {}", proposal.destination.module(), proposal.question()),
            )
        }
        "cancel" => {
            payload["state"] = json!("cancelled");
            ("Nothing saved.".to_owned(), "Nothing saved.".to_owned())
        }
        _ => return Ok("That button no longer does anything.".into()),
    };
    update!(message {
        body: body,
        payload: Some(Json(payload)),
    })
    .await?;
    Ok(said)
}

async fn save(user_id: u64, proposal: &Proposal, whatsapp: bool) -> laravel::Result<(&'static str, u64)> {
    match proposal.destination {
        Destination::Task => {
            let notes = (proposal.text.trim() != proposal.title).then(|| proposal.text.clone());
            let mut task = tasks::create(
                user_id,
                tasks::Draft {
                    title: proposal.title.clone(),
                    notes,
                    due_at: proposal.due_at,
                    priority: proposal.priority,
                },
            )
            .await?;
            update!(task {
                source_type: TaskSource::Chat
            })
            .await?;
            Ok(("task", task.id))
        }
        Destination::Note => {
            let note = crate::notes::capture_text(&proposal.text, "assistant.txt", None, None).await?;
            Ok(("note", note.id))
        }
        Destination::Expense => {
            let zone = crate::settings::timezone().await?;
            let mut draft = expenses::Draft::manual(
                expenses::today(&zone),
                proposal.amount_minor.unwrap_or(0),
                &proposal.currency,
            );
            draft.kind = "cash_spend".into();
            draft.origin = "text";
            draft.channel = if whatsapp { "whatsapp" } else { "web" };
            draft.note = Some(proposal.title.clone());
            draft.source_text = Some(proposal.text.clone());
            draft.parser = Some("assistant".into());
            let expense = match expenses::save(draft).await? {
                expenses::Saved::Created(expense) | expenses::Saved::Duplicate(expense) => expense,
            };
            Ok(("expense", expense.id))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_drop_the_lead_words() {
        assert_eq!(title_of("Remind me to call the plumber."), "Call the plumber");
        assert_eq!(
            title_of("please add a task to renew the passport"),
            "Renew the passport"
        );
        assert_eq!(title_of("Note that the gate code changed"), "The gate code changed");
        assert_eq!(title_of("remind me"), "Remind me");
    }

    #[test]
    fn the_words_pick_a_destination() {
        assert_eq!(guess("Remember the router sits in the hall"), Destination::Note);
        assert_eq!(guess("Remind me to water the plants"), Destination::Task);
    }

    #[test]
    fn switch_moves_between_tasks_and_notes() {
        assert_eq!(Destination::Task.next(), Destination::Note);
        assert_eq!(Destination::Note.next(), Destination::Task);
        assert_eq!(Destination::Expense.next(), Destination::Task);
    }

    #[test]
    fn proposals_round_trip_through_the_payload() {
        let proposal = Proposal {
            destination: Destination::Expense,
            title: "Lunch".into(),
            text: "450 lunch".into(),
            due_at: None,
            priority: Priority::P2,
            amount_minor: Some(45_000),
            currency: "BDT".into(),
        };
        let payload = proposal.payload("proposed");
        assert_eq!(Proposal::from_payload(&payload), Some(proposal.clone()));
        assert_eq!(proposal.question(), "Log in Money: ৳450.00 Lunch?");
        assert_eq!(switch_label(&payload), "Make it a task");
    }
}
