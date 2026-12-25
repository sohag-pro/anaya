use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // Every device seen on the LAN, by MAC. The router's hotspot binding decides its status.
    tx.schema()
        .create("network_devices", |table| {
            table.id();
            table.foreign_id("user_id").nullable().constrained().null_on_delete();
            table.string("mac").length(17).unique();
            table.string("vendor").length(120).nullable();
            table.string("ip").length(45).nullable();
            table.string("host_name").length(120).nullable();
            table.string("label").length(60).nullable();
            table.string("port").length(40).nullable();
            table.string("status").length(10).default("new");
            table.timestamp("approved_at").nullable();
            table.timestamp("blocked_at").nullable();
            table.integer("speed_down_kbps").nullable();
            table.integer("speed_up_kbps").nullable();
            table.timestamp("first_seen_at");
            table.timestamp("last_seen_at");
            table.string("alert_delivery").length(10).default("pending");
            table.timestamp("alerted_at").nullable();
            table.string("lease_ref").length(32).nullable();
            table.timestamps();
            table.index(["status", "alert_delivery"]);
        })
        .await?;

    // One row per uplink per minute.
    tx.schema()
        .create("wan_checks", |table| {
            table.id();
            table.string("link").length(80);
            table.timestamp("checked_at");
            table.boolean("up");
            table.boolean("active");
            table.boolean("route_enabled");
            table.boolean("iface_running");
            table.string("interface").length(60).nullable();
            table.double("rtt_ms").nullable();
            table.small_integer("loss_pct").nullable();
            table.index(["link", "checked_at"]);
            table.index(["checked_at"]);
        })
        .await?;

    tx.schema()
        .create("wan_outages", |table| {
            table.id();
            table.string("link").length(80);
            table.timestamp("started_at");
            table.timestamp("ended_at").nullable();
            table.integer("duration_seconds").nullable();
            table.string("reason").length(120).nullable();
            table.timestamp("alerted_down_at").nullable();
            table.timestamp("alerted_up_at").nullable();
            table.timestamps();
            table.index(["link", "started_at"]);
        })
        .await?;

    tx.schema()
        .create("wan_speed_tests", |table| {
            table.id();
            table.string("link").length(80).nullable();
            table.timestamp("tested_at");
            table.string("trigger").length(16);
            table.double("down_mbps").nullable();
            table.double("up_mbps").nullable();
            table.double("ping_ms").nullable();
            table.double("jitter_ms").nullable();
            table.big_integer("bytes_down").default(0);
            table.big_integer("bytes_up").default(0);
            table.integer("load_kbps").nullable();
            table.string("server").length(120).nullable();
            table.string("error").length(300).nullable();
            table.timestamps();
            table.index(["tested_at"]);
        })
        .await
}
