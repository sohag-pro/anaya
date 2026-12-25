mod support;

use app::models::{DeadlineEvent, DeadlineFeed, Override, User};
use laravel::db;
use laravel::http::client;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::json;
use support::*;

const FEED_URL: &str = "https://203.0.113.7/private/feed.ics?token=secret-token";

fn calendar(events: &[(&str, &str, Timestamp)]) -> String {
    let mut text = String::from("BEGIN:VCALENDAR\r\n");
    for (uid, summary, at) in events {
        text.push_str(&format!(
            "BEGIN:VEVENT\r\nUID:{uid}\r\nSUMMARY:{summary}\r\nLOCATION:HIS 1010\r\nDTSTART:{}\r\nEND:VEVENT\r\n",
            at.strftime("%Y%m%dT%H%M%SZ")
        ));
    }
    text.push_str("END:VCALENDAR\r\n");
    text
}

/// A second account that passed two-factor, to check one owner can't touch another's feeds.
async fn other_user() -> laravel::Result<User> {
    let mut user = create!(User {
        name: "Someone else",
        email: "someone@example.com",
        password: PASSWORD
    })
    .await?;
    update!(user {
        two_factor_secret: SECRET,
        two_factor_confirmed_at: laravel::now()
    })
    .await?;
    Ok(user)
}

#[laravel::test]
async fn adding_a_feed_syncs_it_and_keeps_the_address_secret(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = enrolled_operator().await?;
    let now = laravel::now().timestamp();
    let _http = client::fake().with(
        "203.0.113.7/*",
        calendar(&[
            ("a", "Essay 2 - due", now + 30.hours()),
            ("b", "Office hours", now + 40.hours()),
        ]),
    );

    app.post("/settings/deadlines/feeds")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "name": "  Coursework ", "url": FEED_URL, "timezone": "America/Chicago" }))
        .await
        .assert_redirect()
        .assert_session_has("status", "Feed added. Synced. 2 events in the feed.");

    let feed = DeadlineFeed::query().first().await?.expect("feed");
    assert_eq!(feed.name, "Coursework");
    assert_eq!(feed.source_timezone, "America/Chicago");
    assert_eq!(feed.url.as_str(), FEED_URL);
    let stored: Option<String> = db::table("deadline_feeds").value("url").await?;
    assert!(!stored.unwrap_or_default().contains("secret-token"));

    app.get("/settings/deadlines")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .component("Settings/Deadlines")
        .has_count("feeds", 1)
        .equals("feeds.0.name", "Coursework")
        .equals("feeds.0.eventCount", 2)
        .missing("feeds.0.url")
        .equals("values.digest", true);
    Ok(())
}

#[laravel::test]
async fn private_and_unreadable_addresses_are_refused(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let http = client::fake();

    for (url, message) in [
        (
            "http://192.168.1.20/cal.ics",
            "That address points inside a private network, so Anaya won't fetch it.",
        ),
        (
            "calendar.ics",
            "Enter the full calendar address, starting with https:// or webcal://.",
        ),
    ] {
        app.post("/settings/deadlines/feeds")
            .acting_as(&user)
            .with_session(passed_session())
            .json(json!({ "name": "Feed", "url": url }))
            .await
            .assert_status(422)
            .assert_json_path("errors.url", json!([message]));
    }
    assert_eq!(DeadlineFeed::query().count().await?, 0);
    http.assert_nothing_sent();
    Ok(())
}

#[laravel::test]
async fn the_deadlines_view_lists_upcoming_events_and_the_switch_tracks_one(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = enrolled_operator().await?;
    let now = laravel::now().timestamp();
    let _http = client::fake().with(
        "203.0.113.7/*",
        calendar(&[
            ("talk", "Guest talk", now + 50.hours()),
            ("essay", "Essay 2 - due", now + 20.hours()),
        ]),
    );
    app.post("/settings/deadlines/feeds")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "name": "Coursework", "url": FEED_URL }))
        .await
        .assert_redirect();

    app.get("/tasks?view=deadlines")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .equals("view", "deadlines")
        .equals("deadlines.feeds", 1)
        .has_count("deadlines.upcoming", 2)
        .equals("deadlines.upcoming.0.summary", "Essay 2 - due")
        .equals("deadlines.upcoming.0.tracked", true)
        .equals("deadlines.upcoming.0.course", "HIS 1010")
        .equals("deadlines.upcoming.1.tracked", false);

    let talk = DeadlineEvent::query()
        .filter(DeadlineEvent::uid.eq("talk"))
        .first()
        .await?
        .unwrap();
    app.post(format!("/deadlines/{}/track", talk.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect()
        .assert_session_has("status", "Tracking it. Reminders are on.");
    let talk = DeadlineEvent::find(talk.id).await?.unwrap();
    assert_eq!(talk.user_override, Some(Override::Armed));

    let stranger = other_user().await?;
    app.post(format!("/deadlines/{}/ignore", talk.id))
        .acting_as(&stranger)
        .with_session(passed_session())
        .await
        .assert_status(404);
    Ok(())
}

#[laravel::test]
async fn changing_the_phrases_reclassifies_events_at_once(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let now = laravel::now().timestamp();
    let _http = client::fake().with("203.0.113.7/*", calendar(&[("talk", "Guest talk", now + 50.hours())]));
    app.post("/settings/deadlines/feeds")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "name": "Coursework", "url": FEED_URL }))
        .await
        .assert_redirect();

    app.put("/settings/deadlines")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "track_phrases": "guest talk\nexam" }))
        .await
        .assert_redirect();
    let talk = DeadlineEvent::query().first().await?.unwrap();
    assert!(talk.is_deadline);
    Ok(())
}

#[laravel::test]
async fn removing_a_feed_takes_its_events_with_it(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let now = laravel::now().timestamp();
    let _http = client::fake().with("203.0.113.7/*", calendar(&[("a", "Essay - due", now + 50.hours())]));
    app.post("/settings/deadlines/feeds")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "name": "Coursework", "url": FEED_URL }))
        .await
        .assert_redirect();
    let feed = DeadlineFeed::query().first().await?.unwrap();

    app.delete(format!("/settings/deadlines/feeds/{}", feed.id))
        .acting_as(&other_user().await?)
        .with_session(passed_session())
        .await
        .assert_status(404);
    app.delete(format!("/settings/deadlines/feeds/{}", feed.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect()
        .assert_session_has("status", "Feed removed.");
    assert_eq!(DeadlineEvent::query().count().await?, 0);
    Ok(())
}
