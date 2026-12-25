mod support;

use app::models::{DeadlineEvent, DeadlineFeed, Override, Priority};
use app::tasks::{self, Draft};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use support::*;

async fn event(feed: u64, uid: &str, summary: &str, at: Timestamp, deadline: bool) -> laravel::Result<DeadlineEvent> {
    create!(DeadlineEvent {
        deadline_feed_id: feed,
        uid: uid.to_owned(),
        summary: summary.to_owned(),
        description: None::<String>,
        location: Some("Room 4".to_owned()),
        starts_at: at,
        ends_at: Some(at + 1.hours()),
        all_day: false,
        due_at: at,
        sequence: 0,
        source_last_modified: None::<String>,
        is_deadline: deadline,
        user_override: None::<Override>,
        canceled_at: None::<Timestamp>,
        raw_hash: uid.to_owned(),
    })
    .await
}

#[laravel::test]
async fn the_month_holds_events_deadlines_and_dated_tasks(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let feed = create!(DeadlineFeed {
        user_id: user.id,
        name: "Classes".to_owned(),
        url: "https://203.0.113.7/feed.ics",
        source_timezone: "UTC".to_owned(),
        active: true,
        event_count: 0,
    })
    .await?;
    let now = laravel::now().timestamp();
    let soon = now + 2.hours();
    event(feed.id, "a", "Lecture", soon, false).await?;
    event(feed.id, "b", "Essay due", soon + 1.hours(), true).await?;
    tasks::create(
        user.id,
        Draft {
            title: "Call the plumber".to_owned(),
            notes: None,
            due_at: Some(soon + 2.hours()),
            priority: Priority::P2,
        },
    )
    .await?;
    tasks::create(
        user.id,
        Draft {
            title: "No date".to_owned(),
            notes: None,
            due_at: None,
            priority: Priority::P2,
        },
    )
    .await?;

    let page = app
        .get("/calendar")
        .acting_as(&user)
        .with_session(passed_session())
        .await;
    page.assert_ok()
        .assert_inertia()
        .component("Calendar/Index")
        .equals("feeds", 1)
        .equals("upcoming.0.title", "Lecture")
        .equals("upcoming.0.kind", "event")
        .equals("upcoming.1.kind", "deadline")
        .equals("upcoming.2.title", "Call the plumber");

    // Another month is empty and a bad month falls back to this one.
    let far = (now + (24 * 70).hours()).strftime("%Y-%m").to_string();
    app.get(format!("/calendar?month={far}"))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .equals("month", far.as_str());
    app.get("/calendar?month=nonsense")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok();
    Ok(())
}
