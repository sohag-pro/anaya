use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // One row per backup or restore, queued, running or finished. The log is the run's timeline.
    tx.schema()
        .create("backup_runs", |table| {
            table.id();
            table.string("kind").length(16);
            table.string("trigger").length(16);
            table.string("status").length(16);
            table.string("step").nullable();
            table.string("archive").nullable();
            table.big_integer("size_bytes").nullable();
            table.boolean("local").nullable();
            table.boolean("drive").nullable();
            table.text("log").nullable();
            table.text("error").nullable();
            // A queued restore's request, encrypted, until pickup. The passphrase never outlives it.
            table.text("request").nullable();
            table.timestamp("started_at").nullable();
            table.timestamp("finished_at").nullable();
            table.timestamps();
            table.index(["kind", "status"]);
        })
        .await?;
    Ok(())
}
