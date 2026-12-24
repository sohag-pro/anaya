mod support;

use app::models::{AlertKind, PushSubscription, UptimeEvent, UptimeMonitor};
use app::push;
use app::uptime::{self, digest};
use base64ct::{Base64UrlUnpadded, Encoding as _};
use laravel::Application;
use laravel::http::client;
use laravel::model::create;
use serde_json::{Value, json};
use support::*;
use web_push_native::p256::SecretKey;
use web_push_native::p256::elliptic_curve::Generate as _;
use web_push_native::p256::elliptic_curve::sec1::ToSec1Point as _;

const MONITORS: &str = "status.example.test/api/monitor/get-list*";
const TIMELINE: &str = "status.example.test/api/monitor-status-timeline/get-list*";

fn app_with_oneuptime() -> Application {
    let (public, private) = push::generate_keys();
    app::testing::configure()
        .with_env("ONEUPTIME_URL", "https://status.example.test/")
        .with_env("ONEUPTIME_PROJECT_ID", "project-1")
        .with_env("ONEUPTIME_API_KEY", "key-1")
        .with_env("WEBPUSH_VAPID_PUBLIC_KEY", public)
        .with_env("WEBPUSH_VAPID_PRIVATE_KEY", private)
        .create()
}

fn monitor(id: &str, name: &str, status: &str) -> Value {
    json!({
        "_id": id,
        "name": name,
        "monitorType": "Website",
        "monitorSteps": { "_type": "MonitorSteps", "value": { "monitorStepsInstanceArray": [
            { "_type": "MonitorStep", "value": { "monitorDestination": { "_type": "URL", "value": format!("https://{name}.example.com/health") } } }
        ] } },
        "currentMonitorStatus": {
            "name": status,
            "isOperationalState": status == "Operational",
            "isOfflineState": status == "Offline",
        },
    })
}

fn event(id: &str, monitor: &str, status: &str, starts: &str, ends: Option<&str>) -> Value {
    json!({
        "_id": id,
        "monitorId": { "_type": "ObjectID", "value": monitor },
        "startsAt": { "_type": "DateTime", "value": starts },
        "endsAt": ends.map(|ends| json!({ "_type": "DateTime", "value": ends })),
        "updatedAt": ends.unwrap_or(starts),
        "monitorStatus": {
            "name": status,
            "isOperationalState": status == "Operational",
            "isOfflineState": status == "Offline",
        },
    })
}

fn page(rows: Vec<Value>) -> Value {
    json!({ "count": rows.len(), "data": rows })
}

async fn kind(external: &str) -> laravel::Result<Option<AlertKind>> {
    Ok(UptimeEvent::query()
        .filter(UptimeEvent::external_id.eq(external))
        .first()
        .await?
        .expect("event")
        .alert_kind)
}

#[laravel::test(app = app_with_oneuptime)]
async fn the_first_sync_is_silent_and_later_changes_are_flagged(_app: Application) -> laravel::Result<()> {
    let first = page(vec![event("e1", "m1", "Operational", "2027-01-01T00:00:00.000Z", None)]);
    let outage = page(vec![
        event(
            "e1",
            "m1",
            "Operational",
            "2027-01-01T00:00:00.000Z",
            Some("2027-01-10T10:00:00.000Z"),
        ),
        event("e2", "m1", "Offline", "2027-01-10T10:00:00.000Z", None),
    ]);
    let recovery = page(vec![
        event(
            "e2",
            "m1",
            "Offline",
            "2027-01-10T10:00:00.000Z",
            Some("2027-01-10T10:20:00.000Z"),
        ),
        event("e3", "m1", "Operational", "2027-01-10T10:20:00.000Z", None),
        event(
            "e4",
            "m1",
            "Degraded",
            "2027-01-10T11:00:00.000Z",
            Some("2027-01-10T11:02:00.000Z"),
        ),
    ]);
    let http = client::fake()
        .with(MONITORS, page(vec![monitor("m1", "web", "Operational")]))
        .with(
            TIMELINE,
            client::sequence()
                .push(first)
                .push(outage)
                .push(recovery)
                .when_empty(page(vec![])),
        );

    let counts = uptime::sync().await?.expect("first sync");
    assert_eq!((counts.monitors, counts.events, counts.flagged), (1, 1, 0));
    assert_eq!(kind("e1").await?, None);
    http.assert_sent(|request| {
        request.header("ApiKey") == Some("key-1") && request.header("projectid") == Some("project-1")
    });

    uptime::sync().await?.expect("second sync");
    assert_eq!(kind("e2").await?, Some(AlertKind::Down));

    uptime::sync().await?.expect("third sync");
    assert_eq!(kind("e3").await?, Some(AlertKind::Up));
    assert_eq!(kind("e4").await?, Some(AlertKind::Blip));

    let web = UptimeMonitor::query().first().await?.unwrap();
    assert_eq!(web.status_since, Some("2027-01-10T10:20:00Z".parse().unwrap()));
    assert_eq!(uptime::domain(&web), "example.com");
    // Later syncs only ask for rows changed since the cursor, less a small overlap.
    http.assert_sent(|request| {
        request.url().contains("timeline")
            && String::from_utf8_lossy(request.body()).contains("2027-01-10T09:58:00.000Z")
    });
    Ok(())
}

