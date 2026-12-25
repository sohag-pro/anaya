use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // The agents a review uses: triage, the specialists and the summary. The Prompts screen
    // turns them on and off and overrides their model; reviews read them on every call.
    tx.schema()
        .create("specialists", |table| {
            table.id();
            table.string("key").length(64).unique();
            table.string("name").length(100);
            table.string("description").length(300);
            // triage, specialist or summary.
            table.string("kind").length(16);
            // opus, sonnet or haiku, as shipped.
            table.string("default_model").length(16);
            // The owner's choice of model. Null uses the default.
            table.string("model_override").length(16).nullable();
            // Reads the whole pull request even when it is big.
            table.boolean("whole_pr").default(false);
            // Runs on every review whatever triage picks.
            table.boolean("always_run").default(false);
            table.boolean("enabled").default(true);
            table.integer("position").default(0);
            table.timestamps();
        })
        .await?;

    // Every prompt an agent has had. Exactly one per agent is active.
    tx.schema()
        .create("prompt_versions", |table| {
            table.id();
            table.foreign_id("specialist_id").references("specialists").cascade_on_delete();
            table.integer("version");
            table.text("body");
            table.boolean("active").default(false);
            // shipped or manual.
            table.string("source").length(16).default("manual");
            table.string("notes").length(500).nullable();
            table.timestamp("activated_at").nullable();
            table.timestamps();
            table.unique(["specialist_id", "version"]);
            table.index(["specialist_id", "active"]);
        })
        .await?;

    // What the owner changed: versions saved and activated, agents turned on or off, models set.
    tx.schema()
        .create("prompt_events", |table| {
            table.id();
            table.foreign_id("specialist_id").references("specialists").cascade_on_delete();
            table.foreign_id("prompt_version_id").nullable().references("prompt_versions").null_on_delete();
            // created, activated, enabled, disabled or model.
            table.string("event").length(16);
            table.string("detail").length(300).nullable();
            table.timestamps();
            table.index(["specialist_id", "created_at"]);
        })
        .await?;

    crate::reviews::roster::seed().await
}
