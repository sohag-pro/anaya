use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("push_subscriptions", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("endpoint").length(500).unique();
            table.string("p256dh").length(255);
            table.string("auth").length(255);
            table.string("label").length(191);
            table.timestamp("last_used_at").nullable();
            table.timestamps();
        })
        .await
}
