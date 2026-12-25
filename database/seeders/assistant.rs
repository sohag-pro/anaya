//! Sample Assistant data for development and screenshots: `anaya db:seed assistant`. Two
//! fictional conversations: an archived one about a kitchen quote, and an open one with a brief,
//! a capture waiting for an answer, a day plan and a limit warning. Nothing goes to a model.

use laravel::db::{Json, seeder};
use laravel::model::{create, update};
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

use crate::models::{AssistantMessage, AssistantRole, AssistantSession, AssistantStatus, Priority, User};
use crate::tasks::{self, Draft};

async fn message(
    session: &AssistantSession,
    role: AssistantRole,
    mode: &str,
    body: &str,
    payload: Option<Value>,
) -> laravel::Result<AssistantMessage> {
    create!(AssistantMessage {
        session_id: session.id,
        role: role,
        body: body,
        status: AssistantStatus::Done,
        mode: mode,
        sources: None::<Json<Value>>,
        payload: payload.map(Json),
        channel: "web",
        wamid: None::<String>,
        provider: None::<String>,
        model: None::<String>,
    })
    .await
}

#[seeder]
pub async fn assistant() -> laravel::Result<()> {
    let Some(owner) = User::query().order_by(User::id).first().await? else {
        return Ok(());
    };
    let now = Timestamp::now();

    let mut archived = create!(AssistantSession {
        user_id: owner.id,
        title: Some("Kitchen fitting quote".to_owned()),
        summary: Some("What the fitting quote covers and how long it takes.".to_owned()),
        last_message_at: Some(now - 26.hours()),
        archived_at: Some(now - 25.hours()),
        hidden_at: None::<Timestamp>,
        message_count: 2,
    })
    .await?;
    message(
        &archived,
        AssistantRole::Owner,
        "chat",
        "From my notes: what does the fitting quote include?",
        None,
    )
    .await?;
    message(
        &archived,
        AssistantRole::Assistant,
        "notes",
        "The fitting takes two days and includes taking out the old units.",
        None,
    )
    .await?;
    update!(archived {
        last_message_at: Some(now - 26.hours())
    })
    .await?;

    let session = create!(AssistantSession {
        user_id: owner.id,
        title: None::<String>,
        summary: None::<String>,
        last_message_at: Some(now),
        archived_at: None::<Timestamp>,
        hidden_at: None::<Timestamp>,
        message_count: 8,
    })
    .await?;
    message(&session, AssistantRole::Owner, "chat", "Brief me", None).await?;
    message(
        &session,
        AssistantRole::Assistant,
        "brief",
        "Two tasks are due today and the card bill is the one to start with.\n\nTasks\n- Due today (2): Renew the passport; Call the bank about the card\n\nMoney\n- Spent today ৳450.00, this month ৳18,240.00",
        Some(json!({ "kind": "now", "waiting": 2 })),
    )
    .await?;
    message(
        &session,
        AssistantRole::Owner,
        "chat",
        "Remind me to book the car service next week",
        None,
    )
    .await?;
    message(
        &session,
        AssistantRole::Assistant,
        "capture",
        "Add to Tasks: Book the car service?",
        Some(json!({
            "state": "proposed",
            "destination": "task",
            "title": "Book the car service",
            "text": "Remind me to book the car service next week",
            "dueAt": null,
            "priority": "p2",
            "amountMinor": null,
            "currency": "BDT",
            "channel": "web",
        })),
    )
    .await?;

    let mut items = Vec::new();
    for (title, priority, start, end) in [
        ("Renew the passport", Priority::P1, "10:30", "11:15"),
        ("Call the bank about the card", Priority::P2, "11:30", "12:15"),
    ] {
        let task = tasks::create(
            owner.id,
            Draft {
                title: title.to_owned(),
                notes: None,
                due_at: Some(now + 6.hours()),
                priority,
            },
        )
        .await?;
        items.push(json!({
            "taskId": task.id,
            "title": title,
            "start": start,
            "end": end,
            "reason": "Due today, so it goes first.",
            "action": "keep",
            "newPriority": null,
            "rewriteTitle": null,
        }));
    }
    message(&session, AssistantRole::Owner, "chat", "Plan my day", None).await?;
    message(
        &session,
        AssistantRole::Assistant,
        "plan",
        "Day plan: 2 blocks.\n10:30-11:15 Renew the passport. Due today, so it goes first.\n11:30-12:15 Call the bank about the card. Due today, so it goes first.",
        Some(json!({ "state": "proposed", "date": now.strftime("%Y-%m-%d").to_string(), "items": items })),
    )
    .await?;
    message(
        &session,
        AssistantRole::Assistant,
        "coach",
        "Session: 87% used, resets in 1h 40m, burning 12% an hour. On pace to run out in 1h 5m.",
        Some(json!({ "level": "high", "window": "session" })),
    )
    .await?;
    Ok(())
}
