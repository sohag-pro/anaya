mod support;

use app::models::Priority;
use app::tasks::{self, Draft};
use laravel::testing::prelude::*;
use serde_json::json;
use support::*;

#[laravel::test]
async fn search_finds_open_tasks_by_title(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let task = tasks::create(
        user.id,
        Draft {
            title: "Renew the passport".to_owned(),
            notes: None,
            due_at: None,
            priority: Priority::P2,
        },
    )
    .await?;

    app.get("/search?q=PASSPORT")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_json_path("hits.0.kind", json!("task"))
        .assert_json_path("hits.0.href", json!(format!("/tasks?task={}", task.id)));

    app.get("/search?q=p")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_json(json!({ "hits": [] }));
    Ok(())
}
