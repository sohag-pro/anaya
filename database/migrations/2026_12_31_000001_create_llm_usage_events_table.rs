use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // One row per model attempt, so the owner can see which models answer and which fail.
    tx.schema()
        .create("llm_usage_events", |table| {
            table.id();
            table.string("purpose").length(40);
            table.string("provider").length(40);
            table.string("model").length(160);
            table.integer("input_tokens").default(0);
            table.integer("output_tokens").default(0);
            table.integer("duration_ms").default(0);
            table.boolean("success");
            table.string("error").length(500).nullable();
            table.timestamp("created_at");
            table.index(["created_at"]);
        })
        .await
}
