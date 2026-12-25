mod support;

use std::sync::Arc;

use app::models::{Note, NotePacket, Priority, Task, TaskStatus, WaDirection, WaStatus, WhatsAppMessage};
use app::whatsapp::client::{ApiError, Cloud, FakeWhatsApp, Graph, Outbound};
use app::whatsapp::{self, Outgoing, cards, webhook};
use laravel::db;
use laravel::http::client;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};
use support::*;

const SECRET: &str = "test-app-secret";
const VERIFY: &str = "test-verify-token";
const OWNER: &str = "15550100123";
const STRANGER: &str = "15550100188";

fn app_with_whatsapp() -> Application {
    app::testing::configure()
        .with_env("WHATSAPP_PHONE_NUMBER_ID", "100200300")
        .with_env("WHATSAPP_ACCESS_TOKEN", "test-access-token")
        .with_env("WHATSAPP_APP_SECRET", SECRET)
        .with_env("WHATSAPP_VERIFY_TOKEN", VERIFY)
        .with_env("WHATSAPP_OWNER_NUMBER", "+1 555 0100 123")
        .create()
}

fn fake(app: &Application) -> Arc<FakeWhatsApp> {
    let fake = Arc::new(FakeWhatsApp::new());
    app.swap_as(Arc::clone(&fake) as Arc<dyn Cloud>);
    fake
}

fn envelope(value: Value) -> Value {
    json!({
        "object": "whatsapp_business_account",
        "entry": [{ "id": "1", "changes": [{ "field": "messages", "value": value }] }],
    })
}

fn messages(items: Vec<Value>) -> Value {
    envelope(json!({ "messaging_product": "whatsapp", "messages": items }))
}

fn text(wamid: &str, from: &str, body: &str, at: Timestamp) -> Value {
    json!({
        "from": from, "id": wamid, "timestamp": at.as_second().to_string(),
        "type": "text", "text": { "body": body },
    })
}

fn tap(wamid: &str, card: &str, id: &str, title: &str) -> Value {
    json!({
        "from": OWNER, "id": wamid, "timestamp": Timestamp::now().as_second().to_string(),
        "type": "interactive", "context": { "from": "15550100999", "id": card },
        "interactive": { "type": "button_reply", "button_reply": { "id": id, "title": title } },
    })
}

fn image(wamid: &str, media: &str, caption: &str) -> Value {
    json!({
        "from": OWNER, "id": wamid, "timestamp": Timestamp::now().as_second().to_string(),
        "type": "image", "image": { "id": media, "mime_type": "image/jpeg", "caption": caption },
    })
}

#[derive(db::FromRow)]
struct RawBody {
    body: String,
}

async fn post(app: &Application, body: &Value) -> TestResponse {
    let raw = body.to_string();
    app.post("/api/whatsapp/webhook")
        .header("content-type", "application/json")
        .header("x-hub-signature-256", webhook::sign(SECRET, raw.as_bytes()))
        .body(raw)
        .await
}

/// The owner writes, which opens the window.
async fn owner_writes(app: &Application, wamid: &str, body: &str) {
    post(app, &messages(vec![text(wamid, OWNER, body, Timestamp::now())]))
        .await
        .assert_ok();
}

async fn by_wamid(wamid: &str) -> laravel::Result<WhatsAppMessage> {
    Ok(WhatsAppMessage::query()
        .filter(WhatsAppMessage::wamid.eq(wamid))
        .first()
        .await?
        .expect("message stored"))
}

async fn outbound() -> laravel::Result<Vec<WhatsAppMessage>> {
    WhatsAppMessage::query()
        .filter(WhatsAppMessage::direction.eq(WaDirection::Out))
        .order_by(WhatsAppMessage::id)
        .get()
        .await
}

#[laravel::test]
async fn the_webhook_is_closed_until_whatsapp_is_set_up(app: Application) {
    app.get("/api/whatsapp/webhook?hub.mode=subscribe&hub.verify_token=x&hub.challenge=1")
        .await
        .assert_status(403);
    post(&app, &messages(vec![])).await.assert_status(404);
}

