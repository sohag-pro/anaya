mod support;

use app::deadlines::{self, Counts, reminders};
use app::models::{
    DeadlineEvent, DeadlineFeed, DeadlineReminder, Override, PushSubscription, ReminderStatus, SyncStatus,
};
use app::push;
use base64ct::{Base64UrlUnpadded, Encoding as _};
use laravel::Application;
use laravel::http::client;
use laravel::model::create;
use laravel::time::{Timestamp, ToSpan};
use support::*;
use web_push_native::p256::SecretKey;
use web_push_native::p256::elliptic_curve::Generate as _;
use web_push_native::p256::elliptic_curve::sec1::ToSec1Point as _;

const FEED_URL: &str = "https://203.0.113.7/private/feed.ics?token=secret-token";

fn app_with_push() -> Application {
    let (public, private) = push::generate_keys();
    app::testing::configure()
        .with_env("WEBPUSH_VAPID_PUBLIC_KEY", public)
        .with_env("WEBPUSH_VAPID_PRIVATE_KEY", private)
        .create()
}

async fn browser(user_id: u64) -> laravel::Result<PushSubscription> {
    let public = SecretKey::generate().public_key().to_sec1_point(false);
    create!(PushSubscription {
        user_id: user_id,
        endpoint: "https://push.example.test/send/1".to_owned(),
        p256dh: Base64UrlUnpadded::encode_string(public.as_bytes()),
        auth: Base64UrlUnpadded::encode_string(&[1u8; 16]),
        label: "Test browser".to_owned(),
    })
    .await
}

async fn feed(user_id: u64) -> laravel::Result<DeadlineFeed> {
    create!(DeadlineFeed {
        user_id: user_id,
        name: "Coursework".to_owned(),
        url: FEED_URL,
        source_timezone: "America/Los_Angeles".to_owned(),
        active: true,
        event_count: 0,
    })
    .await
}

fn ics_time(at: Timestamp) -> String {
    at.strftime("%Y%m%dT%H%M%SZ").to_string()
}

fn calendar(events: &[(&str, &str, Timestamp)]) -> String {
    let mut text = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n");
    for (uid, summary, at) in events {
        text.push_str(&format!(
            "BEGIN:VEVENT\r\nUID:{uid}\r\nSUMMARY:{summary}\r\nLOCATION:HIS 1010 Week 3\r\nDTSTART:{}\r\nEND:VEVENT\r\n",
            ics_time(*at)
        ));
    }
    text.push_str("END:VCALENDAR\r\n");
    text
}

async fn pending(event: &DeadlineEvent) -> laravel::Result<Vec<String>> {
    Ok(DeadlineReminder::query()
        .filter(DeadlineReminder::deadline_event_id.eq(event.id))
        .filter(DeadlineReminder::status.eq(ReminderStatus::Pending))
        .order_by(DeadlineReminder::fire_at)
        .get()
        .await?
        .into_iter()
        .map(|reminder| reminder.lead)
        .collect())
}

async fn event(uid: &str) -> laravel::Result<DeadlineEvent> {
    Ok(DeadlineEvent::query()
        .filter(DeadlineEvent::uid.eq(uid))
        .first()
        .await?
        .expect("event"))
}

#[laravel::test]
async fn a_sync_adds_events_classifies_them_and_schedules_the_ladder(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = operator().await?;
    let mut feed = feed(user.id).await?;
    let now = laravel::now().timestamp();
    let body = calendar(&[
        ("essay", "Essay 2 - due", now + 80.hours()),
        ("social", "Study group coffee", now + 80.hours()),
    ]);
    let http = client::fake().with(
        "203.0.113.7/*",
        client::response()
            .body(body)
            .header("etag", "\"v1\"")
            .header("last-modified", "Mon, 04 Jan 2027 10:00:00 GMT"),
    );

    let counts = deadlines::sync(&mut feed).await?.expect("sync");
    assert_eq!(
        counts,
        Counts {
            created: 2,
            updated: 0,
            canceled: 0
        }
    );
    assert_eq!(feed.last_sync_status, Some(SyncStatus::Ok));
    assert_eq!(feed.event_count, 2);

    let essay = event("essay").await?;
    assert!(essay.is_deadline && essay.armed());
    // 80 hours out: the 3-day, 2-day, 1-day and 12-hour rungs are still ahead.
    assert_eq!(pending(&essay).await?, ["3d", "2d", "1d", "12h"]);
    let social = event("social").await?;
    assert!(!social.armed());
    assert!(pending(&social).await?.is_empty());

    // The next sync asks only for changes, and a 304 changes nothing.
    drop(http);
    let http = client::fake().with("203.0.113.7/*", 304);
    let counts = deadlines::sync(&mut feed).await?.expect("sync");
    assert_eq!(counts, Counts::default());
    assert_eq!(feed.last_sync_status, Some(SyncStatus::Unchanged));
    http.assert_sent(|request| request.header("if-none-match") == Some("\"v1\""));
    Ok(())
}

