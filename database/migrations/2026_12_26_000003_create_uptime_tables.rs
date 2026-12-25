use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // A mirror of the monitors in the owner's OneUptime project. Shown as Services.
    tx.schema()
        .create("uptime_monitors", |table| {
            table.id();
            table.string("external_id").length(64).unique();
            table.string("name").length(160);
            table.string("kind").length(60).nullable();
            table.string("target").length(500).nullable();
            table.string("interval").length(60).nullable();
            table.string("status").length(80).nullable();
            table.boolean("operational").default(true);
            table.boolean("offline").default(false);
            table.boolean("paused").default(false);
            table.timestamp("status_since").nullable();
            table.timestamp("last_seen_at");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("uptime_events", |table| {
            table.id();
            table.string("external_id").length(64).unique();
            table.foreign_id("uptime_monitor_id").constrained().cascade_on_delete();
            table.string("status").length(80);
            table.boolean("operational").default(false);
            table.boolean("offline").default(false);
            table.text("root_cause").nullable();
            table.timestamp("started_at");
            table.timestamp("ended_at").nullable();
            // Set when the event belongs in the next digest: down, degraded, shift, blip or up.
            table.string("alert_kind").length(16).nullable();
            table.timestamp("alerted_at").nullable();
            table.timestamps();
            table.index(["uptime_monitor_id", "started_at"]);
            table.index(["alert_kind", "alerted_at"]);
        })
        .await?;

    // One row: where the last sync got to, and how it went.
    tx.schema()
        .create("uptime_syncs", |table| {
            table.id();
            table.big_integer("cursor_ms").nullable();
            table.timestamp("attempted_at").nullable();
            table.timestamp("ok_at").nullable();
            table.text("error").nullable();
            table.timestamp("quiet_from").nullable();
            table.timestamp("quiet_until").nullable();
            table.timestamps();
        })
        .await
}
