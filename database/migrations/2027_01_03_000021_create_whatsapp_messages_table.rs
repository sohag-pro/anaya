use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // Every WhatsApp message to and from the owner's number. One owner, so no user_id.
    tx.schema()
        .create("whatsapp_messages", |table| {
            table.id();
            // The Graph API id. Unset for a message that was never sent.
            table.string("wamid").length(128).nullable().unique();
            // in or out.
            table.string("direction").length(3);
            table.string("kind").length(20);
            table.string("peer").length(32);
            // Encrypted at rest: the owner's own words and alerts about their life.
            table.text("body");
            // queued, sent, delivered, read, failed, skipped_window, held, received or processed.
            table.string("status").length(16);
            table.string("error").length(500).nullable();
            table.timestamp("sent_at").nullable();
            table.timestamp("status_at").nullable();
            table.string("context_wamid").length(128).nullable();
            table.string("reply_id").length(120).nullable();
            table.string("card_kind").length(40).nullable();
            table.string("card_ref").length(64).nullable();
            table.jsonb("buttons").nullable();
            table.string("alert").length(60).nullable();
            table.boolean("template").default(false);
            table.boolean("urgent").default(false);
            table.jsonb("media").nullable();
            table.timestamps();
            table.index(["direction", "sent_at"]);
            table.index(["status", "created_at"]);
            table.index("context_wamid");
        })
        .await
}