#[laravel::test]
async fn changed_events_update_and_missing_ones_are_cancelled_then_revived(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = operator().await?;
    let mut feed = feed(user.id).await?;
    let now = laravel::now().timestamp();
    let first = calendar(&[
        ("essay", "Essay 2 - due", now + 200.hours()),
        ("quiz", "Graded quiz 4", now + 30.hours()),
    ]);
    let second = calendar(&[("essay", "Essay 2 (revised) - due", now + 20.hours())]);
    let _http = client::fake().with(
        "203.0.113.7/*",
        client::sequence()
            .push(client::response().body(first.clone()))
            .push(client::response().body(second))
            .push(client::response().body(first)),
    );

    deadlines::sync(&mut feed).await?.expect("first sync");
    let counts = deadlines::sync(&mut feed).await?.expect("second sync");
    assert_eq!(
        counts,
        Counts {
            created: 0,
            updated: 1,
            canceled: 1
        }
    );
    let essay = event("essay").await?;
    assert_eq!(essay.summary, "Essay 2 (revised) - due");
    assert_eq!(pending(&essay).await?, ["12h"]);
    let quiz = event("quiz").await?;
    assert!(quiz.canceled_at.is_some());
    assert!(pending(&quiz).await?.is_empty());
    assert_eq!(feed.event_count, 1);

    let counts = deadlines::sync(&mut feed).await?.expect("third sync");
    assert_eq!(counts.updated, 2);
    assert!(event("quiz").await?.canceled_at.is_none());
    Ok(())
}

#[laravel::test]
async fn a_redirect_into_the_home_network_is_refused(_app: Application) -> laravel::Result<()> {
    let user = operator().await?;
    let mut feed = feed(user.id).await?;
    let http = client::fake()
        .with(
            "203.0.113.7/*",
            client::response()
                .status(302)
                .header("location", "http://192.168.1.1/admin"),
        )
        .with("192.168.1.1/*", client::response().body(calendar(&[])));

    let error = deadlines::sync(&mut feed).await?.expect_err("blocked");
    assert_eq!(error, deadlines::guard::BLOCKED);
    http.assert_not_sent(|request| request.url().contains("192.168"));
    assert_eq!(feed.last_sync_status, Some(SyncStatus::Error));
    Ok(())
}

#[laravel::test]
async fn sync_errors_never_carry_the_private_address(_app: Application) -> laravel::Result<()> {
    let user = operator().await?;
    let mut feed = feed(user.id).await?;
    let _http = client::fake().with("203.0.113.7/private/*", 500).with("*", "never");

    let error = deadlines::sync(&mut feed).await?.expect_err("server error");
    assert_eq!(error, "The calendar server answered HTTP 500.");
    assert!(
        !feed
            .last_sync_error
            .clone()
            .unwrap_or_default()
            .contains("secret-token")
    );

    drop(_http);
    let _http = client::fake().with("203.0.113.7/*", "<html>Sign in</html>");
    let error = deadlines::sync(&mut feed).await?.expect_err("not a calendar");
    assert_eq!(error, "The address did not return a calendar.");
    Ok(())
}

#[laravel::test(app = app_with_push)]
async fn deadlines_due_together_share_one_notification(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = operator().await?;
    browser(user.id).await?;
    let mut feed = feed(user.id).await?;
    let now = laravel::now().timestamp();
    let due = now + 12.hours() + 30.minutes();
    let fetch = client::fake().with(
        "203.0.113.7/*",
        client::response().body(calendar(&[
            ("a", "Essay 2 - due", due),
            ("b", "Graded quiz 4", due),
            ("c", "Unit 5 reading", due),
        ])),
    );
    deadlines::sync(&mut feed).await?.expect("sync");
    drop(fetch);

    let http = client::fake().with("push.example.test/*", 201);
    assert_eq!(reminders::tick().await?, reminders::Tick::default());
    app.travel(31.minutes());
    let tick = reminders::tick().await?;
    assert_eq!(tick.sent, 2);
    http.assert_sent_count(1);
    Ok(())
}

#[laravel::test]
async fn muting_a_deadline_drops_its_reminders_and_tracking_brings_them_back(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = operator().await?;
    let mut feed = feed(user.id).await?;
    let now = laravel::now().timestamp();
    let _http = client::fake().with(
        "203.0.113.7/*",
        client::response().body(calendar(&[("talk", "Guest talk", now + 50.hours())])),
    );
    deadlines::sync(&mut feed).await?.expect("sync");

    let mut talk = event("talk").await?;
    assert!(pending(&talk).await?.is_empty());
    reminders::set_override(&mut talk, Override::Armed).await?;
    assert_eq!(pending(&talk).await?, ["2d", "1d", "12h"]);
    reminders::set_override(&mut talk, Override::Muted).await?;
    assert!(pending(&talk).await?.is_empty());

    // The owner's choice survives a sync that changes nothing.
    deadlines::sync(&mut feed).await?.expect("sync");
    assert_eq!(event("talk").await?.user_override, Some(Override::Muted));
    Ok(())
}

#[laravel::test]
async fn the_week_ahead_lists_tracked_deadlines_soonest_first(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = operator().await?;
    let mut feed = feed(user.id).await?;
    let now = laravel::now().timestamp();
    let _http = client::fake().with(
        "203.0.113.7/*",
        client::response().body(calendar(&[
            ("late", "Final exam", now + 100.hours()),
            ("soon", "Essay 2 - due", now + 5.hours()),
            ("far", "Assignment 9", now + 400.hours()),
            ("chat", "Office hours", now + 6.hours()),
        ])),
    );
    deadlines::sync(&mut feed).await?.expect("sync");

    let week: Vec<String> = reminders::week_ahead(user.id, now)
        .await?
        .into_iter()
        .map(|event| event.uid)
        .collect();
    assert_eq!(week, ["soon", "late"]);
    Ok(())
}
