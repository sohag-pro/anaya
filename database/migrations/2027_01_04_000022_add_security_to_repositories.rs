use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // What the last Security scan of a repository found: whether Dependabot alerts can be read
    // (github, disabled, no_permission, token_unscoped), when, and the last error in a row.
    tx.schema()
        .alter("repositories", |table| {
            table.string("security_coverage").length(20).nullable();
            table.timestamp("security_scanned_at").nullable();
            table.integer("security_error_count").default(0);
            table.string("security_error").length(500).nullable();
        })
        .await?;
    Ok(())
}
