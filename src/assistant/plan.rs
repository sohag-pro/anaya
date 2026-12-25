//! The day planner. A model lays the open tasks out as time blocks for today; without a model the
//! tasks are slotted by priority and due time. Applying a plan moves each task's due time to the
//! end of its block, and can change its priority or title. Undo puts back what applying changed,
//! except tasks edited since, which it reports. A plan never deletes a task: a drop is only ever
//! a suggestion.

use laravel::db::Json;
use laravel::model::update;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, Time};
use laravel::time::tz::TimeZone;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::llm::{self, Purpose};
use crate::models::{AssistantMessage, Priority, Task, TaskStatus};
use crate::tasks;

use super::answer::Reply;
use super::guard;

/// Open tasks a plan considers.
pub const TASKS: u64 = 25;
/// Blocks a plan holds.
pub const ITEMS: usize = 12;
const TEXT_MAX: usize = 120;
const FALLBACK_MINUTES: i64 = 45;
const DAY_START: i8 = 9;
const DAY_END: i8 = 20;

/// One block of the plan.
#[derive(Debug, Clone, PartialEq, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub task_id: u64,
    #[serde(default)]
    pub title: String,
    pub start: String,
    pub end: String,
    #[serde(default)]
    pub reason: String,
    /// keep, reschedule or drop_suggestion.
    #[serde(default = "keep")]
    pub action: String,
    #[serde(default)]
    pub new_priority: Option<Priority>,
    #[serde(default)]
    pub rewrite_title: Option<String>,
}

fn keep() -> String {
    "keep".into()
}

/// What a plan reads of an open task.
#[derive(Debug, Clone, PartialEq)]
pub struct Open {
    pub id: u64,
    pub title: String,
    pub priority: Priority,
    pub due_at: Option<Timestamp>,
}

impl From<&Task> for Open {
    fn from(task: &Task) -> Self {
        Self {
            id: task.id,
            title: task.title.clone(),
            priority: task.priority,
            due_at: task.due_at,
        }
    }
}

/// Reads `HH:MM`.
pub fn clock(text: &str) -> Option<Time> {
    let (hour, minute) = text.trim().split_once(':')?;
    let (hour, minute): (i8, i8) = (hour.parse().ok()?, minute.parse().ok()?);
    Time::new(hour, minute, 0, 0).ok()
}

/// Keeps the items that name an open task, have a start before their end and a known action,
/// once per task, with text cut to size.
pub fn validate(items: Vec<Item>, open: &[Open]) -> Vec<Item> {
    let mut kept: Vec<Item> = Vec::new();
    for mut item in items {
        let Some(task) = open.iter().find(|task| task.id == item.task_id) else {
            continue;
        };
        let (Some(start), Some(end)) = (clock(&item.start), clock(&item.end)) else {
            continue;
        };
        if end <= start || kept.iter().any(|other| other.task_id == item.task_id) {
            continue;
        }
        if !matches!(item.action.as_str(), "keep" | "reschedule" | "drop_suggestion") {
            continue;
        }
        item.title = task.title.chars().take(TEXT_MAX).collect();
        item.reason = item.reason.trim().chars().take(TEXT_MAX).collect();
        item.rewrite_title = item
            .rewrite_title
            .map(|title| title.trim().chars().take(TEXT_MAX).collect::<String>())
            .filter(|title| !title.is_empty() && *title != task.title);
        item.start = start.strftime("%H:%M").to_string();
        item.end = end.strftime("%H:%M").to_string();
        kept.push(item);
        if kept.len() == ITEMS {
            break;
        }
    }
    kept.sort_by(|a, b| a.start.cmp(&b.start));
    kept
}

fn rank(priority: Priority) -> u8 {
    match priority {
        Priority::P0 => 0,
        Priority::P1 => 1,
        Priority::P2 => 2,
        Priority::P3 => 3,
    }
}

