mod support;

use app::models::{Priority, PushSubscription, ReminderStatus, Task, TaskReminder, TaskStatus};
use app::push;
use app::tasks::{self, Action, Draft, reminders};
use base64ct::{Base64UrlUnpadded, Encoding as _};
use laravel::Application;
use laravel::http::client;
use laravel::model::create;
use laravel::time::{Timestamp, ToSpan};
use support::*;
use web_push_native::p256::SecretKey;
use web_push_native::p256::elliptic_curve::Generate as _;
use web_push_native::p256::elliptic_curve::sec1::ToSec1Point as _;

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

fn draft(title: &str, due_at: Option<Timestamp>) -> Draft {
    Draft {
        title: title.to_owned(),
        notes: None,
        due_at,
        priority: Priority::P2,
    }
}

async fn pending_times(task: &Task) -> laravel::Result<Vec<Timestamp>> {
    Ok(TaskReminder::query()
        .filter(TaskReminder::task_id.eq(task.id))
        .filter(TaskReminder::status.eq(ReminderStatus::Pending))
        .order_by(TaskReminder::fire_at)
        .get()
        .await?
        .into_iter()
        .map(|reminder| reminder.fire_at)
        .collect())
}

#[laravel::test]
async fn a_task_due_in_two_days_gets_the_rungs_still_ahead(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = operator().await?;
    let due = laravel::now().timestamp() + 48.hours();

    let task = tasks::create(user.id, draft("Renew the domain", Some(due))).await?;

    let minutes: Vec<i64> = pending_times(&task)
        .await?
        .into_iter()
        .map(|at| due.duration_since(at).as_secs() / 60)
        .collect();
    assert_eq!(minutes, [1_440, 180, 60, 30, 5]);
    Ok(())
}

#[laravel::test]
async fn a_task_without_a_due_date_has_no_reminders(_app: Application) -> laravel::Result<()> {
    let user = operator().await?;
    let task = tasks::create(user.id, draft("Someday", None)).await?;
    assert!(pending_times(&task).await?.is_empty());
    Ok(())
}

#[laravel::test]
async fn closing_a_task_cancels_its_reminders_and_reopening_restores_them(_app: Application) -> laravel::Result<()> {
    let user = operator().await?;
    let mut task = tasks::create(
        user.id,
        draft("Call the bank", Some(laravel::now().timestamp() + 73.hours())),
    )
    .await?;
    assert_eq!(pending_times(&task).await?.len(), 6);

    assert!(tasks::apply(&mut task, Action::Done).await?);
    assert!(pending_times(&task).await?.is_empty());
    assert!(task.completed_at.is_some());
    assert!(!tasks::apply(&mut task, Action::Done).await?, "done twice");

    assert!(tasks::apply(&mut task, Action::Reopen).await?);
    assert_eq!(task.status, TaskStatus::Todo);
    assert!(task.completed_at.is_none());
    assert_eq!(pending_times(&task).await?.len(), 6);
    Ok(())
}

#[laravel::test(app = app_with_push)]
async fn the_tick_sends_one_push_per_task_and_marks_it_sent(app: Application) -> laravel::Result<()> {
    let user = operator().await?;
    browser(user.id).await?;
    let http = client::fake().with("*", 201);
    let task = tasks::create(user.id, draft("Pay rent", Some(laravel::now().timestamp() + 2.hours()))).await?;

    // Two rungs (one hour and 30 minutes) are due once the clock passes both.
    app.travel(95.minutes());
    let tick = reminders::tick().await?;

    assert_eq!(tick.sent, 1);
    http.assert_sent_count(1);
    let rows = TaskReminder::query()
        .filter(TaskReminder::task_id.eq(task.id))
        .get()
        .await?;
    let count = |status| rows.iter().filter(|row| row.status == status).count();
    assert_eq!(count(ReminderStatus::Sent), 1);
    assert_eq!(count(ReminderStatus::Cancelled), 1);
    assert_eq!(count(ReminderStatus::Pending), 1, "the five-minute rung is still ahead");
    Ok(())
}

#[laravel::test(app = app_with_push)]
async fn an_overdue_task_is_nagged_with_a_doubling_gap(app: Application) -> laravel::Result<()> {
    let user = operator().await?;
    browser(user.id).await?;
    let _http = client::fake().with("*", 201);
    let task = tasks::create(
        user.id,
        draft("File taxes", Some(laravel::now().timestamp() + 1.minute())),
    )
    .await?;

    let mut sent = Vec::new();
    // Walk the clock in half hours: 30, 60, 90 ... 480 minutes after creating the task.
    for step in 1..=16 {
        app.travel(30.minutes());
        if reminders::tick().await?.sent > 0 {
            sent.push(step * 30);
        }
    }

    // The first nag once it is overdue, then gaps of 1, 2 and 4 hours.
    assert_eq!(sent, [30, 90, 210, 450]);
    assert_eq!(Task::find(task.id).await?.unwrap().overdue_nags, 4);
    Ok(())
}

#[laravel::test(app = app_with_push)]
async fn snoozing_stops_the_nags_until_the_new_time(app: Application) -> laravel::Result<()> {
    let user = operator().await?;
    browser(user.id).await?;
    let _http = client::fake().with("*", 201);
    let mut task = tasks::create(
        user.id,
        draft("Water plants", Some(laravel::now().timestamp() + 1.minute())),
    )
    .await?;
    app.travel(2.minutes());
    reminders::tick().await?;

    assert!(tasks::snooze(&mut task, tasks::Snooze::ThreeHours).await?);
    assert_eq!(task.status, TaskStatus::Snoozed);
    assert_eq!(task.overdue_nags, 0);

    app.travel(2.hours());
    assert_eq!(reminders::tick().await?.nagged, 0);
    Ok(())
}

#[laravel::test]
async fn without_a_browser_a_reminder_is_marked_failed(app: Application) -> laravel::Result<()> {
    let user = operator().await?;
    tasks::create(
        user.id,
        draft("Lonely", Some(laravel::now().timestamp() + 10.minutes())),
    )
    .await?;

    app.travel(6.minutes());
    let tick = reminders::tick().await?;

    assert_eq!(
        tick,
        reminders::Tick {
            nagged: 0,
            sent: 0,
            failed: 1
        }
    );
    Ok(())
}
