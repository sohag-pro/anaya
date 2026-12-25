mod support;

use app::llm::{self, Purpose};
use laravel::db;
use laravel::http::client::{self, Request};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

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

fn model_of(request: &Request) -> String {
    request
        .data()
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

async fn usage() -> laravel::Result<Vec<(String, bool)>> {
    db::table("llm_usage_events")
        .select(("model", "success"))
        .order_by("id")
        .get()
        .await
}

#[laravel::test(app = app_with_key)]
async fn the_chain_moves_on_until_a_model_answers(_app: Application) -> laravel::Result<()> {
    let http = client::fake().with(CHAT, |request: &Request| {
        if model_of(request) == "first:free" {
            client::response()
                .status(503)
                .json(json!({ "error": { "message": "busy" } }))
        } else {
            client::response().json(reply("```json\n{\"title\": \"Tea notes\"}\n```"))
        }
    });

    let answer = llm::ask(Purpose::NoteCatalog)
        .system("Catalog it.")
        .user("Green tea")
        .json()
        .send()
        .await?;

    assert_eq!(answer.model, "second:free");
    assert_eq!(answer.json::<Value>()?["title"], "Tea notes");
    http.assert_sent(|request| request.has_header("authorization", "Bearer test-key"));
    assert_eq!(
        usage().await?,
        vec![("first:free".into(), false), ("second:free".into(), true)]
    );
    Ok(())
}

#[laravel::test(app = app_with_key)]
async fn a_json_call_skips_an_answer_that_is_not_json(_app: Application) -> laravel::Result<()> {
    let _http = client::fake().with(CHAT, |request: &Request| {
        client::response().json(reply(if model_of(request) == "first:free" {
            "Sorry, no."
        } else {
            "{\"ok\": true}"
        }))
    });
    let answer = llm::ask(Purpose::NoteCatalog).user("x").json().send().await?;
    assert_eq!(answer.model, "second:free");
    Ok(())
}

#[laravel::test(app = app_with_key)]
async fn a_missing_model_is_benched(_app: Application) -> laravel::Result<()> {
    let http = client::fake().with(CHAT, |request: &Request| {
        if model_of(request) == "first:free" {
            client::response()
                .status(404)
                .json(json!({ "error": { "message": "No such model" } }))
        } else {
            client::response().json(reply("fine"))
        }
    });
    llm::ask(Purpose::NoteRewrite).user("x").send().await?;
    llm::ask(Purpose::NoteRewrite).user("y").send().await?;
    let first = http
        .sent()
        .iter()
        .filter(|request| model_of(request) == "first:free")
        .count();
    assert_eq!(first, 1, "the benched model is not tried again");
    Ok(())
}

#[laravel::test(app = app_with_key)]
async fn images_use_the_vision_chain(_app: Application) -> laravel::Result<()> {
    let http = client::fake().with(CHAT, client::response().json(reply("A cat on a mat.")));
    llm::ask(Purpose::NoteVision)
        .user("Describe it.")
        .image(vec![1, 2, 3], "image/png")
        .send()
        .await?;
    http.assert_sent(|request| model_of(request) == "eyes:free");
    Ok(())
}

#[laravel::test]
async fn without_a_key_nothing_is_sent(_app: Application) -> laravel::Result<()> {
    let http = client::fake();
    let error = llm::ask(Purpose::NoteCatalog).user("x").send().await.unwrap_err();
    assert!(error.0.contains("No model provider"));
    http.assert_nothing_sent();
    Ok(())
}

#[laravel::test(app = app_with_key)]
async fn when_every_model_fails_the_error_is_plain(_app: Application) -> laravel::Result<()> {
    let _http = client::fake().with(
        CHAT,
        client::response()
            .status(500)
            .json(json!({ "error": { "message": "down" } })),
    );
    let error = llm::ask(Purpose::NoteRewrite).user("x").send().await.unwrap_err();
    assert_eq!(error.0, "No model could answer right now. Try again shortly.");
    Ok(())
}

#[laravel::test(app = app_with_key)]
async fn personal_details_are_masked_before_sending_and_restored_after(_app: Application) -> laravel::Result<()> {
    let http = client::fake().with(CHAT, |request: &Request| {
        let sent = request.data()["messages"].to_string();
        let token = sent
            .split('⟦')
            .nth(1)
            .and_then(|rest| rest.split('⟧').next())
            .unwrap_or("none")
            .to_owned();
        client::response().json(reply(&format!("Write to ⟦{token}⟧ today.")))
    });

    let answer = llm::ask(Purpose::NoteRewrite)
        .user("Email maya@example.com about the tea.")
        .send()
        .await?;

    http.assert_not_sent(|request| request.data()["messages"].to_string().contains("maya@example.com"));
    assert_eq!(answer.text, "Write to maya@example.com today.");
    Ok(())
}

#[laravel::test(app = app_with_key)]
async fn documents_need_claude(_app: Application) -> laravel::Result<()> {
    let http = client::fake();
    let error = llm::ask(Purpose::NoteDocument)
        .user("x")
        .document(vec![1])
        .send()
        .await
        .unwrap_err();
    assert_eq!(error.0, "Reading this needs an Anthropic key.");
    http.assert_nothing_sent();
    Ok(())
}
