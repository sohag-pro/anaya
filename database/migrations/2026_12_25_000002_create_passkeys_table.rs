use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("passkeys", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("name").length(80);
            table.string("credential_id").length(1024).unique();
            table.text("credential");
            table.timestamp("last_used_at").nullable();
            table.timestamps();
        })
        .await
}
