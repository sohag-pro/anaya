use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // Tasks found in text: the model's question when it needs one, the text it read, how many
    // times it has asked, and how sure it was.
    tx.schema()
        .alter("tasks", |table| {
            table.text("question").nullable();
            table.text("source_text").nullable();
            table.small_integer("clarify_rounds").default(0);
            table.double("confidence").nullable();
        })
        .await?;
    Ok(())
}
