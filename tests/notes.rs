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

#[laravel::test(app = app_with_models)]
async fn the_capture_form_files_text_and_the_page_shows_it(app: Application) -> laravel::Result<()> {
    let _disk = laravel::storage::fake("local")?;
    let _embeddings = ai::fake_embeddings();
    let _http = client::fake().with(CHAT, catalog("Sourdough", &["bread"]));
    let user = support::enrolled_operator().await?;

    app.post("/notes")
        .acting_as(&user)
        .with_session(support::passed_session())
        .form(json!({ "text": "Feed the starter twice a day.", "user_notes": "kitchen" }))
        .await
        .assert_redirect();
    let note = Note::query().first().await?.expect("the note is saved");

    app.get(format!("/notes/{}", note.id))
        .acting_as(&user)
        .with_session(support::passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Notes/Show")
        .equals("note.title", "Sourdough")
        .equals("note.userNotes", "kitchen")
        .equals("note.status", "ready");

    app.get("/notes")
        .acting_as(&user)
        .with_session(support::passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Notes/Index")
        .has_count("items", 1)
        .equals("items.0.note.title", "Sourdough")
        .equals("counts.text", 1);
    Ok(())
}

#[laravel::test(app = app_with_models)]
async fn uploads_become_a_packet_and_scripts_are_refused(app: Application) -> laravel::Result<()> {
    use laravel::http::client::Attachment;

    let _disk = laravel::storage::fake("local")?;
    let _embeddings = ai::fake_embeddings();
    let _http = client::fake().with(CHAT, catalog("Receipts", &["money"]));
    let user = support::enrolled_operator().await?;

    app.post("/notes")
        .acting_as(&user)
        .with_session(support::passed_session())
        .attach(
            "files[]",
            Attachment::from_data(b"#!/bin/sh\necho hi".to_vec(), "run.sh"),
        )
        .await
        .assert_invalid(&["files"]);
    assert_eq!(Note::query().count().await?, 0);

    app.post("/notes")
        .acting_as(&user)
        .with_session(support::passed_session())
        .attach("files[]", Attachment::from_data(b"milk 2.50".to_vec(), "one.txt"))
        .attach("files[]", Attachment::from_data(b"bread 3.10".to_vec(), "two.txt"))
        .await
        .assert_redirect();
    let packet = NotePacket::query().first().await?.expect("a packet for two files");
    assert_eq!(packet.title, "one.txt + 1 more");
    assert_eq!(Note::query().filter(Note::packet_id.eq(packet.id)).count().await?, 2);
    Ok(())
}

#[laravel::test(app = app_with_models)]
async fn files_are_served_safely(app: Application) -> laravel::Result<()> {
    use laravel::http::client::Attachment;

    let _disk = laravel::storage::fake("local")?;
    let _embeddings = ai::fake_embeddings();
    let _http = client::fake().with(CHAT, catalog("List", &["list"]));
    let user = support::enrolled_operator().await?;
    app.post("/notes")
        .acting_as(&user)
        .with_session(support::passed_session())
        .attach("files[]", Attachment::from_data(b"eggs".to_vec(), "list.txt"))
        .await
        .assert_redirect();
    let note = Note::query().first().await?.expect("saved");

    app.get(format!("/notes/{}/file", note.id))
        .acting_as(&user)
        .with_session(support::passed_session())
        .await
        .assert_ok()
        .assert_header("x-content-type-options", "nosniff")
        .assert_header(
            "content-security-policy",
            "sandbox; default-src 'none'; img-src 'self'; media-src 'self'",
        )
        .assert_download("list.txt");
    Ok(())
}

#[laravel::test(app = app_with_models)]
async fn my_notes_save_and_the_trash_round_trips(app: Application) -> laravel::Result<()> {
    let _disk = laravel::storage::fake("local")?;
    let embeddings = ai::fake_embeddings();
    let _http = client::fake().with(CHAT, catalog("Plants", &["garden"]));
    let user = support::enrolled_operator().await?;
    let note = notes::capture_text("Water the fern on Sundays.", "p.txt", None, None).await?;

    app.put(format!("/notes/{}/mine", note.id))
        .acting_as(&user)
        .with_session(support::passed_session())
        .form(json!({ "user_notes": "balcony fern" }))
        .await
        .assert_redirect();
    assert_eq!(
        Note::find(note.id).await?.expect("exists").user_notes.as_deref(),
        Some("balcony fern")
    );
    embeddings.assert_generated(|request| request.contains("balcony fern"));

    app.delete(format!("/notes/{}", note.id))
        .acting_as(&user)
        .with_session(support::passed_session())
        .await
        .assert_redirect_to("/notes");
    assert!(Note::find(note.id).await?.expect("still there").deleted_at.is_some());
    assert!(
        search::notes("fern", None, 5).await?.is_empty(),
        "trashed notes leave search"
    );

    app.post(format!("/notes/{}/restore", note.id))
        .acting_as(&user)
        .with_session(support::passed_session())
        .await
        .assert_redirect();
    assert!(Note::find(note.id).await?.expect("still there").deleted_at.is_none());
    Ok(())
}
