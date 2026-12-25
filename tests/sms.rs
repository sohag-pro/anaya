mod support;

use app::models::{Expense, PushSubscription, SmsClass, SmsMessage};
use app::push;
use base64ct::{Base64UrlUnpadded, Encoding as _};
use laravel::db;
use laravel::http::client;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};
use support::*;
use web_push_native::p256::SecretKey;
use web_push_native::p256::elliptic_curve::Generate as _;
use web_push_native::p256::elliptic_curve::sec1::ToSec1Point as _;

const TOKEN: &str = "test-sms-token";
const ENDPOINT: &str = "https://push.example.test/send/sms";
const OTP: &str = "483920 is your Example Shop verification code. It expires in 5 minutes.";

fn app_with_token() -> Application {
    app::testing::configure().with_env("SMS_INGEST_TOKEN", TOKEN).create()
}

fn app_with_push() -> Application {
    let (public, private) = push::generate_keys();
    app::testing::configure()
        .with_env("SMS_INGEST_TOKEN", TOKEN)
        .with_env("WEBPUSH_VAPID_PUBLIC_KEY", public)
        .with_env("WEBPUSH_VAPID_PRIVATE_KEY", private)
        .with_env("WEBPUSH_VAPID_SUBJECT", "mailto:owner@example.com")
        .create()
}

async fn subscribed(user_id: u64) -> laravel::Result<PushSubscription> {
    let secret = SecretKey::generate();
    let public = secret.public_key().to_sec1_point(false);
    create!(PushSubscription {
        user_id: user_id,
        endpoint: ENDPOINT.to_owned(),
        p256dh: Base64UrlUnpadded::encode_string(public.as_bytes()),
        auth: Base64UrlUnpadded::encode_string(&[7u8; 16]),
        label: "Firefox on Linux".to_owned(),
    })
    .await
}

/// A fictional card purchase in the City Bank card shape, dated today.
fn card_sms() -> String {
    let now = Timestamp::now().to_zoned_datetime(laravel::time::tz::TimeZone::UTC);
    format!(
        "14:05 {}\nBDT 450.00 purchased at SAMPLE CAFE\nCARD NO: 4xx***1xx\nCurrent Balance BDT 12,345.67\nCity Bank",
        now.strftime("%d-%b-%y")
    )
}

async fn send(app: &Application, body: Value) -> Value {
    app.post("/api/sms/ingest")
        .header("authorization", format!("Bearer {TOKEN}"))
        .json(body)
        .await
        .assert_ok()
        .json()
}

async fn only_message() -> laravel::Result<SmsMessage> {
    Ok(SmsMessage::query().first().await?.expect("the SMS is stored"))
}

#[laravel::test]
async fn ingest_is_refused_until_a_token_is_set(app: Application) {
    app.post("/api/sms/ingest")
        .header("authorization", "Bearer anything")
        .json(json!({ "text": "Hello" }))
        .await
        .assert_status(401);
}

#[laravel::test(app = app_with_token)]
async fn ingest_checks_the_token_and_the_body(app: Application) -> laravel::Result<()> {
    app.post("/api/sms/ingest")
        .header("authorization", "Bearer wrong")
        .json(json!({ "text": "Hello" }))
        .await
        .assert_status(401);
    app.post("/api/sms/ingest")
        .json(json!({ "text": "Hello" }))
        .await
        .assert_status(401);
    app.post("/api/sms/ingest")
        .header("authorization", format!("Bearer {TOKEN}"))
        .json(json!({ "from": "EXAMPLE" }))
        .await
        .assert_status(422);
    assert_eq!(SmsMessage::query().count().await?, 0);
    Ok(())
}

#[laravel::test(app = app_with_token)]
async fn a_retried_sms_is_stored_once(app: Application) -> laravel::Result<()> {
    let body = json!({
        "from": "EXAMPLE",
        "text": "Flash sale! 50% off everything this weekend.",
        "sentStamp": 1_767_225_600_000_i64,
        "receivedStamp": "1767225601000",
        "sim": "SIM1",
        "battery": 85,
        "power": "false",
        "network": "Wi-Fi",
    });
    let first = send(&app, body.clone()).await;
    assert_eq!(first["ok"], true);
    assert!(first.get("duplicate").is_none());
    let again = send(&app, body).await;
    assert_eq!(again, json!({ "ok": true, "duplicate": true, "id": first["id"] }));

    let message = only_message().await?;
    assert_eq!(SmsMessage::query().count().await?, 1);
    assert_eq!(message.classification, SmsClass::Ignored);
    assert_eq!(message.battery, Some(85));
    assert_eq!(message.sim.as_deref(), Some("SIM1"));
    assert_eq!(
        message.sent_at,
        Some(Timestamp::from_millisecond(1_767_225_600_000).unwrap())
    );
    // The body is ciphertext at rest.
    let raw = db::query!("SELECT body FROM sms_messages").select_one().await?.unwrap();
    let stored: String = raw.try_get("body")?;
    assert!(!stored.contains("Flash sale"));
    assert_eq!(message.body.as_str(), "Flash sale! 50% off everything this weekend.");
    Ok(())
}

