use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // One conversation with the Assistant. A session idles out into the archive.
    tx.schema()
        .create("assistant_sessions", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("title").length(60).nullable();
            table.string("summary").length(140).nullable();
            table.timestamp("last_message_at").nullable();
            table.timestamp("archived_at").nullable();
            // Hidden by the owner: left out of the list and purged after a while.
            table.timestamp("hidden_at").nullable();
            table.integer("message_count").default(0);
            table.timestamps();
            table.index(["user_id", "last_message_at"]);
        })
        .await?;

    tx.schema()
        .create("assistant_messages", |table| {
            table.id();
            table
                .foreign_id("session_id")
                .references("assistant_sessions")
                .cascade_on_delete();
            // owner or assistant.
            table.string("role").length(10);
            table.text("body");
            // pending, done or failed.
            table.string("status").length(10).default("done");
            // What kind of reply this is: chat, notes, mixed, general, brief, plan, capture, coach, error.
            table.string("mode").length(20).default("chat");
            table.jsonb("sources").nullable();
            table.jsonb("payload").nullable();
            // web or whatsapp: where the owner asked, and so where the reply goes.
            table.string("channel").length(10).default("web");
            // The WhatsApp message the owner sent, so the reply quotes it.
            table.string("wamid").length(128).nullable();
            table.string("provider").length(40).nullable();
            table.string("model").length(120).nullable();
            table.timestamps();
            table.index(["session_id", "id"]);
            table.index(["status", "created_at"]);
        })
        .await?;

    // Morning and evening briefs, one of each kind per local day.
    tx.schema()
        .create("assistant_briefs", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            // morning or evening.
            table.string("kind").length(10);
            table.date("day");
            table.text("body");
            table.jsonb("data").nullable();
            table.big_integer("message_id").nullable();
            table.timestamp("delivered_at").nullable();
            table.timestamp("seen_at").nullable();
            table.timestamps();
            table.unique(["user_id", "kind", "day"]);
        })
        .await
}