/// A plan without a model: tasks in priority and due order, one block each from the next half
/// hour, until the evening.
pub fn fallback(open: &[Open], now: Time) -> Vec<Item> {
    let mut sorted: Vec<&Open> = open.iter().collect();
    sorted.sort_by(|a, b| {
        rank(a.priority)
            .cmp(&rank(b.priority))
            .then(a.due_at.is_none().cmp(&b.due_at.is_none()))
            .then(a.due_at.cmp(&b.due_at))
    });
    let start_minutes = i64::from(now.hour()) * 60 + i64::from(now.minute());
    let mut at = ((start_minutes + 29) / 30 * 30).max(i64::from(DAY_START) * 60);
    let mut items = Vec::new();
    for task in sorted {
        let end = at + FALLBACK_MINUTES;
        if end > i64::from(DAY_END) * 60 || items.len() == ITEMS {
            break;
        }
        items.push(Item {
            task_id: task.id,
            title: task.title.chars().take(TEXT_MAX).collect(),
            start: format!("{:02}:{:02}", at / 60, at % 60),
            end: format!("{:02}:{:02}", end / 60, end % 60),
            reason: "By priority, then by due time.".into(),
            action: "keep".into(),
            new_priority: None,
            rewrite_title: None,
        });
        at = end + 15;
    }
    items
}

/// The plan as the owner reads it.
pub fn describe(items: &[Item]) -> String {
    let mut lines = vec![match items.len() {
        1 => "Day plan: 1 block.".to_owned(),
        count => format!("Day plan: {count} blocks."),
    }];
    for item in items {
        let title = item.rewrite_title.as_deref().unwrap_or(&item.title);
        let mut line = format!("{}-{} {title}", item.start, item.end);
        if item.action == "drop_suggestion" {
            line.push_str(" (suggest dropping; never deleted for you)");
        }
        if let Some(priority) = item.new_priority {
            line.push_str(&format!(" (priority: {})", priority.label().to_lowercase()));
        }
        if !item.reason.is_empty() {
            line.push_str(&format!(". {}", item.reason.trim_end_matches('.')));
            line.push('.');
        }
        lines.push(line);
    }
    lines.join("\n")
}

#[derive(Deserialize)]
struct Proposed {
    items: Vec<Item>,
}

const PROMPT: &str = "You plan one person's day. You get their open tasks with ids, priorities and due times, and the time now. Lay out today as time blocks between now and 20:00, most urgent first, leaving short breaks. Use each task at most once and leave out what does not fit. action is \"keep\", \"reschedule\" for a task that should move to its block, or \"drop_suggestion\" for one that no longer seems worth doing. You may suggest new_priority (p0 to p3) or a clearer rewrite_title. Give a reason of at most 12 words. Answer as {\"items\": [{\"taskId\": 1, \"start\": \"09:00\", \"end\": \"09:45\", \"reason\": \"...\", \"action\": \"keep\", \"newPriority\": null, \"rewriteTitle\": null}]}.";

async fn open_tasks(user_id: u64) -> laravel::Result<Vec<Task>> {
    Task::query()
        .filter(Task::user_id.eq(user_id))
        .filter(Task::status.is_in(TaskStatus::ACTIVE))
        .order_by(Task::due_at)
        .order_by(Task::priority)
        .limit(TASKS)
        .get()
        .await
}