#[laravel::test(app = app_with_whatsapp)]
async fn meta_verifies_the_address_with_the_token(app: Application) {
    let response = app
        .get(format!(
            "/api/whatsapp/webhook?hub.mode=subscribe&hub.verify_token={VERIFY}&hub.challenge=1158201444"
        ))
        .await;
    assert_eq!(response.status(), 200);
    assert_eq!(response.text(), "1158201444");
    app.get("/api/whatsapp/webhook?hub.mode=subscribe&hub.verify_token=wrong&hub.challenge=1")
        .await
        .assert_status(403);
}

#[laravel::test(app = app_with_whatsapp)]
async fn only_signed_bodies_are_read(app: Application) -> laravel::Result<()> {
    fake(&app);
    let body = messages(vec![text("wamid.in.1", OWNER, "Hello", Timestamp::now())]).to_string();
    app.post("/api/whatsapp/webhook")
        .header("content-type", "application/json")
        .header("x-hub-signature-256", webhook::sign("wrong-secret", body.as_bytes()))
        .body(body.clone())
        .await
        .assert_status(401);
    app.post("/api/whatsapp/webhook")
        .header("content-type", "application/json")
        .body(body)
        .await
        .assert_status(401);
    assert_eq!(WhatsAppMessage::query().count().await?, 0);
    Ok(())
}

#[laravel::test(app = app_with_whatsapp)]
async fn an_inbound_message_is_stored_once_and_marked_read(app: Application) -> laravel::Result<()> {
    let fake = fake(&app);
    let body = messages(vec![
        text("wamid.in.1", OWNER, "Hello Anaya", Timestamp::now()),
        text("wamid.in.2", STRANGER, "Who is this?", Timestamp::now()),
    ]);
    let first: Value = post(&app, &body).await.assert_ok().json();
    assert_eq!(first["stored"], 1, "the stranger is dropped");
    let again: Value = post(&app, &body).await.assert_ok().json();
    assert_eq!(again["stored"], 0, "Meta's retry lands once");

    assert_eq!(WhatsAppMessage::query().count().await?, 1);
    let message = by_wamid("wamid.in.1").await?;
    assert_eq!(message.direction, WaDirection::In);
    assert_eq!(message.peer, OWNER);
    assert_eq!(message.body.as_str(), "Hello Anaya");
    assert_eq!(message.status, WaStatus::Processed);
    let raw: Vec<RawBody> = db::table("whatsapp_messages").get().await?;
    assert_ne!(raw[0].body, "Hello Anaya", "the body is encrypted at rest");
    assert_eq!(fake.read(), vec!["wamid.in.1"]);
    assert!(fake.sent().is_empty(), "plain text gets no answer");
    assert!(whatsapp::window().await?.open);
    Ok(())
}

#[laravel::test(app = app_with_whatsapp)]
async fn commands_answer_in_the_thread(app: Application) -> laravel::Result<()> {
    let fake = fake(&app);
    owner_writes(&app, "wamid.in.1", "/status").await;
    let sent = fake.sent();
    assert_eq!(sent.len(), 1);
    assert!(
        sent[0].text().starts_with("WhatsApp is open until"),
        "{}",
        sent[0].text()
    );
    assert_eq!(sent[0].reply_to.as_deref(), Some("wamid.in.1"));
    assert_eq!(sent[0].to, OWNER);
    Ok(())
}

#[laravel::test(app = app_with_whatsapp)]
async fn a_card_inside_the_window_routes_its_button_to_the_task(app: Application) -> laravel::Result<()> {
    let fake = fake(&app);
    let user = operator().await?;
    let mut task = app::tasks::create(
        user.id,
        app::tasks::Draft {
            title: "Renew the parking permit".into(),
            notes: None,
            due_at: None,
            priority: Priority::P2,
        },
    )
    .await?;
    owner_writes(&app, "wamid.in.1", "hi").await;

    let card = cards::task_reminder(&task);
    let sent = whatsapp::send(card).await?.expect("WhatsApp is on");
    assert_eq!(sent.status, WaStatus::Sent);
    assert_eq!(sent.card_kind.as_deref(), Some("task"));
    let card_wamid = sent.wamid.clone().unwrap();
    let Outbound::Buttons { buttons, .. } = &fake.sent()[0].message else {
        panic!("a card goes as buttons");
    };
    assert_eq!(buttons[0].id, format!("task:{}:done", task.id));

    // A tap on a button Anaya never sent does nothing.
    post(
        &app,
        &messages(vec![tap("wamid.in.2", "wamid.other", "task:999:done", "Done")]),
    )
    .await
    .assert_ok();
    assert!(fake.sent()[1].text().contains("expired"));

    post(
        &app,
        &messages(vec![tap(
            "wamid.in.3",
            &card_wamid,
            &format!("task:{}:done", task.id),
            "Done",
        )]),
    )
    .await
    .assert_ok();
    task = Task::find(task.id).await?.unwrap();
    assert_eq!(task.status, TaskStatus::Done);
    let reply = fake.sent().last().cloned().unwrap();
    assert_eq!(reply.text(), "Done: Renew the parking permit");
    assert_eq!(reply.reply_to.as_deref(), Some("wamid.in.3"));
    assert_eq!(by_wamid("wamid.in.3").await?.status, WaStatus::Processed);
    Ok(())
}

