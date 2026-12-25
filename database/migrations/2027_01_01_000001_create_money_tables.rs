use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // Spending categories. Archived, never deleted, so old expenses keep their name.
    tx.schema()
        .create("expense_categories", |table| {
            table.id();
            table.string("name").length(60).unique();
            table.string("icon").length(40).nullable();
            // Monthly budget in BDT minor units. None means no budget.
            table.big_integer("monthly_budget_minor").nullable();
            table.jsonb("keywords").nullable();
            table.integer("sort").default(0);
            table.timestamp("archived_at").nullable();
            table.timestamps();
        })
        .await?;

    // Cards, accounts and wallets money leaves from. Cash is seeded.
    tx.schema()
        .create("payment_sources", |table| {
            table.id();
            table.string("issuer").length(60);
            table.string("mask").length(40).default("");
            table.string("label").length(60).nullable();
            // card, account, wallet or cash.
            table.string("kind").length(10);
            table.timestamps();
            table.unique(["issuer", "mask"]);
        })
        .await?;

    // What a merchant is: its category, tags and whether it sells fuel.
    tx.schema()
        .create("merchant_rules", |table| {
            table.id();
            table.string("match_key").length(120).unique();
            table.foreign_id("category_id").nullable().references("expense_categories").null_on_delete();
            table.jsonb("tags").nullable();
            table.boolean("fuel").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("expenses", |table| {
            table.id();
            // pending, logged or discarded.
            table.string("status").length(10).default("pending");
            // not_expense, self_transfer, cash or duplicate.
            table.string("discard_reason").length(16).nullable();
            // purchase, bill, withdrawal or cash_spend.
            table.string("kind").length(12);
            // sms, receipt, text, manual or email.
            table.string("origin").length(10);
            // web, sms, mail or whatsapp.
            table.string("channel").length(10);
            table.date("spent_on");
            table.time("spent_time").nullable();
            table.string("merchant").length(200).nullable();
            table.string("merchant_raw").length(300).nullable();
            table.big_integer("amount_minor");
            table.char("currency").length(3);
            // None until a rate is known; such rows stay out of totals.
            table.big_integer("amount_bdt_minor").nullable();
            table.big_integer("fee_bdt_minor").default(0);
            table.string("fx_rate").length(40).nullable();
            // native, sms, rate or manual.
            table.string("fx_source").length(8).default("native");
            table.foreign_id("category_id").nullable().references("expense_categories").null_on_delete();
            table.jsonb("category_suggestions").nullable();
            table.jsonb("tags").nullable();
            table.foreign_id("payment_source_id").nullable().references("payment_sources").null_on_delete();
            table.foreign_id("note_id").nullable().references("notes").null_on_delete();
            table.text("note").nullable();
            // The source message with balances, account numbers and phone numbers removed.
            table.text("source_text").nullable();
            table.string("batch_key").length(40).nullable();
            // The SMS template, or vision, model or manual.
            table.string("parser").length(30).nullable();
            table.string("trx_id").length(60).nullable().unique();
            table.string("dedupe_hash").length(64).nullable().unique();
            table.foreign_id("possible_duplicate_of").nullable().references("expenses").null_on_delete();
            table.foreign_id("merged_into_id").nullable().references("expenses").null_on_delete();
            table.foreign_id("vehicle_id").nullable().references("vehicles").null_on_delete();
            table.timestamp("logged_at").nullable();
            table.timestamps();
            table.index(["status", "spent_on"]);
            table.index(["category_id"]);
            table.index(["payment_source_id"]);
            table.index(["note_id"]);
        })
        .await?;

    // Each budget threshold is announced once per category and month.
    tx.schema()
        .create("budget_alerts", |table| {
            table.id();
            table.foreign_id("category_id").references("expense_categories").cascade_on_delete();
            table.string("month").length(7);
            table.small_integer("threshold");
            table.timestamp("sent_at");
            // push or none.
            table.string("channel").length(10);
            table.timestamps();
            table.unique(["category_id", "month", "threshold"]);
        })
        .await?;
    Ok(())
}
