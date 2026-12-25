use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // One row: the latest look at the TrueNAS box. A failed check keeps the last good data.
    tx.schema()
        .create("server_snapshots", |table| {
            table.id();
            table.text("data").nullable();
            table.boolean("ok").default(false);
            table.string("reason").length(24).nullable();
            table.text("error").nullable();
            table.timestamp("checked_at").nullable();
            table.timestamp("ok_at").nullable();
            table.timestamps();
        })
        .await
}
