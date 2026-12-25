mod support;

use std::sync::Arc;

use app::assistant::{self, Channel, brief, coach};
use app::claude::limits::{Kind, Snapshot, Window};
use app::claude::state;
use app::models::{
    AssistantBrief, AssistantMessage, AssistantSession, AssistantStatus, Expense, Note, Priority, Task, TaskSource,
    WaDirection, WhatsAppMessage,
};
use app::tasks::{self, Draft};
use app::whatsapp::client::{Cloud, FakeWhatsApp, Outbound};
use app::whatsapp::webhook;
use laravel::ai;
use laravel::http::client::{self, Request};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};
use support::*;

const CHAT: &str = "openrouter.example.test/api/v1/chat/completions*";
const SECRET: &str = "test-app-secret";
const OWNER: &str = "15550100123";

fn app_with_models() -> Application {
    app::testing::configure()
        .with_env("OPENROUTER_API_KEY", "test-key")
        .create()
}

fn app_with_whatsapp_and_models() -> Application {
    app::testing::configure()
        .with_env("OPENROUTER_API_KEY", "test-key")
        .with_env("WHATSAPP_PHONE_NUMBER_ID", "100200300")
        .with_env("WHATSAPP_ACCESS_TOKEN", "test-access-token")
        .with_env("WHATSAPP_APP_SECRET", SECRET)
        .with_env("WHATSAPP_VERIFY_TOKEN", "test-verify-token")
        .with_env("WHATSAPP_OWNER_NUMBER", "+1 555 0100 123")
        .create()
}