/// Proposes a plan for today.
pub async fn propose(user_id: u64) -> laravel::Result<Reply> {
    let open = open_tasks(user_id).await?;
    if open.is_empty() {
        return Ok(Reply::new("chat", "Nothing open to plan. Your task list is clear."));
    }
    let open: Vec<Open> = open.iter().map(Open::from).collect();
    let zone = crate::settings::timezone().await?;
    let now = laravel::now().timestamp().to_zoned_datetime(zone.clone());
    let mut listing = format!("Now: {}\n\nOpen tasks:\n", now.strftime("%A %Y-%m-%d %H:%M"));
    for task in &open {
        let due = task
            .due_at
            .map(|at| {
                at.to_zoned_datetime(zone.clone())
                    .strftime(", due %Y-%m-%d %H:%M")
                    .to_string()
            })
            .unwrap_or_default();
        listing.push_str(&format!(
            "- id {}: {} (priority {}{due})\n",
            task.id,
            task.title,
            serde_json::to_value(task.priority)?.as_str().unwrap_or("p2")
        ));
    }
    let mut source = (None, None);
    let mut items = Vec::new();
    if guard::check(&listing).is_none()
        && let Ok(answer) = llm::ask(Purpose::AssistantPlan)
            .system(PROMPT)
            .user(listing)
            .json()
            .send()
            .await
        && let Ok(proposed) = answer.json::<Proposed>()
    {
        items = validate(proposed.items, &open);
        source = (Some(answer.provider), Some(answer.model));
    }
    if items.is_empty() {
        items = fallback(&open, now.time());
        source = (None, None);
    }
    if items.is_empty() {
        return Ok(Reply::new(
            "chat",
            "There is no time left today to plan. Ask again tomorrow.",
        ));
    }
    let mut reply = Reply::new("plan", describe(&items)).payload(json!({
        "state": "proposed",
        "date": now.date().to_string(),
        "items": items,
    }));
    (reply.provider, reply.model) = source;
    Ok(reply)
}

fn at(date: Date, time: &str, zone: &TimeZone) -> Option<Timestamp> {
    let time = clock(time)?;
    date.at(time.hour(), time.minute(), 0, 0)
        .to_zoned_datetime(zone.clone())
        .ok()
        .map(|zoned| zoned.timestamp())
}

fn snapshot(task: &Task) -> Value {
    json!({ "dueAt": task.due_at, "priority": task.priority, "title": task.title })
}

/// Applies, undoes or dismisses a plan. Returns what happened.
pub async fn act(user_id: u64, message: &mut AssistantMessage, action: &str) -> laravel::Result<String> {
    let mut payload = message.payload_value();
    let state = payload["state"].as_str().unwrap_or_default().to_owned();
    let said = match (action, state.as_str()) {
        ("apply", "proposed") => apply(user_id, &mut payload).await?,
        ("undo", "applied") => undo(user_id, &mut payload).await?,
        ("cancel", "proposed") => {
            payload["state"] = json!("dismissed");
            "Plan dismissed. Nothing changed.".to_owned()
        }
        ("apply" | "cancel", _) | ("undo", _) => return Ok("That plan was already handled.".into()),
        _ => return Ok("That button no longer does anything.".into()),
    };
    update!(message {
        payload: Some(Json(payload))
    })
    .await?;
    Ok(said)
}

async fn apply(user_id: u64, payload: &mut Value) -> laravel::Result<String> {
    let zone = crate::settings::timezone().await?;
    let date: Date = payload["date"]
        .as_str()
        .and_then(|date| date.parse().ok())
        .unwrap_or_else(|| crate::expenses::today(&zone));
    let items: Vec<Item> = serde_json::from_value(payload["items"].clone()).unwrap_or_default();
    let mut applied = Vec::new();
    for item in items.iter().filter(|item| item.action != "drop_suggestion") {
        let Some(mut task) = Task::find(item.task_id).await? else {
            continue;
        };
        if task.user_id != user_id || !task.status.is_active() {
            continue;
        }
        let Some(due) = at(date, &item.end, &zone) else {
            continue;
        };
        let before = snapshot(&task);
        let draft = tasks::Draft {
            title: item.rewrite_title.clone().unwrap_or_else(|| task.title.clone()),
            notes: task.notes.clone(),
            due_at: Some(due),
            priority: item.new_priority.unwrap_or(task.priority),
        };
        tasks::edit(&mut task, draft).await?;
        applied.push(json!({ "taskId": task.id, "before": before, "after": snapshot(&task) }));
    }
    let count = applied.len();
    payload["state"] = json!("applied");
    payload["applied"] = json!(applied);
    payload["appliedAt"] = json!(laravel::now().timestamp());
    Ok(match count {
        0 => "Nothing to apply: those tasks are closed now.".into(),
        1 => "Plan applied to 1 task.".into(),
        count => format!("Plan applied to {count} tasks."),
    })
}

