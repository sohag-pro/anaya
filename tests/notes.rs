mod support;

use app::models::{Note, NotePacket};
use app::notes::{self, search};
use laravel::ai;
use laravel::http::client::{self, Request};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value, json};

const CHAT: &str = "openrouter.example.test/api/v1/chat/completions*";

fn app_with_models() -> Application {
    app::testing::configure()
        .with_env("OPENROUTER_API_KEY", "test-key")
        .create()
}

fn reply(text: &str) -> Value {
    json!({
        "id": "r1", "object": "chat.completion", "model": "x",
        "choices": [{ "index": 0, "finish_reason": "stop", "message": { "role": "assistant", "content": text } }],
        "usage": { "prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2 }
    })
}

fn catalog(title: &str, tags: &[&str]) -> Value {
    reply(
        &json!({
            "title": title,
            "caption": format!("{title}, in one line."),
            "summary": format!("All about {title}."),
            "tags": tags,
            "aliases": ["brew"],
            "entities": [],
            "search_blob": "infusion leaves kettle"
        })
        .to_string(),
    )
}

fn last_user_message(request: &Request) -> String {
    request.data()["messages"]
        .as_array()
        .and_then(|messages| messages.last())
        .map(|message| message["content"].to_string())
        .unwrap_or_default()
}

#[laravel::test(app = app_with_models)]
async fn pasted_text_is_catalogued_and_embedded(_app: Application) -> laravel::Result<()> {
    let _disk = laravel::storage::fake("local")?;
    let _embeddings = ai::fake_embeddings();
    let http = client::fake().with(CHAT, catalog("Green tea brewing", &["tea", "Green Tea"]));

    let note = notes::capture_text(
        "Brew green tea at 80 degrees for two minutes.",
        "paste.txt",
        Some("from a friend"),
        None,
    )
    .await?;

    let note = Note::find(note.id).await?.expect("the note exists");
    assert_eq!(note.status, "ready");
    assert_eq!(note.ai_title.as_deref(), Some("Green tea brewing"));
    assert_eq!(note.tags(), vec!["tea", "green-tea"]);
    assert!(note.embedding.is_some());
    assert_eq!(note.user_notes.as_deref(), Some("from a friend"));
    http.assert_sent(|request| last_user_message(request).contains("80 degrees"));

    let found = search::notes("brewing", None, 10).await?;
    assert_eq!(found.first().map(|note| note.id), Some(note.id));
    let by_meaning_word = search::notes("kettle", None, 10).await?;
    assert_eq!(by_meaning_word.len(), 1, "the search blob is searchable");
    Ok(())
}

#[laravel::test(app = app_with_models)]
async fn an_empty_catalog_fails_the_note(_app: Application) -> laravel::Result<()> {
    let _disk = laravel::storage::fake("local")?;
    let _embeddings = ai::fake_embeddings();
    let _http = client::fake().with(CHAT, reply(r#"{"title": "Untitled", "summary": "", "tags": []}"#));
    let note = notes::capture_text("   x  ", "paste.txt", None, None).await?;
    let note = Note::find(note.id).await?.expect("the note exists");
    assert_eq!(note.status, "failed");
    assert!(note.error.as_deref().unwrap_or_default().contains("nothing to catalog"));
    Ok(())
}

#[laravel::test(app = app_with_models)]
async fn a_link_is_read_from_the_page(_app: Application) -> laravel::Result<()> {
    let _disk = laravel::storage::fake("local")?;
    let _embeddings = ai::fake_embeddings();
    let _http = client::fake()
        .with(
            "203.0.113.9/tea*",
            client::response().header("content-type", "text/html").body(
                r#"<html><head><meta property="og:title" content="Tea guide"><meta name="description" content="How long to steep every kind of tea."></head><body><p>Steep it.</p></body></html>"#,
            ),
        )
        .with(CHAT, catalog("Tea guide", &["tea"]));

    let note = notes::capture_link("https://203.0.113.9/tea", None).await?;

    let note = Note::find(note.id).await?.expect("the note exists");
    assert_eq!(note.status, "ready", "{:?}", note.error);
    assert_eq!(note.title.as_deref(), Some("Tea guide"));
    assert!(note.raw_text.as_deref().unwrap_or_default().starts_with("# Tea guide"));
    Ok(())
}

#[laravel::test(app = app_with_models)]
async fn a_private_address_is_never_fetched(_app: Application) -> laravel::Result<()> {
    let _disk = laravel::storage::fake("local")?;
    let http = client::fake();
    let note = notes::capture_link("http://192.168.1.10/admin", None).await?;
    let note = Note::find(note.id).await?.expect("the note exists");
    assert_eq!(note.status, "failed");
    http.assert_nothing_sent();
    Ok(())
}

#[laravel::test(app = app_with_models)]
async fn a_packet_is_catalogued_once_its_notes_are_read(_app: Application) -> laravel::Result<()> {
    let _disk = laravel::storage::fake("local")?;
    let _embeddings = ai::fake_embeddings();
    let _http = client::fake().with(CHAT, |request: &Request| {
        if last_user_message(request).contains("Group title") {
            catalog("Tea trip", &["travel"])
        } else {
            catalog("Tea", &["tea"])
        }
    });
    let packet = notes::new_packet("Trip", Some("Tea farms")).await?;
    notes::capture_text("Day one: the hills.", "a.txt", None, Some(packet.id)).await?;
    notes::capture_text("Day two: the factory.", "b.txt", None, Some(packet.id)).await?;

    let packet = NotePacket::find(packet.id).await?.expect("the packet exists");
    assert_eq!(packet.status, "ready");
    assert_eq!(packet.ai_title.as_deref(), Some("Tea trip"));
    assert_eq!(search::packets("trip", 5).await?.len(), 1);
    Ok(())
}

#[laravel::test(app = app_with_models)]
async fn the_trash_is_emptied_after_thirty_days(_app: Application) -> laravel::Result<()> {
    let _disk = laravel::storage::fake("local")?;
    let _embeddings = ai::fake_embeddings();
    let _http = client::fake().with(CHAT, catalog("Old", &["old"]));
    let mut note = notes::capture_text("old words", "old.txt", None, None).await?;
    notes::trash(&mut note).await?;
    let path = note.storage_path.clone().expect("text notes keep a file");
    let long_ago = laravel::now() - (31 * 24).hours();
    laravel::model::update!(note {
        deleted_at: Some(long_ago)
    })
    .await?;

    assert_eq!(notes::purge_trash().await?, 1);
    assert!(Note::find(note.id).await?.is_none());
    assert!(!laravel::storage::exists(&path).await?);
    Ok(())
}
