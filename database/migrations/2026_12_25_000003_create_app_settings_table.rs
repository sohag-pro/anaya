use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("app_settings", |table| {
            table.string("key").length(120).primary();
            // The value as JSON text, checked against the registry on every write.
            table.text("value");
            table.foreign_id("updated_by").nullable().references("users").null_on_delete();
            table.timestamps();
        })
        .await
}
