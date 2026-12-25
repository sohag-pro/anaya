use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("trusted_devices", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.char("token_hash").length(64).unique();
            table.string("user_agent").nullable();
            table.string("ip_address").length(45).nullable();
            table.timestamp("expires_at");
            table.timestamp("last_used_at").nullable();
            table.timestamps();

            table.index(["user_id", "expires_at"]);
        })
        .await
}
