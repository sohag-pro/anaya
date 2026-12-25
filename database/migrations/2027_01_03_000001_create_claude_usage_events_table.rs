use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // One row per Claude CLI run, including each API attempt abandoned for the subscription, so
    // the owner can see what spends and what fails. Prompts and answers are not kept.
    tx.schema()
        .create("claude_usage_events", |table| {
            table.id();
            table.string("purpose").length(40);
            // What the call was about, such as `review:12`, for the module that made it.
            table.string("reference").length(120).nullable();
            // api or subscription.
            table.string("billing").length(16);
            // one_shot, isolated or planner.
            table.string("mode").length(16);
            table.string("model").length(160);
            table.big_integer("input_tokens").default(0);
            table.big_integer("output_tokens").default(0);
            table.big_integer("cache_read_tokens").default(0);
            table.big_integer("cache_creation_tokens").default(0);
            table.double("cost_usd").default(0);
            table.string("session_id").length(64).nullable();
            table.integer("duration_ms").default(0);
            table.boolean("success");
            table.string("error").length(500).nullable();
            table.timestamp("created_at");
            table.index(["created_at"]);
            table.index(["purpose", "created_at"]);
            table.index(["reference"]);
        })
        .await
}
