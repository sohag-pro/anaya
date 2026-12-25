mod support;

use app::models::Priority;
use app::tasks::{self, Draft};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use support::*;

#[laravel::test]
async fn the_home_page_renders_the_overview(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;

    app.get("/")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Home")
        .equals("needs", serde_json::json!([]))
        .equals("home.0.id", "power")
        .equals("home.0.state", "off")
        .equals("home.5.id", "car")
        .equals("home.5.state", "ok");
    Ok(())
}

#[laravel::test]
async fn overdue_tasks_need_you_and_today_lists_what_is_due(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let now = laravel::now().timestamp();
    let task = |title: &str, due| Draft {
        title: title.to_owned(),
        notes: None,
        due_at: Some(due),
        priority: Priority::P2,
    };
    tasks::create(user.id, task("Pay the rent", now - 2.hours())).await?;
    tasks::create(user.id, task("Water the plants", now + 1.minutes())).await?;

    app.get("/")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .equals("needs.0.id", "overdue")
        .equals("needs.0.title", "1 task past due")
        .equals("needs.0.href", "/tasks")
        .equals("money.month", 0);
    Ok(())
}

#[laravel::test]
async fn the_more_page_renders(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;

    app.get("/more")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("More");
    Ok(())
}