async fn undo(user_id: u64, payload: &mut Value) -> laravel::Result<String> {
    let applied = payload["applied"].as_array().cloned().unwrap_or_default();
    let (mut restored, mut conflicts) = (0, 0);
    for change in applied {
        let Some(mut task) = Task::find(change["taskId"].as_u64().unwrap_or(0)).await? else {
            continue;
        };
        if task.user_id != user_id {
            continue;
        }
        if snapshot(&task) != change["after"] {
            conflicts += 1;
            continue;
        }
        let before = &change["before"];
        let draft = tasks::Draft {
            title: before["title"].as_str().unwrap_or(&task.title).to_owned(),
            notes: task.notes.clone(),
            due_at: before["dueAt"].as_str().and_then(|at| at.parse().ok()),
            priority: serde_json::from_value(before["priority"].clone()).unwrap_or(task.priority),
        };
        tasks::edit(&mut task, draft).await?;
        restored += 1;
    }
    payload["state"] = json!("undone");
    payload["undoneAt"] = json!(laravel::now().timestamp());
    let mut said = match restored {
        1 => "Plan undone for 1 task.".to_owned(),
        count => format!("Plan undone for {count} tasks."),
    };
    if conflicts > 0 {
        said.push_str(&format!(
            " {conflicts} changed since, so {} left as {}.",
            if conflicts == 1 { "it was" } else { "they were" },
            if conflicts == 1 { "it is" } else { "they are" }
        ));
    }
    Ok(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: u64, title: &str, priority: Priority, due: Option<&str>) -> Open {
        Open {
            id,
            title: title.into(),
            priority,
            due_at: due.map(|due| due.parse().unwrap()),
        }
    }

    fn item(task_id: u64, start: &str, end: &str, action: &str) -> Item {
        Item {
            task_id,
            title: String::new(),
            start: start.into(),
            end: end.into(),
            reason: "  Why not.  ".into(),
            action: action.into(),
            new_priority: None,
            rewrite_title: None,
        }
    }

    #[test]
    fn only_sound_items_for_open_tasks_survive() {
        let open = vec![
            task(1, "Pay rent", Priority::P1, None),
            task(2, "Read", Priority::P3, None),
        ];
        let kept = validate(
            vec![
                item(2, "11:00", "11:30", "keep"),
                item(1, "9:00", "9:45", "reschedule"),
                item(1, "10:00", "10:30", "keep"),
                item(3, "12:00", "12:30", "keep"),
                item(2, "13:00", "12:00", "keep"),
                item(2, "14:00", "15:00", "delete"),
            ],
            &open,
        );
        assert_eq!(kept.len(), 2);
        assert_eq!((kept[0].task_id, kept[0].start.as_str()), (1, "09:00"));
        assert_eq!(kept[0].title, "Pay rent");
        assert_eq!(kept[0].reason, "Why not.");
        assert_eq!(kept[1].task_id, 2);
    }

    #[test]
    fn the_fallback_slots_by_priority_from_the_next_half_hour() {
        let open = vec![
            task(1, "Read", Priority::P3, None),
            task(2, "Pay rent", Priority::P1, Some("2027-01-06T03:00:00Z")),
            task(3, "Call bank", Priority::P1, Some("2027-01-05T09:00:00Z")),
        ];
        let items = fallback(&open, Time::new(10, 10, 0, 0).unwrap());
        let order: Vec<u64> = items.iter().map(|item| item.task_id).collect();
        assert_eq!(order, vec![3, 2, 1]);
        assert_eq!((items[0].start.as_str(), items[0].end.as_str()), ("10:30", "11:15"));
        assert_eq!(items[1].start, "11:30");
        assert!(fallback(&open, Time::new(19, 50, 0, 0).unwrap()).is_empty());
    }

    #[test]
    fn plans_read_as_lines() {
        let mut drop = item(2, "11:00", "11:30", "drop_suggestion");
        drop.title = "Read".into();
        drop.reason = "Low value".into();
        let text = describe(&[drop]);
        assert_eq!(
            text,
            "Day plan: 1 block.\n11:00-11:30 Read (suggest dropping; never deleted for you). Low value."
        );
    }
}
