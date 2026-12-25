use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // Small pieces of Claude state that must survive a cache flush: the billing route, each
    // login's outage and the newest plan-limits reading. One JSON value per key.
    tx.schema()
        .create("claude_states", |table| {
            table.string("key").length(64).primary();
            table.text("value");
            table.timestamp("updated_at");
        })
        .await
}