fn reply(text: &str) -> Value {
    json!({
        "id": "r1", "object": "chat.completion", "model": "x",
        "choices": [{ "index": 0, "finish_reason": "stop", "message": { "role": "assistant", "content": text } }],
        "usage": { "prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2 }
    })
}

fn last_user_message(request: &Request) -> String {
    request.data()["messages"]
        .as_array()
        .and_then(|messages| messages.last())
        .map(|message| message["content"].to_string())
        .unwrap_or_default()
}

fn draft(title: &str) -> Draft {
    Draft {
        title: title.to_owned(),
        notes: None,
        due_at: None,
        priority: Priority::P2,
    }
}

async fn ask(user_id: u64, text: &str) -> laravel::Result<AssistantMessage> {
    let turn = assistant::intake(user_id, Channel::Web, text, None)
        .await?
        .expect("the intake takes the turn");
    Ok(AssistantMessage::find(turn.reply.id).await?.expect("the reply exists"))
}

async fn tea_note() -> laravel::Result<Note> {
    create!(Note {
        packet_id: None::<u64>,
        kind: "text",
        title: Some("Green tea brewing".to_owned()),
        source_url: None::<String>,
        original_filename: None::<String>,
        storage_path: None::<String>,
        mime: Some("text/plain".to_owned()),
        size_bytes: 40_i64,
        raw_text: Some("Brew green tea at 80 degrees for two minutes.".to_owned()),
        user_notes: None::<String>,
        status: "ready",
    })
    .await
}

#[laravel::test(app = app_with_models)]
async fn an_answer_cites_only_the_notes_it_was_given(_app: Application) -> laravel::Result<()> {
    let _embeddings = ai::fake_embeddings();
    let user = enrolled_operator().await?;
    let note = tea_note().await?;
    let http = client::fake().with(
        CHAT,
        reply(&format!(
            "Brew it at 80 degrees [[note:{}]] for two minutes [[note:999]].",
            note.id
        )),
    );

    let answer = ask(user.id, "From my notes: green tea brewing").await?;

    assert_eq!(answer.status, AssistantStatus::Done);
    assert_eq!(answer.mode, "notes");
    assert_eq!(
        answer.body,
        format!("Brew it at 80 degrees [[note:{}]] for two minutes.", note.id)
    );
    let sources = answer.sources_value();
    assert_eq!(sources.as_array().map(Vec::len), Some(1));
    assert_eq!(sources[0]["id"], json!(note.id));
    http.assert_sent(|request| last_user_message(request).contains("80 degrees"));
    Ok(())
}

#[laravel::test(app = app_with_models)]
async fn code_and_secrets_never_reach_a_model(_app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let http = client::fake();
    let answer = ask(user.id, "Why does this fail?\n```\nfn main() {}\n```").await?;
    assert_eq!(answer.status, AssistantStatus::Failed);
    assert_eq!(answer.mode, "error");
    assert!(answer.body.contains("looks like code"));
    let answer = ask(user.id, "my key is sk-or-v1-abcdef1234567890, save it").await?;
    assert_eq!(answer.mode, "error");
    http.assert_nothing_sent();
    Ok(())
}

#[laravel::test]
async fn empty_and_long_turns_are_refused(_app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    assert!(assistant::intake(user.id, Channel::Web, "   ", None).await?.is_err());
    let long = "a".repeat(assistant::MAX_CHARS + 1);
    assert!(assistant::intake(user.id, Channel::Web, &long, None).await?.is_err());
    assert_eq!(AssistantMessage::query().count().await?, 0);
    Ok(())
}

#[laravel::test(app = app_with_models)]
async fn a_capture_waits_for_the_owner(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let _http = client::fake().with(
        CHAT,
        reply(r#"{"destination": "task", "title": "Call the plumber", "due_at": null, "priority": "p1"}"#),
    );

    let card = ask(user.id, "Remind me to call the plumber").await?;
    assert_eq!(card.mode, "capture");
    assert_eq!(card.body, "Add to Tasks: Call the plumber?");
    assert_eq!(card.payload_value()["state"], "proposed");
    assert_eq!(
        Task::query().count().await?,
        0,
        "nothing is saved before the owner says so"
    );

    let act = |action: &str| {
        app.post(format!("/assistant/messages/{}/{action}", card.id))
            .acting_as(&user)
            .with_session(passed_session())
    };
    act("switch").await.assert_redirect();
    let switched = AssistantMessage::find(card.id).await?.unwrap();
    assert_eq!(switched.body, "Save to Notes: Call the plumber?");
    act("switch").await.assert_redirect();
    act("confirm").await.assert_redirect();

    let task = Task::query().first().await?.expect("the task was added");
    assert_eq!(task.title, "Call the plumber");
    assert_eq!(task.priority, Priority::P1);
    assert_eq!(task.source_type, TaskSource::Chat);
    let saved = AssistantMessage::find(card.id).await?.unwrap();
    assert_eq!(saved.body, "Added to Tasks: Call the plumber");
    assert_eq!(saved.payload_value()["record"]["id"], json!(task.id));

    act("confirm").await.assert_redirect();
    assert_eq!(Task::query().count().await?, 1, "a second tap saves nothing");
    Ok(())
}

#[laravel::test]
async fn a_typed_spend_is_read_without_a_model(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let http = client::fake();
    let card = ask(user.id, "450 lunch").await?;
    assert_eq!(card.mode, "capture");
    assert_eq!(card.body, "Log in Money: ৳450.00 Lunch?");

    app.post(format!("/assistant/messages/{}/confirm", card.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect();
    let expense = Expense::query().first().await?.expect("the expense was logged");
    assert_eq!(expense.amount_minor, 45_000);
    assert_eq!(expense.status, "logged");
    assert_eq!(expense.origin, "text");
    assert_eq!(expense.note.as_deref(), Some("Lunch"));
    http.assert_nothing_sent();
    Ok(())
}

#[laravel::test]
async fn a_day_plan_applies_and_undoes(app: Application) -> laravel::Result<()> {
    app.travel_to("2027-01-05T10:10:00Z".parse::<Timestamp>().unwrap());
    let user = enrolled_operator().await?;
    let rent = tasks::create(
        user.id,
        Draft {
            priority: Priority::P1,
            ..draft("Pay rent")
        },
    )
    .await?;
    let read = tasks::create(user.id, draft("Read a chapter")).await?;

    let plan = ask(user.id, "Plan my day").await?;
    assert_eq!(plan.mode, "plan", "{}", plan.body);
    assert!(
        plan.body.starts_with("Day plan: 2 blocks.\n10:30-11:15 Pay rent"),
        "{}",
        plan.body
    );
    let said = assistant::act(&mut plan.clone(), "apply").await?;
    assert_eq!(said, "Plan applied to 2 tasks.");
    let rent_after = Task::find(rent.id).await?.unwrap();
    assert_eq!(rent_after.due_at, Some("2027-01-05T11:15:00Z".parse().unwrap()));

    let mut read_now = Task::find(read.id).await?.unwrap();
    tasks::edit(&mut read_now, draft("Read two chapters")).await?;

    let mut applied = AssistantMessage::find(plan.id).await?.unwrap();
    let said = assistant::act(&mut applied, "undo").await?;
    assert_eq!(
        said,
        "Plan undone for 1 task. 1 changed since, so it was left as it is."
    );
    assert_eq!(Task::find(rent.id).await?.unwrap().due_at, None);
    assert_eq!(Task::find(read.id).await?.unwrap().title, "Read two chapters");
    Ok(())
}

#[laravel::test]
async fn brief_me_lists_what_is_due(_app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    tasks::create(
        user.id,
        Draft {
            due_at: Some(laravel::now().timestamp() - 2.hours()),
            ..draft("Renew the parking permit")
        },
    )
    .await?;
    let answer = ask(user.id, "Brief me").await?;
    assert_eq!(answer.mode, "brief");
    assert!(
        answer.body.contains("Overdue (1): Renew the parking permit"),
        "{}",
        answer.body
    );
    assert_eq!(
        AssistantBrief::query().count().await?,
        0,
        "an asked-for brief is only a reply"
    );
    Ok(())
}

#[laravel::test]
async fn the_scheduled_brief_goes_once_a_weekday(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    // Saturday at 10:00 UTC: no brief.
    app.travel_to("2027-01-09T10:00:00Z".parse::<Timestamp>().unwrap());
    assert!(brief::tick().await?.is_none());
    // Monday at 10:00 UTC.
    app.travel_to("2027-01-11T10:00:00Z".parse::<Timestamp>().unwrap());
    let sent = brief::tick().await?.expect("the morning brief goes");
    assert_eq!(sent.kind, "morning");
    assert!(brief::tick().await?.is_none(), "once per day");
    assert_eq!(AssistantBrief::query().count().await?, 1);
    let message = AssistantMessage::find(sent.message_id.unwrap() as u64).await?.unwrap();
    assert_eq!(message.mode, "brief");
    let session = AssistantSession::find(message.session_id).await?.unwrap();
    assert_eq!(session.user_id, user.id);
    Ok(())
}

fn snapshot(used: f64) -> Snapshot {
    let now = laravel::now().timestamp();
    Snapshot {
        ok: true,
        checked_at: Some(now),
        last_ok_at: Some(now),
        windows: vec![Window {
            id: "session".into(),
            label: "Session".into(),
            kind: Kind::Session,
            used,
            resets_at: Some(now + 2.hours()),
        }],
        ..Snapshot::default()
    }
}

#[laravel::test]
async fn the_limit_outlook_reads_the_windows(_app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let answer = ask(user.id, "Limit outlook").await?;
    assert_eq!(answer.mode, "coach");
    assert!(answer.body.contains("not being read yet"));

    state::put(state::LIMITS, &snapshot(40.0)).await?;
    let answer = ask(user.id, "Limit outlook").await?;
    assert!(
        answer.body.starts_with("Session: 40% used, resets in 2h"),
        "{}",
        answer.body
    );
    Ok(())
}

#[laravel::test]
async fn the_coach_warns_once_per_level_and_cycle(_app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    state::put(state::LIMITS, &snapshot(50.0)).await?;
    assert_eq!(coach::watch().await?, 0);
    state::put(state::LIMITS, &snapshot(88.0)).await?;
    assert_eq!(coach::watch().await?, 1);
    assert_eq!(coach::watch().await?, 0, "the same level warns once");
    state::put(state::LIMITS, &snapshot(97.0)).await?;
    assert_eq!(coach::watch().await?, 1, "a higher level warns again");
    let warnings = AssistantMessage::query()
        .filter(AssistantMessage::mode.eq("coach"))
        .count()
        .await?;
    assert_eq!(warnings, 2);
    let session = assistant::open(user.id).await?.expect("the warnings land in a session");
    assert_eq!(session.message_count, 2);
    Ok(())
}

#[laravel::test]
async fn idle_sessions_move_to_the_archive_with_a_title(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let first = ask(user.id, "Brief me").await?;
    let again = ask(user.id, "Brief me").await?;
    assert_eq!(first.session_id, again.session_id, "quick turns share a session");

    app.travel(61.minutes());
    assert_eq!(assistant::sweep().await?, 1);
    let session = AssistantSession::find(first.session_id).await?.unwrap();
    assert!(session.archived_at.is_some());
    assert_eq!(
        session.title.as_deref(),
        Some("Brief me"),
        "no model: the first line names it"
    );

    let next = ask(user.id, "Brief me").await?;
    assert_ne!(next.session_id, first.session_id);
    Ok(())
}

#[laravel::test]
async fn the_page_shows_the_conversation_and_searches_the_archive(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let reply = ask(user.id, "Brief me").await?;

    app.get("/assistant")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Assistant/Index")
        .has_count("sessions", 1)
        .has_count("messages", 2)
        .equals("messages.0.role", "owner")
        .equals("messages.1.mode", "brief")
        .equals("prompts.0", "Brief me");

    app.get("/assistant?q=brief&ask=Hello")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .equals("ask", "Hello")
        .has_count("search.hits", 1)
        .equals("search.hits.0.sessionId", reply.session_id);

    app.post(format!("/assistant/sessions/{}/hide", reply.session_id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect();
    app.get("/assistant")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .has_count("sessions", 0)
        .has_count("messages", 0);
    Ok(())
}

#[laravel::test]
async fn the_page_takes_a_turn_and_another_owner_sees_nothing(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    app.post("/assistant/messages")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "text": "Brief me" }))
        .await
        .assert_redirect();
    let reply = AssistantMessage::query()
        .filter(AssistantMessage::mode.eq("brief"))
        .first()
        .await?
        .expect("the reply is there");

    let mut stranger = create!(app::models::User {
        name: "Someone else",
        email: "someone@example.com",
        password: PASSWORD
    })
    .await?;
    update!(stranger {
        two_factor_secret: SECRET,
        two_factor_confirmed_at: laravel::now()
    })
    .await?;
    app.get(format!("/assistant?session={}", reply.session_id))
        .acting_as(&stranger)
        .with_session(passed_session())
        .await
        .assert_status(404);
    Ok(())
}

#[laravel::test]
async fn a_reply_can_be_saved_to_notes_once(app: Application) -> laravel::Result<()> {
    let _disk = laravel::storage::fake("local")?;
    let user = enrolled_operator().await?;
    let reply = ask(user.id, "Brief me").await?;
    for _ in 0..2 {
        app.post(format!("/assistant/messages/{}/save", reply.id))
            .acting_as(&user)
            .with_session(passed_session())
            .await
            .assert_redirect();
    }
    assert_eq!(Note::query().count().await?, 1);
    Ok(())
}

#[laravel::test]
async fn the_settings_page_shows_the_switches(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    app.get("/settings/assistant")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Settings/Assistant")
        .equals("settings.briefs", true)
        .equals("settings.whatsapp", true);
    Ok(())
}

fn fake_cloud(app: &Application) -> Arc<FakeWhatsApp> {
    let fake = Arc::new(FakeWhatsApp::new());
    app.swap_as(Arc::clone(&fake) as Arc<dyn Cloud>);
    fake
}

async fn webhook(app: &Application, message: Value) {
    let body = json!({
        "object": "whatsapp_business_account",
        "entry": [{ "id": "1", "changes": [{ "field": "messages", "value": {
            "messaging_product": "whatsapp", "messages": [message],
        } }] }],
    })
    .to_string();
    app.post("/api/whatsapp/webhook")
        .header("content-type", "application/json")
        .header("x-hub-signature-256", webhook::sign(SECRET, body.as_bytes()))
        .body(body)
        .await
        .assert_ok();
}

fn text(wamid: &str, body: &str) -> Value {
    json!({
        "from": OWNER, "id": wamid, "timestamp": Timestamp::now().as_second().to_string(),
        "type": "text", "text": { "body": body },
    })
}

#[laravel::test(app = app_with_whatsapp_and_models)]
async fn whatsapp_free_text_is_answered_in_the_thread(app: Application) -> laravel::Result<()> {
    let _embeddings = ai::fake_embeddings();
    let fake = fake_cloud(&app);
    let user = operator().await?;
    let _http = client::fake().with(CHAT, reply("Nothing is due today."));

    webhook(&app, text("wamid.in.1", "What is on today?")).await;

    let sent = fake.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].text(), "Nothing is due today.");
    assert_eq!(sent[0].reply_to.as_deref(), Some("wamid.in.1"));
    let turn = AssistantMessage::query()
        .filter(AssistantMessage::channel.eq("whatsapp"))
        .count()
        .await?;
    assert_eq!(turn, 2);
    let session = assistant::open(user.id).await?.expect("the turn opened a session");
    assert_eq!(session.message_count, 2);
    Ok(())
}

#[laravel::test(app = app_with_whatsapp_and_models)]
async fn a_whatsapp_capture_is_confirmed_with_a_button(app: Application) -> laravel::Result<()> {
    let fake = fake_cloud(&app);
    operator().await?;
    let _http = client::fake().with(
        CHAT,
        reply(r#"{"destination": "task", "title": "Water the plants", "due_at": null, "priority": "p2"}"#),
    );

    webhook(&app, text("wamid.in.1", "Remind me to water the plants")).await;
    let card = fake.sent().last().cloned().expect("the card went out");
    let Outbound::Buttons { buttons, .. } = &card.message else {
        panic!("a capture goes as buttons");
    };
    let confirm = buttons[0].id.clone();
    assert!(
        confirm.starts_with("assistant:") && confirm.ends_with(":confirm"),
        "{confirm}"
    );
    let card_wamid = WhatsAppMessage::query()
        .filter(WhatsAppMessage::direction.eq(WaDirection::Out))
        .filter(WhatsAppMessage::card_kind.eq("assistant"))
        .first()
        .await?
        .and_then(|message| message.wamid)
        .expect("the card has a wamid");

    webhook(
        &app,
        json!({
            "from": OWNER, "id": "wamid.in.2", "timestamp": Timestamp::now().as_second().to_string(),
            "type": "interactive", "context": { "from": "15550100999", "id": card_wamid },
            "interactive": { "type": "button_reply", "button_reply": { "id": confirm, "title": "Save" } },
        }),
    )
    .await;
    let task = Task::query().first().await?.expect("the tap added the task");
    assert_eq!(task.title, "Water the plants");
    assert_eq!(fake.sent().last().unwrap().text(), "Added to Tasks: Water the plants");
    Ok(())
}

#[laravel::test]
async fn the_seeder_writes_a_fictional_conversation(_app: Application) -> laravel::Result<()> {
    operator().await?;
    app::seeders::assistant().await?;
    assert!(AssistantSession::query().count().await? >= 2);
    assert!(
        AssistantMessage::query()
            .filter(AssistantMessage::mode.eq("plan"))
            .count()
            .await?
            >= 1
    );
    Ok(())
}
