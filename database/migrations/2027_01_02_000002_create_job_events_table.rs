use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // One row per queued job, updated after each attempt, so the owner can see what ran and why
    // something failed.
    tx.schema()
        .create("job_events", |table| {
            table.id();
            table.string("job_id").length(64).unique();
            table.string("name").length(191);
            table.string("queue").length(64);
            table.string("connection").length(64);
            // succeeded, released, deleted, debounced, missing_models, retrying or failed.
            table.string("status").length(16);
            table.integer("attempts").default(0);
            table.big_integer("duration_ms").default(0);
            table.text("error").nullable();
            table.timestamps();
            table.index(["status", "updated_at"]);
            table.index(["name", "status"]);
            table.index(["updated_at"]);
        })
        .await?;
    Ok(())
}
