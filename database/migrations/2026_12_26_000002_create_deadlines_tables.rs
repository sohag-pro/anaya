use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("deadline_feeds", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("name").length(120);
            // A private subscription link: encrypted, and never shown, logged or copied once saved.
            table.text("url");
            table.string("source_timezone").length(64);
            table.boolean("active").default(true);
            table.string("http_etag").length(255).nullable();
            table.string("http_last_modified").length(64).nullable();
            table.timestamp("last_synced_at").nullable();
            table.string("last_sync_status").length(16).nullable();
            table.text("last_sync_error").nullable();
            table.integer("event_count").default(0);
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("deadline_events", |table| {
            table.id();
            table.foreign_id("deadline_feed_id").constrained().cascade_on_delete();
            table.string("uid").length(255);
            table.string("summary").length(500);
            table.text("description").nullable();
            table.string("location").length(500).nullable();
            table.timestamp("starts_at");
            table.timestamp("ends_at").nullable();
            table.boolean("all_day").default(false);
            // When it is due: the start time, or 23:59:59 in the feed's timezone for an all-day event.
            table.timestamp("due_at").index();
            table.integer("sequence").default(0);
            table.string("source_last_modified").length(32).nullable();
            table.boolean("is_deadline").default(false);
            table.string("user_override").length(8).nullable();
            table.timestamp("canceled_at").nullable();
            table.char("raw_hash").length(64);
            table.timestamps();
            table.unique(["deadline_feed_id", "uid"]);
            table.index(["deadline_feed_id", "canceled_at"]);
        })
        .await?;

    tx.schema()
        .create("deadline_reminders", |table| {
            table.id();
            table.foreign_id("deadline_event_id").constrained().cascade_on_delete();
            table.timestamp("fire_at");
            table.string("lead").length(8);
            table.string("channel").length(16);
            table.string("status").length(16).default("pending");
            table.timestamp("sent_at").nullable();
            table.text("error").nullable();
            table.timestamps();
            table.index(["status", "fire_at"]);
        })
        .await
}
