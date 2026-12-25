mod support;

use app::live::FlushLive;
use laravel::broadcast;
use laravel::testing::prelude::*;
use support::*;

#[laravel::test]
async fn a_flush_sends_an_empty_signal_on_the_topic_channel(_app: Application) -> laravel::Result<()> {
    let broadcasts = broadcast::fake();
    FlushLive {
        topic: "money".to_owned(),
    }
    .dispatch_sync()
    .await?;
    let records = broadcasts.broadcast_named("changed");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].channels, ["private-money"]);
    assert_eq!(records[0].payload, serde_json::json!({}));
    Ok(())
}

#[laravel::test]
async fn writes_send_nothing_while_live_is_off(_app: Application) -> laravel::Result<()> {
    let broadcasts = broadcast::fake();
    let user = enrolled_operator().await?;
    app::tasks::create(
        user.id,
        app::tasks::Draft {
            title: "Quiet".to_owned(),
            notes: None,
            due_at: None,
            priority: app::models::Priority::P2,
        },
    )
    .await?;
    broadcasts.assert_nothing_broadcasted();
    Ok(())
}

#[laravel::test]
async fn guests_cannot_listen(app: Application) -> laravel::Result<()> {
    app.post("/broadcasting/auth")
        .form([("socket_id", "1.2"), ("channel_name", "private-money")])
        .await
        .assert_status(403);
    Ok(())
}
