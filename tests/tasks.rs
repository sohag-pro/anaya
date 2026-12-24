mod support;

use app::models::{Priority, Task, TaskStatus};
use app::tasks::{self, Draft};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::json;
use support::*;

fn draft(title: &str) -> Draft {
    Draft {
        title: title.to_owned(),
        notes: None,
        due_at: None,
        priority: Priority::P2,
    }
}

#[laravel::test]
async fn the_active_list_puts_dated_tasks_first_soonest_first(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let now = laravel::now().timestamp();
    tasks::create(user.id, draft("No date")).await?;
    tasks::create(
        user.id,
        Draft {
            due_at: Some(now + 5.hours()),
            ..draft("Later")
        },
    )
    .await?;
    tasks::create(
        user.id,
        Draft {
            due_at: Some(now + 1.hour()),
            ..draft("Sooner")
        },
    )
    .await?;

    app.get("/tasks")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Tasks/Index")
        .equals("view", "active")
        .has_count("tasks", 3)
        .equals("tasks.0.title", "Sooner")
        .equals("tasks.1.title", "Later")
        .equals("tasks.2.title", "No date")
        .equals("counts.active", 3);
    Ok(())
}

#[laravel::test]
async fn adding_a_task_validates_and_trims(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;

    app.post("/tasks")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "title": "", "priority": "p9" }))
        .await
        .assert_status(422)
        .assert_json_path("errors.title", json!(["Give the task a title."]));

    app.post("/tasks")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "title": "  Book flights  ", "notes": "  ", "priority": "p1", "due_at": "2027-01-04T09:00:00Z" }))
        .await
        .assert_redirect()
        .assert_session_has("status", "Task added.");

    let task = Task::query().first().await?.unwrap();
    assert_eq!(task.title, "Book flights");
    assert_eq!(task.notes, None);
    assert_eq!(task.priority, Priority::P1);
    assert_eq!(task.due_at, Some("2027-01-04T09:00:00Z".parse()?));
    Ok(())
}

#[laravel::test]
async fn actions_move_a_task_and_a_stale_one_says_so(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let task = tasks::create(user.id, draft("Mow the lawn")).await?;

    app.post(format!("/tasks/{}/done", task.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_session_has("status", "Done.");
    assert_eq!(Task::find(task.id).await?.unwrap().status, TaskStatus::Done);

    app.post(format!("/tasks/{}/done", task.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_session_has("status", "That task already moved on.");

    app.post(format!("/tasks/{}/fly", task.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_status(404);
    Ok(())
}

#[laravel::test]
async fn snoozing_moves_the_due_time(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = enrolled_operator().await?;
    let task = tasks::create(user.id, draft("Reply to the landlord")).await?;

    app.post(format!("/tasks/{}/snooze/3h", task.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_session_has("status", "Snoozed.");

    let task = Task::find(task.id).await?.unwrap();
    assert_eq!(task.status, TaskStatus::Snoozed);
    assert_eq!(task.due_at, Some(laravel::now().timestamp() + 3.hours()));
    Ok(())
}

#[laravel::test]
async fn proposed_tasks_wait_in_the_inbox_until_approved(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let mut task = tasks::create(user.id, draft("From a meeting")).await?;
    update!(task {
        status: TaskStatus::Proposed
    })
    .await?;

    app.get("/tasks?view=inbox")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .equals("view", "inbox")
        .has_count("tasks", 1)
        .equals("counts.inbox", 1)
        .equals("counts.active", 0);

    app.post(format!("/tasks/{}/approve", task.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_session_has("status", "Added to your tasks.");
    assert_eq!(Task::find(task.id).await?.unwrap().status, TaskStatus::Todo);
    Ok(())
}

#[laravel::test]
async fn another_accounts_task_is_not_found(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let other = create!(app::models::User {
        name: "Other",
        email: "other@example.com",
        password: PASSWORD
    })
    .await?;
    let theirs = tasks::create(other.id, draft("Not yours")).await?;

    for request in [
        app.post(format!("/tasks/{}/done", theirs.id)),
        app.delete(format!("/tasks/{}", theirs.id)),
        app.put(format!("/tasks/{}", theirs.id))
            .json(json!({ "title": "Mine now", "priority": "p2" })),
    ] {
        request
            .acting_as(&user)
            .with_session(passed_session())
            .await
            .assert_status(404);
    }
    assert_eq!(Task::find(theirs.id).await?.unwrap().title, "Not yours");
    Ok(())
}

#[laravel::test]
async fn editing_the_due_date_reschedules_and_delete_removes(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let task = tasks::create(user.id, draft("Dentist")).await?;

    app.put(format!("/tasks/{}", task.id))
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "title": "Dentist at 10", "priority": "p2", "due_at": "2030-01-01T10:00:00Z" }))
        .await
        .assert_session_has("status", "Task saved.");
    let reminders = app::models::TaskReminder::query()
        .filter(app::models::TaskReminder::task_id.eq(task.id))
        .count()
        .await?;
    assert_eq!(reminders, 7);

    app.delete(format!("/tasks/{}", task.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect();
    app.assert_database_empty("tasks").await;
    app.assert_database_empty("task_reminders").await;
    Ok(())
}

#[laravel::test]
async fn the_sidebar_badge_counts_the_inbox_and_overdue_tasks(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let now = laravel::now().timestamp();
    let mut proposed = tasks::create(user.id, draft("Proposed")).await?;
    update!(proposed {
        status: TaskStatus::Proposed
    })
    .await?;
    tasks::create(
        user.id,
        Draft {
            due_at: Some(now + 1.hour()),
            ..draft("Overdue soon")
        },
    )
    .await?;
    tasks::create(user.id, draft("Undated")).await?;

    app.get("/settings")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .equals("badges.tasks", 1);

    app.travel(2.hours());
    app.get("/settings")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .equals("badges.tasks", 2);
    Ok(())
}