#[laravel::test(app = app_with_whatsapp)]
async fn outside_the_window_an_alert_goes_as_the_template_and_the_card_waits(app: Application) -> laravel::Result<()> {
    let fake = fake(&app);
    let message = whatsapp::tell(
        "Backups failed twice.",
        vec![app::models::WaButton {
            id: "task:5:done".into(),
            title: "Done".into(),
        }],
    )
    .await
    .expect("recorded");
    assert_eq!(message.status, WaStatus::Held);
    let sent = fake.sent();
    assert_eq!(sent.len(), 1);
    let Outbound::Template { name, param, .. } = &sent[0].message else {
        panic!("outside the window only the template may go");
    };
    assert_eq!(name, "anaya_update");
    assert_eq!(param, "Backups failed twice.");
    let rows = outbound().await?;
    assert_eq!(rows.len(), 2);
    assert!(rows[1].template);
    assert_eq!(rows[1].status, WaStatus::Sent);

    // Not urgent: skipped, nothing sent.
    let quiet = whatsapp::send(Outgoing::new("Daily summary").quiet()).await?.unwrap();
    assert_eq!(quiet.status, WaStatus::SkippedWindow);
    assert_eq!(fake.sent().len(), 1);

    // The owner writes; the held card follows.
    owner_writes(&app, "wamid.in.1", "ok").await;
    let card = WhatsAppMessage::find(message.id).await?.unwrap();
    assert_eq!(card.status, WaStatus::Sent);
    assert!(matches!(fake.sent()[1].message, Outbound::Buttons { .. }));
    Ok(())
}

#[laravel::test(app = app_with_whatsapp)]
async fn a_closed_window_reported_by_meta_falls_back_to_the_template(app: Application) -> laravel::Result<()> {
    let fake = fake(&app);
    // Anaya thinks the window is open, but Meta disagrees.
    owner_writes(&app, "wamid.in.1", "hi").await;
    fake.close_window(true);
    let message = whatsapp::send(Outgoing::new("Power is out.")).await?.unwrap();
    assert!(message.template);
    assert_eq!(message.status, WaStatus::Sent);
    assert!(matches!(fake.sent()[0].message, Outbound::Template { .. }));
    Ok(())
}

#[laravel::test(app = app_with_whatsapp)]
async fn delivery_reports_climb_and_never_fall_back(app: Application) -> laravel::Result<()> {
    fake(&app);
    owner_writes(&app, "wamid.in.1", "hi").await;
    let message = whatsapp::send(Outgoing::new("Hello")).await?.unwrap();
    let wamid = message.wamid.clone().unwrap();
    let report = |status: &str| {
        envelope(json!({ "statuses": [{
            "id": wamid, "status": status, "timestamp": Timestamp::now().as_second().to_string(),
            "recipient_id": OWNER,
        }] }))
    };
    post(&app, &report("read")).await.assert_ok();
    post(&app, &report("delivered")).await.assert_ok();
    assert_eq!(by_wamid(&wamid).await?.status, WaStatus::Read);

    let failed = envelope(json!({ "statuses": [{
        "id": wamid, "status": "failed", "timestamp": "1767225600",
        "errors": [{ "code": 131026, "title": "Message undeliverable" }],
    }] }));
    post(&app, &failed).await.assert_ok();
    let message = by_wamid(&wamid).await?;
    assert_eq!(message.status, WaStatus::Failed);
    assert_eq!(message.error.as_deref(), Some("Message undeliverable (code 131026)"));
    Ok(())
}

