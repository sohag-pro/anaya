use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // Raw plug readings, every two seconds. Kept for 30 days.
    tx.schema()
        .create("grid_readings", |table| {
            table.id();
            table.string("device").length(40);
            // The sidecar's clock decides transitions; receipt time decides staleness.
            table.timestamp("observed_at");
            table.timestamp("received_at").nullable();
            table.boolean("ok");
            table.double("voltage").nullable();
            table.integer("current_ma").nullable();
            table.double("power_w").nullable();
            table.boolean("switch_on").nullable();
            table.integer("fault").nullable();
            table.unique(["device", "observed_at"]);
            table.index(["device", "received_at"]);
        })
        .await?;

    // One row per device per minute.
    tx.schema()
        .create("grid_rollups", |table| {
            table.id();
            table.string("device").length(40);
            table.timestamp("minute");
            table.integer("samples");
            table.integer("ok_samples");
            table.double("v_min").nullable();
            table.double("v_avg").nullable();
            table.double("v_max").nullable();
            table.double("w_min").nullable();
            table.double("w_avg").nullable();
            table.double("w_max").nullable();
            table.double("a_min").nullable();
            table.double("a_avg").nullable();
            table.double("a_max").nullable();
            table.boolean("had_outage");
            table.unique(["device", "minute"]);
        })
        .await?;

    tx.schema()
        .create("grid_outages", |table| {
            table.id();
            table.string("device").length(40);
            table.timestamp("started_at");
            table.timestamp("ended_at").nullable();
            table.integer("duration_seconds").nullable();
            table.integer("stable_before_seconds").nullable();
            // When the battery ran out and Anaya itself went dark, and when it came back.
            table.timestamp("server_down_at").nullable();
            table.timestamp("recovered_at").nullable();
            table.integer("ips_runtime_seconds").nullable();
            table.timestamp("alerted_down_at").nullable();
            table.timestamp("alerted_up_at").nullable();
            table.timestamps();
            table.index(["device", "started_at"]);
        })
        .await?;

    tx.schema()
        .create("grid_voltage_events", |table| {
            table.id();
            table.string("device").length(40);
            table.string("kind").length(4);
            table.timestamp("started_at");
            table.timestamp("ended_at").nullable();
            table.double("extreme_voltage");
            table.integer("duration_seconds").nullable();
            table.timestamp("alerted_at").nullable();
            table.timestamps();
            table.index(["device", "started_at"]);
        })
        .await?;

    // Per device: the newest reading folded into transitions, and whether the sidecar is quiet.
    tx.schema()
        .create("grid_states", |table| {
            table.id();
            table.string("device").length(40).unique();
            table.timestamp("high_water").nullable();
            table.boolean("sentinel_offline").default(false);
            table.timestamps();
        })
        .await
}
