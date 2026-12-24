mod support;

use app::models::PushSubscription;
use app::push::{self, Notification};
use base64ct::{Base64UrlUnpadded, Encoding as _};
use laravel::Application;
use laravel::http::client;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use support::*;
use web_push_native::p256::SecretKey;
use web_push_native::p256::elliptic_curve::Generate as _;
use web_push_native::p256::elliptic_curve::sec1::ToSec1Point as _;

const ENDPOINT: &str = "https://push.example.test/send/abc";

fn app_with_push() -> Application {
    let (public, private) = push::generate_keys();
    app::testing::configure()
        .with_env("WEBPUSH_VAPID_PUBLIC_KEY", public)
        .with_env("WEBPUSH_VAPID_PRIVATE_KEY", private)
        .with_env("WEBPUSH_VAPID_SUBJECT", "mailto:owner@example.com")
        .create()
}

/// Keys in the shape a browser's `PushSubscription.toJSON()` reports.
fn browser_keys() -> Value {
    let secret = SecretKey::generate();
    let public = secret.public_key().to_sec1_point(false);
    json!({
        "p256dh": Base64UrlUnpadded::encode_string(public.as_bytes()),
        "auth": Base64UrlUnpadded::encode_string(&[7u8; 16]),
    })
}

async fn subscribed(user_id: u64, endpoint: &str) -> laravel::Result<PushSubscription> {
    let keys = browser_keys();
    create!(PushSubscription {
        user_id: user_id,
        endpoint: endpoint.to_owned(),
        p256dh: keys["p256dh"].as_str().unwrap().to_owned(),
        auth: keys["auth"].as_str().unwrap().to_owned(),
        label: "Firefox on Linux".to_owned(),
    })
    .await
}

#[laravel::test(app = app_with_push)]
async fn a_browser_subscribes_once_and_resubscribing_refreshes_its_keys(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;

    for _ in 0..2 {
        app.post("/push/subscriptions")
            .acting_as(&user)
            .with_session(passed_session())
            .header("user-agent", "Mozilla/5.0 (X11; Linux x86_64) Firefox/140.0")
            .json(json!({ "endpoint": ENDPOINT, "keys": browser_keys() }))
            .await
            .assert_status(201);
    }

    let rows = PushSubscription::query().get().await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].user_id, user.id);
    assert!(rows[0].label.contains("Firefox"));
    Ok(())
}

#[laravel::test(app = app_with_push)]
async fn a_subscription_with_bad_fields_is_refused(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;

    app.post("/push/subscriptions")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "endpoint": "http://insecure.test/x", "keys": { "p256dh": "" } }))
        .await
        .assert_status(422)
        .assert_json_path(
            "errors.endpoint",
            json!(["The browser sent a push address this app can't use."]),
        )
        .assert_json_path("errors.keys", json!(["The browser sent incomplete push keys."]));
    app.assert_database_empty("push_subscriptions").await;
    Ok(())
}

#[laravel::test(app = app_with_push)]
async fn an_endpoint_of_another_account_is_never_taken_over(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let other = create!(app::models::User {
        name: "Someone else",
        email: "else@example.com",
        password: PASSWORD
    })
    .await?;
    subscribed(other.id, ENDPOINT).await?;

    app.post("/push/subscriptions")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "endpoint": ENDPOINT, "keys": browser_keys() }))
        .await
        .assert_status(409);
    assert_eq!(PushSubscription::query().first().await?.unwrap().user_id, other.id);
    Ok(())
}

#[laravel::test]
async fn subscribing_is_refused_when_push_is_off(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;

    app.post("/push/subscriptions")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "endpoint": ENDPOINT, "keys": browser_keys() }))
        .await
        .assert_status(503);

    app.get("/settings/notifications")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .component("Settings/Notifications")
        .equals("publicKey", Value::Null);
    Ok(())
}

#[laravel::test(app = app_with_push)]
async fn unsubscribing_forgets_only_the_owners_browser(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    subscribed(user.id, ENDPOINT).await?;

    app.delete("/push/subscriptions")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "endpoint": ENDPOINT }))
        .await
        .assert_status(204);
    app.assert_database_empty("push_subscriptions").await;
    Ok(())
}

#[laravel::test(app = app_with_push)]
async fn notify_sends_an_encrypted_message_with_a_vapid_signature(_app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    subscribed(user.id, ENDPOINT).await?;
    let http = client::fake().with("push.example.test/*", 201);

    let sent = push::notify(
        user.id,
        &Notification::new("Backups", "Nightly backup failed.", "/backups").tag("backups", 4),
    )
    .await;

    assert_eq!(sent, 1);
    http.assert_sent(|request| {
        request.url() == ENDPOINT
            && request.header("content-encoding") == Some("aes128gcm")
            && request
                .header("authorization")
                .is_some_and(|value| value.starts_with("vapid t="))
            && request.header("ttl") == Some("86400")
    });
    assert!(PushSubscription::query().first().await?.unwrap().last_used_at.is_some());
    Ok(())
}

#[laravel::test(app = app_with_push)]
async fn a_browser_the_push_service_says_is_gone_is_forgotten(_app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    subscribed(user.id, ENDPOINT).await?;
    subscribed(user.id, "https://push.example.test/send/still-here").await?;
    let _http = client::fake().with("*/send/abc", 410).with("*", 201);

    let sent = push::notify(user.id, &Notification::new("Anaya", "Hello", "/")).await;

    assert_eq!(sent, 1);
    let left = PushSubscription::query().get().await?;
    assert_eq!(left.len(), 1);
    assert!(left[0].endpoint.ends_with("still-here"));
    Ok(())
}

#[laravel::test]
async fn notify_sends_nothing_when_push_is_off(_app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    subscribed(user.id, ENDPOINT).await?;
    let http = client::fake();

    assert_eq!(
        push::notify(user.id, &Notification::new("Anaya", "Hello", "/")).await,
        0
    );
    http.assert_nothing_sent();
    Ok(())
}

#[laravel::test(app = app_with_push)]
async fn the_test_button_reports_how_many_browsers_took_it(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    subscribed(user.id, ENDPOINT).await?;
    let _http = client::fake().with("*", 201);

    app.post("/settings/notifications/test")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect()
        .assert_session_has("status", "Sent to 1 browser.");
    Ok(())
}

#[laravel::test(app = app_with_push)]
async fn settings_lists_and_removes_browsers(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let browser = subscribed(user.id, ENDPOINT).await?;

    app.get("/settings/notifications")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .has("publicKey")
        .has_count("browsers", 1)
        .equals("browsers.0.label", "Firefox on Linux")
        .missing("browsers.0.endpoint");

    app.delete(format!("/settings/notifications/browsers/{}", browser.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect();
    app.assert_database_empty("push_subscriptions").await;
    Ok(())
}

#[laravel::test]
async fn the_vapid_command_prints_env_lines(app: Application) -> laravel::Result<()> {
    app.command("push:vapid")
        .await
        .assert_successful()
        .assert_output_contains("WEBPUSH_VAPID_PUBLIC_KEY=")
        .assert_output_contains("WEBPUSH_VAPID_PRIVATE_KEY=");
    Ok(())
}