#[laravel::test(app = app_with_whatsapp)]
async fn an_album_lands_in_notes_as_one_packet(app: Application) -> laravel::Result<()> {
    let _disk = laravel::storage::fake("local")?;
    let _http = client::fake();
    let fake = fake(&app);
    fake.upload("media-1", vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3], "image/jpeg");
    fake.upload("media-2", vec![0xFF, 0xD8, 0xFF, 0xE0, 4, 5, 6], "image/jpeg");

    post(
        &app,
        &messages(vec![
            image("wamid.in.1", "media-1", "Corner shop receipt"),
            image("wamid.in.2", "media-2", ""),
            image("wamid.in.3", "media-missing", ""),
        ]),
    )
    .await
    .assert_ok();

    assert_eq!(NotePacket::query().count().await?, 1);
    let packet = NotePacket::query().first().await?.unwrap();
    assert_eq!(packet.title, "Corner shop receipt");
    let notes = Note::query().order_by(Note::id).get().await?;
    assert_eq!(notes.len(), 2);
    assert!(notes.iter().all(|note| note.packet_id == Some(packet.id)));
    assert_eq!(notes[0].user_notes.as_deref(), Some("Corner shop receipt"));

    let first = by_wamid("wamid.in.1").await?;
    assert_eq!(first.status, WaStatus::Processed);
    assert_eq!(first.media_info().unwrap().note_id, Some(notes[0].id));
    let missing = by_wamid("wamid.in.3").await?;
    assert_eq!(missing.status, WaStatus::Processed);
    assert!(missing.media_info().unwrap().skipped.is_some());

    let replies: Vec<String> = fake.sent().iter().map(|sent| sent.text()).collect();
    assert_eq!(replies, vec!["Saved to Notes: 2 items in one packet. 1 skipped."]);
    Ok(())
}

#[laravel::test(app = app_with_whatsapp)]
async fn a_voice_note_is_kept(app: Application) -> laravel::Result<()> {
    let _disk = laravel::storage::fake("local")?;
    let fake = fake(&app);
    fake.upload("voice-1", b"OggS-voice".to_vec(), "audio/ogg");
    let voice = json!({
        "from": OWNER, "id": "wamid.in.1", "timestamp": Timestamp::now().as_second().to_string(),
        "type": "audio", "audio": { "id": "voice-1", "mime_type": "audio/ogg; codecs=opus", "voice": true },
    });
    post(&app, &messages(vec![voice])).await.assert_ok();

    let message = by_wamid("wamid.in.1").await?;
    assert_eq!(message.kind, "voice");
    let media = message.media_info().unwrap();
    let path = media.storage_path.expect("saved");
    assert!(path.starts_with("whatsapp/voice/") && path.ends_with(".ogg"), "{path}");
    assert_eq!(laravel::storage::get(&path).await?, b"OggS-voice".to_vec());
    assert_eq!(media.size_bytes, Some(10));
    assert!(fake.sent()[0].text().starts_with("Voice note saved."));
    Ok(())
}

#[laravel::test(app = app_with_whatsapp)]
async fn a_reminder_goes_once_before_the_window_closes(app: Application) -> laravel::Result<()> {
    let fake = fake(&app);
    let opened = Timestamp::now() - 23.hours() - 40.minutes();
    post(&app, &messages(vec![text("wamid.in.1", OWNER, "hi", opened)]))
        .await
        .assert_ok();

    whatsapp::remind_window().await?;
    whatsapp::remind_window().await?;
    let sent = fake.sent();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].text().contains("Reply with anything now"), "{}", sent[0].text());
    let rows = outbound().await?;
    assert_eq!(rows[0].alert.as_deref(), Some("window_reminder_30"));

    app::settings::put("whatsapp.window_reminders", &json!(false), None).await?;
    db::query!("DELETE FROM whatsapp_messages WHERE direction = 'out'")
        .update()
        .await?;
    whatsapp::remind_window().await?;
    assert_eq!(fake.sent().len(), 1, "reminders are off");
    Ok(())
}

#[laravel::test(app = app_with_whatsapp)]
async fn alerts_turned_off_send_nothing(app: Application) -> laravel::Result<()> {
    let fake = fake(&app);
    app::settings::put("whatsapp.enabled", &json!(false), None).await?;
    assert!(whatsapp::tell("Anything", vec![]).await.is_none());
    assert!(fake.sent().is_empty());
    assert_eq!(WhatsAppMessage::query().count().await?, 0);
    Ok(())
}

