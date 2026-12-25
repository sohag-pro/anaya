use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // Every SMS the owner's phone forwards, with where it went. One owner, so no user_id.
    tx.schema()
        .create("sms_messages", |table| {
            table.id();
            table.string("sender").length(120).nullable();
            // Encrypted at rest: one-time codes and bank balances live here.
            table.text("body");
            table.string("sim").length(60).nullable();
            table.timestamp("sent_at").nullable();
            table.timestamp("received_at").nullable();
            // sha256 of sender|body|sentStamp, so the phone's retries land once.
            table.char("dedup_hash").length(64).unique();
            // pending, expense, otp, important or ignored.
            table.string("classification").length(12).default("pending");
            table.jsonb("outcome").nullable();
            table.integer("battery").nullable();
            table.string("power").length(40).nullable();
            table.string("network").length(60).nullable();
            table.timestamps();
            table.index(["classification", "created_at"]);
        })
        .await
}
