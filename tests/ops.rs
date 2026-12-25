mod support;

use app::ops::{self, Attempt};
use laravel::db;
use laravel::testing::prelude::*;
use support::*;

#[laravel::test]
async fn attempts_fold_into_one_row_per_job(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let attempt = |status, attempts, duration_ms, error| Attempt {
        id: "job-1",
        name: "app::notes::ingest::IngestNote",
        queue: "default",
        connection: "database",
        status,
        attempts,
        duration_ms,
        error,
    };
    ops::record(attempt("retrying", 1, 120, Some("busy".into()))).await;
    ops::record(attempt("succeeded", 2, 80, None)).await;
    let rows = db::query!("SELECT status, attempts, duration_ms, error FROM job_events")
        .select()
        .await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].try_get::<String>("status")?, "succeeded");
    assert_eq!(rows[0].try_get::<i32>("attempts")?, 2);
    assert_eq!(rows[0].try_get::<i64>("duration_ms")?, 200);
    assert_eq!(rows[0].try_get::<String>("error")?, "busy");

    app.get("/settings/activity")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Settings/Activity")
        .equals("jobs.0.name", "IngestNote")
        .equals("stats.succeeded.count", 1);
    app.post("/settings/activity/failed/not%20an%20id/retry")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_session_has("error", "That isn't a job id.");
    Ok(())
}
