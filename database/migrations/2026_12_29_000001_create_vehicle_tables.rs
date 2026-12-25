use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // One row per tracker device. The nightly sync fills the tracker fields; `active` is the owner's.
    tx.schema()
        .create("vehicles", |table| {
            table.id();
            table.string("device_id").length(40).unique();
            table.string("imei").length(32).nullable();
            table.string("name");
            table.string("plate").length(64).nullable();
            table.string("model").nullable();
            table.boolean("active").default(true);
            table.timestamp("last_synced_at").nullable();
            table.timestamp("last_fix_at").nullable();
            table.timestamps();
        })
        .await?;

    // A banked fix every few minutes. Kept for CAR_POSITIONS_RETAIN_DAYS.
    tx.schema()
        .create("vehicle_positions", |table| {
            table.id();
            table.foreign_id("vehicle_id").constrained().cascade_on_delete();
            table.timestamp("recorded_at");
            table.double("lat");
            table.double("lng");
            table.integer("speed").default(0);
            table.integer("course").default(0);
            table.boolean("ignition").nullable();
            table.double("odometer_km").nullable();
            table.double("engine_hours").nullable();
            table.integer("battery").nullable();
            table.integer("gsm").nullable();
            table.integer("satellites").nullable();
            table.unique(["vehicle_id", "recorded_at"]);
        })
        .await?;

    // One summary per vehicle per day, from the tracker's report or the banked positions.
    tx.schema()
        .create("vehicle_trips", |table| {
            table.id();
            table.foreign_id("vehicle_id").constrained().cascade_on_delete();
            table.date("day");
            table.double("distance_km");
            table.integer("top_speed");
            table.double("engine_hours");
            table.integer("moving_seconds");
            table.integer("idle_seconds");
            table.integer("stop_seconds");
            table.string("source").length(10);
            table.timestamps();
            table.unique(["vehicle_id", "day"]);
        })
        .await?;

    // Tracker events such as overspeed or a geofence crossing.
    tx.schema()
        .create("vehicle_events", |table| {
            table.id();
            table.foreign_id("vehicle_id").constrained().cascade_on_delete();
            table.string("kind").length(64);
            table.timestamp("occurred_at");
            table.text("detail").nullable();
            table.integer("speed").nullable();
            table.string("zone").nullable();
            table.unique(["vehicle_id", "kind", "occurred_at"]);
        })
        .await?;

    // Papers that expire: tax token, fitness, insurance and the like.
    tx.schema()
        .create("vehicle_documents", |table| {
            table.id();
            table.foreign_id("vehicle_id").constrained().cascade_on_delete();
            table.string("kind").length(32);
            table.string("label").length(120);
            table.date("issued_on").nullable();
            table.date("expires_on");
            // Days before the expiry that remind, such as "30,15,7,1".
            table.string("remind_days").length(60);
            // Filled from the tracker's own SIM expiry; the sync keeps it current.
            table.boolean("automatic").default(false);
            table.timestamp("last_alerted_at").nullable();
            table.timestamps();
            table.index(["vehicle_id", "expires_on"]);
        })
        .await?;

    // Maintenance done, with when the next one is due by date or distance.
    tx.schema()
        .create("vehicle_services", |table| {
            table.id();
            table.foreign_id("vehicle_id").constrained().cascade_on_delete();
            table.string("kind").length(32);
            table.date("performed_on");
            table.double("odometer_km").nullable();
            table.date("next_due_on").nullable();
            table.double("next_due_km").nullable();
            table.text("notes").nullable();
            table.timestamp("last_alerted_at").nullable();
            table.timestamps();
            table.index(["vehicle_id", "performed_on"]);
        })
        .await?;

    // One row per alert ever sent, so a repeat poll never sends it twice.
    tx.schema()
        .create("vehicle_alerts", |table| {
            table.id();
            table.foreign_id("vehicle_id").constrained().cascade_on_delete();
            table.string("kind").length(32);
            table.string("dedupe_key").unique();
            table.timestamp("sent_at").nullable();
        })
        .await?;

    Ok(())
}
