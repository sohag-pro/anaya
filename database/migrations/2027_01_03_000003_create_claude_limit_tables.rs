use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // One row per window per good probe, for the burn rate. Kept 35 days.
    tx.schema()
        .create("claude_limit_samples", |table| {
            table.id();
            table.string("window_id").length(64);
            table.string("label").length(120);
            table.double("used");
            table.timestamp("resets_at").nullable();
            table.timestamp("sampled_at");
            table.index(["window_id", "sampled_at"]);
            table.index(["sampled_at"]);
        })
        .await?;
    // One row each time a window reaches 100%, closed when it drops back.
    tx.schema()
        .create("claude_limit_hits", |table| {
            table.id();
            table.string("window_id").length(64);
            table.string("label").length(120);
            table.timestamp("hit_at");
            table.timestamp("resets_at").nullable();
            table.timestamp("recovered_at").nullable();
            table.index(["window_id", "recovered_at"]);
            table.index(["hit_at"]);
        })
        .await?;
    Ok(())
}
