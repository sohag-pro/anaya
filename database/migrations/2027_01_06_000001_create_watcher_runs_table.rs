use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // One look by the watcher at the watched repositories' open pull requests: what it saw, what
    // it started and why it skipped the rest. Kept for 30 days.
    tx.schema()
        .create("watcher_runs", |table| {
            table.id();
            table.timestamp("started_at");
            table.timestamp("finished_at").nullable();
            table.integer("repos_scanned").default(0);
            table.integer("prs_seen").default(0);
            table.integer("started").default(0);
            table.integer("skipped_draft").default(0);
            table.integer("skipped_age").default(0);
            // Already reviewed at this head, or looked at too recently.
            table.integer("skipped_seen").default(0);
            // Over the daily cap or the running limit.
            table.integer("skipped_cap").default(0);
            table.integer("errors").default(0);
            // Why the run held back, or what failed, in words for the page.
            table.text("note").nullable();
            table.timestamps();
            table.index(["started_at"]);
        })
        .await?;
    Ok(())
}