#[laravel::test(app = app_with_token)]
async fn a_bank_sms_becomes_a_pending_expense(app: Application) -> laravel::Result<()> {
    send(&app, json!({ "from": "CityBank", "text": card_sms(), "sentStamp": 1 })).await;

    let message = only_message().await?;
    assert_eq!(message.classification, SmsClass::Expense);
    let expense = Expense::query().first().await?.expect("an expense is created");
    assert_eq!(message.routing().expense_ids, vec![expense.id]);
    assert_eq!(expense.status, "pending");
    assert_eq!(expense.origin, "sms");
    assert_eq!(expense.channel, "sms");
    assert_eq!(expense.parser.as_deref(), Some("city_card"));
    assert_eq!(expense.amount_minor, 45_000);
    assert_eq!(expense.amount_bdt_minor, Some(45_000));
    assert!(expense.dedupe_hash.is_some());
    assert!(expense.payment_source_id.is_some());
    let text = expense.source_text.clone().unwrap_or_default();
    assert!(!text.contains("12,345.67"), "the balance is redacted");

    // The same SMS sent again later is a new row but the same expense.
    send(&app, json!({ "from": "CityBank", "text": card_sms(), "sentStamp": 2 })).await;
    assert_eq!(Expense::query().count().await?, 1);
    Ok(())
}

#[laravel::test(app = app_with_token)]
async fn a_bank_sms_no_template_reads_is_ignored_and_marked(app: Application) -> laravel::Result<()> {
    let old = "14:05 03-Jan-20\nBDT 450.00 purchased at SAMPLE CAFE\nCARD NO: 4xx***1xx\nCity Bank";
    send(&app, json!({ "from": "CityBank", "text": old })).await;
    let message = only_message().await?;
    assert_eq!(message.classification, SmsClass::Ignored);
    assert!(message.routing().recognized_unparsed);
    assert_eq!(Expense::query().count().await?, 0);
    Ok(())
}

#[laravel::test(app = app_with_push)]
async fn a_code_is_pushed_once(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    subscribed(user.id).await?;
    let http = client::fake().with("push.example.test/*", 201);

    send(&app, json!({ "from": "EXAMPLE", "text": OTP })).await;
    let mut message = only_message().await?;
    assert_eq!(message.classification, SmsClass::Otp);
    let outcome = message.routing();
    assert_eq!(outcome.web_push_sent, Some(true));
    assert_eq!(outcome.otp_delivery.as_deref(), Some("push"));
    http.assert_sent_count(1);

    // A retry after the push leg but before delivery finished does not push again.
    let mut unfinished = outcome.clone();
    unfinished.otp_delivery = None;
    update!(message {
        outcome: Some(laravel::db::Json(unfinished))
    })
    .await?;
    let message = only_message().await?;
    assert_eq!(app::sms::route::route(message).await?, SmsClass::Otp);
    http.assert_sent_count(1);
    assert_eq!(only_message().await?.routing().otp_delivery.as_deref(), Some("push"));
    Ok(())
}

#[laravel::test(app = app_with_token)]
async fn a_code_is_not_pushed_when_the_setting_is_off(app: Application) -> laravel::Result<()> {
    app::settings::put("sms.otp_push", &json!(false), None).await?;
    send(&app, json!({ "from": "EXAMPLE", "text": OTP })).await;
    let message = only_message().await?;
    assert_eq!(message.classification, SmsClass::Otp);
    assert_eq!(message.routing().otp_delivery.as_deref(), Some("disabled"));
    assert_eq!(message.routing().web_push_sent, None);
    Ok(())
}

#[laravel::test(app = app_with_token)]
async fn the_purge_keeps_codes_briefly_and_the_rest_longer(app: Application) -> laravel::Result<()> {
    send(&app, json!({ "from": "A", "text": OTP })).await;
    send(&app, json!({ "from": "B", "text": "Flash sale this weekend." })).await;
    send(&app, json!({ "from": "C", "text": "Your parcel is on its way." })).await;
    let three_days = Timestamp::now() - 72.hours();
    let a_year = Timestamp::now() - (365 * 24).hours();
    db::query!("UPDATE sms_messages SET created_at = {three_days} WHERE sender IN ('A', 'B')")
        .update()
        .await?;
    db::query!("UPDATE sms_messages SET created_at = {a_year} WHERE sender = 'C'")
        .update()
        .await?;

    assert_eq!(app::sms::purge().await?, 2);
    let left = SmsMessage::query().get().await?;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].sender.as_deref(), Some("B"));
    Ok(())
}

#[laravel::test(app = app_with_token)]
async fn the_log_lists_and_filters_messages(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    send(&app, json!({ "from": "EXAMPLE", "text": OTP })).await;
    send(&app, json!({ "from": "SHOP", "text": "Flash sale this weekend." })).await;

    app.get("/sms")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Sms/Index")
        .equals("configured", true)
        .equals("pagination.total", 2)
        .equals("messages.0.sender", "SHOP")
        .equals("messages.1.classification", "otp");

    app.get("/sms?class=otp")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .equals("pagination.total", 1)
        .equals("messages.0.body", OTP);

    app.get("/sms?q=sho")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .equals("pagination.total", 1)
        .equals("messages.0.sender", "SHOP");

    app.get("/settings/sms")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .component("Settings/Sms")
        .equals("settings.otp_push", true);
    Ok(())
}

#[laravel::test]
async fn the_seeder_routes_its_messages(_app: Application) -> laravel::Result<()> {
    app::seeders::sms().await?;
    let classes: Vec<SmsClass> = SmsMessage::query()
        .order_by(SmsMessage::id)
        .get()
        .await?
        .iter()
        .map(|message| message.classification)
        .collect();
    assert_eq!(
        classes,
        vec![
            SmsClass::Expense,
            SmsClass::Expense,
            SmsClass::Otp,
            SmsClass::Ignored,
            SmsClass::Ignored
        ]
    );
    assert_eq!(Expense::query().count().await?, 2);
    Ok(())
}