#[laravel::test(app = app_with_whatsapp)]
async fn a_failed_send_keeps_the_error(app: Application) -> laravel::Result<()> {
    let fake = fake(&app);
    owner_writes(&app, "wamid.in.1", "hi").await;
    fake.fail(Some(ApiError::new(401, Some(190), "Error validating access token")));
    let message = whatsapp::send(Outgoing::new("Hello")).await?.unwrap();
    assert_eq!(message.status, WaStatus::Failed);
    assert_eq!(
        message.error.as_deref(),
        Some("Error validating access token (code 190)")
    );
    Ok(())
}

#[laravel::test(app = app_with_whatsapp)]
async fn the_purge_drops_old_messages(app: Application) -> laravel::Result<()> {
    fake(&app);
    owner_writes(&app, "wamid.in.1", "old").await;
    owner_writes(&app, "wamid.in.2", "new").await;
    let old = Timestamp::now() - (31 * 24).hours();
    db::query!("UPDATE whatsapp_messages SET created_at = {old} WHERE wamid = 'wamid.in.1'")
        .update()
        .await?;
    assert_eq!(whatsapp::purge().await?, 1);
    assert_eq!(WhatsAppMessage::query().count().await?, 1);
    Ok(())
}

#[laravel::test(app = app_with_whatsapp)]
async fn the_log_and_settings_pages_show_the_conversation(app: Application) -> laravel::Result<()> {
    let fake = fake(&app);
    let user = enrolled_operator().await?;
    owner_writes(&app, "wamid.in.1", "/status").await;

    app.get("/whatsapp")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("WhatsApp/Index")
        .equals("configured", true)
        .equals("window.open", true)
        .equals("pagination.total", 2)
        .equals("messages.0.direction", "out")
        .equals("messages.1.body", "/status")
        .equals("messages.1.status", "processed");

    app.get("/whatsapp?direction=in")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .equals("pagination.total", 1);

    app.get("/settings/whatsapp")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .component("Settings/WhatsApp")
        .equals("configured", true)
        .equals("owner", "•••••••0123")
        .equals("settings.enabled", true)
        .equals("reminderLeads", json!([60, 30]));

    app.post("/settings/whatsapp/test")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect()
        .assert_session_has("status", "Sent. Check your phone.");
    assert_eq!(fake.sent().last().unwrap().text(), "Anaya can reach you on WhatsApp.");

    fake.close_window(true);
    app.post("/settings/whatsapp/test")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect()
        .assert_session_has(
            "error",
            "WhatsApp is closed. Send any message to the Anaya number first, then try again.",
        );
    Ok(())
}

#[laravel::test]
async fn the_test_button_explains_what_is_missing(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    app.post("/settings/whatsapp/test")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect()
        .assert_session_has(
            "error",
            "Not set up yet. Set WHATSAPP_PHONE_NUMBER_ID, WHATSAPP_ACCESS_TOKEN, WHATSAPP_APP_SECRET, WHATSAPP_VERIFY_TOKEN, WHATSAPP_OWNER_NUMBER on the server.",
        );
    Ok(())
}

#[laravel::test(app = app_with_whatsapp)]
async fn the_graph_client_sends_the_cloud_api_shapes(_app: Application) -> laravel::Result<()> {
    let http = client::fake()
        .with(
            "graph.example.test/v21.0/100200300/messages",
            json!({ "messaging_product": "whatsapp", "messages": [{ "id": "wamid.real.1" }] }),
        )
        .with(
            "graph.example.test/v21.0/media-9",
            json!({ "url": "https://media.example.test/file/9", "mime_type": "image/png", "file_size": 3 }),
        )
        .with("media.example.test/*", "abc");
    let graph = Graph::from_config(&whatsapp::config());

    assert_eq!(graph.send_text(OWNER, "Hello").await, Ok("wamid.real.1".to_owned()));
    http.assert_sent(|request| {
        request.url() == "https://graph.example.test/v21.0/100200300/messages"
            && request.has_header("authorization", "Bearer test-access-token")
            && request.data()["text"]["body"] == "Hello"
            && request.data()["to"] == OWNER
    });
    graph.mark_read("wamid.in.1").await.unwrap();
    http.assert_sent(|request| request.data()["status"] == "read" && request.data()["message_id"] == "wamid.in.1");
    let download = graph.download("media-9").await.unwrap();
    assert_eq!(download.bytes, b"abc".to_vec());
    assert_eq!(download.mime.as_deref(), Some("image/png"));
    Ok(())
}