#[laravel::test(app = app_with_oneuptime)]
async fn monitors_gone_from_oneuptime_leave_but_an_empty_list_never_wipes(_app: Application) -> laravel::Result<()> {
    let _http = client::fake()
        .with(
            MONITORS,
            client::sequence()
                .push(page(vec![
                    monitor("m1", "web", "Operational"),
                    monitor("m2", "api", "Offline"),
                ]))
                .push(page(vec![monitor("m1", "web", "Operational")]))
                .push(page(vec![])),
        )
        .with(TIMELINE, page(vec![]));

    uptime::sync().await?.expect("sync");
    assert_eq!(UptimeMonitor::query().count().await?, 2);
    assert_eq!(uptime::board().await?[0].name, "api");
    uptime::sync().await?.expect("sync");
    assert_eq!(UptimeMonitor::query().count().await?, 1);
    uptime::sync().await?.expect("sync");
    assert_eq!(UptimeMonitor::query().count().await?, 1);
    Ok(())
}

#[laravel::test(app = app_with_oneuptime)]
async fn a_failed_sync_is_saved_for_the_screen(_app: Application) -> laravel::Result<()> {
    let _http = client::fake().with(MONITORS, 503);
    let error = uptime::sync().await?.expect_err("failed");
    assert_eq!(error, "OneUptime answered HTTP 503.");
    let state = uptime::state().await?;
    assert_eq!(state.error.as_deref(), Some("OneUptime answered HTTP 503."));
    assert!(state.ok_at.is_none());
    Ok(())
}

#[laravel::test]
async fn without_settings_nothing_is_fetched(_app: Application) -> laravel::Result<()> {
    let http = client::fake();
    assert_eq!(uptime::sync().await?, Err(uptime::NOT_CONFIGURED.to_owned()));
    http.assert_nothing_sent();
    Ok(())
}

#[laravel::test(app = app_with_oneuptime)]
async fn the_digest_sends_once_and_marks_what_it_carried(_app: Application) -> laravel::Result<()> {
    let user = operator().await?;
    let public = SecretKey::generate().public_key().to_sec1_point(false);
    create!(PushSubscription {
        user_id: user.id,
        endpoint: "https://push.example.test/send/1".to_owned(),
        p256dh: Base64UrlUnpadded::encode_string(public.as_bytes()),
        auth: Base64UrlUnpadded::encode_string(&[1u8; 16]),
        label: "Test browser".to_owned(),
    })
    .await?;
    let _feed = client::fake()
        .with(MONITORS, page(vec![monitor("m1", "web", "Offline")]))
        .with(
            TIMELINE,
            client::sequence()
                .push(page(vec![event(
                    "e1",
                    "m1",
                    "Operational",
                    "2027-01-01T00:00:00.000Z",
                    None,
                )]))
                .push(page(vec![event(
                    "e2",
                    "m1",
                    "Offline",
                    "2027-01-10T10:00:00.000Z",
                    None,
                )])),
        )
        .with("push.example.test/*", 201);
    uptime::sync().await?.expect("sync");
    uptime::sync().await?.expect("sync");

    let (_, rows) = digest::pending(48).await?;
    assert_eq!(rows.len(), 1);
    assert!(rows[0].down_now);
    assert!(digest::run(true).await?);
    assert!(
        UptimeEvent::query()
            .filter(UptimeEvent::external_id.eq("e2"))
            .first()
            .await?
            .unwrap()
            .alerted_at
            .is_some()
    );
    assert!(!digest::run(true).await?);
    Ok(())
}
