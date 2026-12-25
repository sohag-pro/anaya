mod support;

use app::models::{Task, TaskStatus};
use laravel::http::client::{self, Request};
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use support::*;

const CHAT: &str = "openrouter.example.test/api/v1/chat/completions*";

fn app_with_key() -> Application {
    app::testing::configure()
        .with_env("OPENROUTER_API_KEY", "test-key")
        .create()
}

fn reply(text: &str) -> Value {
    json!({
        "id": "r1", "object": "chat.completion", "model": "x",
        "choices": [{ "index": 0, "finish_reason": "stop", "message": { "role": "assistant", "content": text } }],
        "usage": { "prompt_tokens": 12, "completion_tokens": 5, "total_tokens": 17 }
    })
}

#[laravel::test(app = app_with_key)]
async fn pasted_text_becomes_proposed_tasks(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let _http = client::fake().with(CHAT, |_: &Request| {
        client::response().json(reply(
            r#"{"tasks": [{"title": "Send the slides", "priority": "p1", "confidence": 0.9}, {"title": "[Sam] Book a room", "priority": "p3"}]}"#,
        ))
    });
    app.post("/tasks/extract")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "text": "Ana: I'll send the slides. Sam: I'll book a room." }))
        .await
        .assert_redirect();
    let tasks = Task::query().order_by(Task::id).get().await?;
    assert_eq!(tasks.len(), 2);
    assert!(tasks.iter().all(|task| task.status == TaskStatus::Proposed));
    assert_eq!(tasks[0].title, "Send the slides");
    assert_eq!(tasks[0].confidence, Some(0.9));
    Ok(())
}

#[laravel::test(app = app_with_key)]
async fn a_question_is_answered_and_the_text_read_again(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let http = client::fake().with(CHAT, |request: &Request| {
        let asked = request.data().to_string().contains("Answer: The one on Friday");
        client::response().json(reply(if asked {
            r#"{"tasks": [{"title": "Pay the invoice", "priority": "p1"}]}"#
        } else {
            r#"{"clarification": "Which invoice?"}"#
        }))
    });
    app.post("/tasks/extract")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "text": "Pay the invoice" }))
        .await
        .assert_redirect();
    let placeholder = Task::query().first().await?.expect("a placeholder");
    assert_eq!(placeholder.status, TaskStatus::NeedsClarification);
    assert_eq!(placeholder.question.as_deref(), Some("Which invoice?"));

    app.post(format!("/tasks/{}/clarify", placeholder.id))
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "answer": "The one on Friday" }))
        .await
        .assert_redirect();
    let task = Task::find(placeholder.id).await?.unwrap();
    assert_eq!(task.status, TaskStatus::Proposed);
    assert_eq!(task.title, "Pay the invoice");
    assert_eq!(task.question, None);
    drop(http);
    Ok(())
}

#[laravel::test(app = app_with_key)]
async fn a_failed_reading_leaves_nothing(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let _http = client::fake().with(CHAT, |_: &Request| client::response().status(503).json(json!({})));
    app.post("/tasks/extract")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "text": "Pay the invoice" }))
        .await
        .assert_redirect();
    assert_eq!(Task::query().count().await?, 0);
    Ok(())
}