#[laravel::test(app = app_with_whatsapp)]
async fn graph_errors_are_read(_app: Application) -> laravel::Result<()> {
    let _http = client::fake().with(
        "graph.example.test/*",
        client::response()
            .status(400)
            .json(json!({ "error": { "message": "Re-engagement message", "code": 131047 } })),
    );
    let graph = Graph::from_config(&whatsapp::config());
    let error = graph.send_text(OWNER, "Hello").await.unwrap_err();
    assert!(error.window_closed());
    assert_eq!(error.status, 400);
    Ok(())
}

#[laravel::test]
async fn the_seeder_writes_a_fictional_conversation(_app: Application) -> laravel::Result<()> {
    app::seeders::whatsapp().await?;
    let rows = WhatsAppMessage::query().get().await?;
    assert_eq!(rows.len(), 10);
    assert!(rows.iter().all(|row| row.peer == OWNER));
    assert!(
        rows.iter()
            .any(|row| row.status == WaStatus::SkippedWindow && row.wamid.is_none())
    );
    Ok(())
}

#[laravel::test(app = app_with_whatsapp)]
async fn notifications_are_mirrored_to_whatsapp(app: Application) -> laravel::Result<()> {
    use app::push::{self, Notification};
    let fake = fake(&app);
    let user = operator().await?;

    // Outside the window a quiet notification is skipped and does not count as delivered.
    let quiet = Notification::new("Budget at 80%", "Groceries", "/money").tag("money", 1);
    assert_eq!(push::notify(user.id, &quiet).await, 0);
    assert!(fake.sent().is_empty());

    // An urgent one goes as the template.
    let urgent = Notification::new("Power is out", "Since 09:10.", "/power")
        .tag("power-outage", 4)
        .urgent();
    assert_eq!(push::notify(user.id, &urgent).await, 1);
    let first = fake.sent()[0].clone();
    let Outbound::Template { param, .. } = &first.message else {
        panic!("outside the window only the template may go");
    };
    assert!(param.contains("Power is out"));
    let row = outbound().await?.pop().unwrap();
    assert_eq!(row.alert.as_deref(), Some("power"));

    // Inside the window the text carries the title, the body and a link.
    owner_writes(&app, "wamid.in.1", "hi").await;
    assert_eq!(push::notify(user.id, &quiet).await, 1);
    let text = fake.sent().last().unwrap().text();
    assert!(text.starts_with("*Budget at 80%*\nGroceries\n\n"), "{text}");
    assert!(text.ends_with("/money"), "{text}");

    // Browser-only notifications stay off WhatsApp.
    let before = fake.sent().len();
    let test = Notification::new("Anaya", "Test", "/settings").browsers_only();
    assert_eq!(push::notify(user.id, &test).await, 0);
    assert_eq!(fake.sent().len(), before);
    Ok(())
}

#[laravel::test(app = app_with_whatsapp)]
async fn a_task_reminder_reaches_whatsapp_as_a_card(app: Application) -> laravel::Result<()> {
    let fake = fake(&app);
    let user = operator().await?;
    let task = app::tasks::create(
        user.id,
        app::tasks::Draft {
            title: "Call the plumber".into(),
            notes: None,
            due_at: None,
            priority: Priority::P2,
        },
    )
    .await?;
    owner_writes(&app, "wamid.in.1", "hi").await;
    let tz = laravel::time::tz::TimeZone::UTC;
    let notification = app::tasks::reminders::notification(&task, Timestamp::now(), &tz);
    assert_eq!(app::push::notify(user.id, &notification).await, 1);
    let last = fake.sent().last().cloned().unwrap();
    let Outbound::Buttons { body, buttons } = &last.message else {
        panic!("a reminder goes as a card");
    };
    assert!(body.contains("Call the plumber"));
    assert_eq!(buttons[1].id, format!("task:{}:snooze", task.id));
    Ok(())
}
