use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // The Google Drive link: one row at most. The refresh token is encrypted with the app key.
    tx.schema()
        .create("backup_drive", |table| {
            table.id();
            table.text("refresh_token");
            table.string("folder_id").nullable();
            table.string("offline_reason").nullable();
            table.string("guide_sha").nullable();
            table.timestamp("linked_at");
            table.timestamps();
        })
        .await?;
    Ok(())
}
