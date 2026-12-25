mod support;

use app::models::{GridOutage, GridReading, GridRollup, GridState, GridVoltageEvent, VoltageKind};
use app::power;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};
use support::*;

const TOKEN: &str = "test-ingest-token";

fn app_with_token() -> Application {
    app::testing::configure().with_env("GRID_INGEST_TOKEN", TOKEN).create()
}

/// One clock for every test, so gaps between batches come out exact.
fn base() -> Timestamp {
    static BASE: std::sync::OnceLock<Timestamp> = std::sync::OnceLock::new();
    *BASE.get_or_init(Timestamp::now)
}

/// A reading `back` seconds before the test clock.
fn reading(back: i64, ok: bool, volts: f64) -> Value {
    let at = base() - back.seconds();
    json!({
        "ts": at.to_string(),
        "seq": 1000 - back,
        "ok": ok,
        "voltage": ok.then_some(volts),
        "power_w": ok.then_some(42.5),
        "current_ma": ok.then_some(190),
        "switch": ok.then_some(true),
    })
}

async fn send(app: &Application, readings: Vec<Value>) {
    app.post("/api/power/ingest")
        .header("authorization", format!("Bearer {TOKEN}"))
        .json(json!({ "readings": readings }))
        .await
        .assert_ok();
}

#[laravel::test]
async fn ingest_is_refused_until_a_token_is_set(app: Application) {
    app.post("/api/power/ingest")
        .header("authorization", "Bearer anything")
        .json(json!({ "readings": [reading(1, true, 230.0)] }))
        .await
        .assert_status(401);
}

#[laravel::test(app = app_with_token)]
async fn ingest_checks_the_token_and_the_batch(app: Application) -> laravel::Result<()> {
    app.post("/api/power/ingest")
        .header("authorization", "Bearer wrong")
        .json(json!({ "readings": [reading(1, true, 230.0)] }))
        .await
        .assert_status(401);
    app.post("/api/power/ingest")
        .header("authorization", format!("Bearer {TOKEN}"))
        .json(json!({ "readings": [] }))
        .await
        .assert_status(422);
    app.post("/api/power/ingest")
        .header("authorization", format!("Bearer {TOKEN}"))
        .json(json!({ "readings": [{ "ts": "later", "ok": true }] }))
        .await
        .assert_status(422);
    app.post("/api/power/ingest")
        .header("authorization", format!("Bearer {TOKEN}"))
        .json(json!({ "readings": [reading(2, true, 230.0), reading(1, true, 231.0)] }))
        .await
        .assert_ok()
        .assert_json(json!({ "accepted": 2 }));
    assert_eq!(GridReading::query().count().await?, 2);
    Ok(())
}

#[laravel::test(app = app_with_token)]
async fn an_outage_opens_alerts_and_closes(app: Application) -> laravel::Result<()> {
    let _owner = enrolled_operator().await?;
    send(&app, vec![reading(120, true, 230.0), reading(100, true, 230.0)]).await;
    // A blip shorter than the threshold opens nothing.
    send(&app, vec![reading(90, false, 0.0), reading(85, true, 229.0)]).await;
    assert_eq!(GridOutage::query().count().await?, 0);

    send(
        &app,
        vec![
            reading(80, false, 0.0),
            reading(70, false, 0.0),
            reading(60, false, 0.0),
        ],
    )
    .await;
    let outage = GridOutage::query().first().await?.expect("the silence opens an outage");
    assert_eq!(outage.ended_at, None);
    assert!(outage.alerted_down_at.is_some());
    assert!(outage.stable_before_seconds.is_some());

    send(&app, vec![reading(30, true, 228.0)]).await;
    let outage = GridOutage::query().first().await?.unwrap();
    assert_eq!(outage.duration_seconds, Some(55));
    Ok(())
}

#[laravel::test(app = app_with_token)]
async fn replayed_readings_never_reopen_an_outage(app: Application) -> laravel::Result<()> {
    let outage_batch = vec![
        reading(100, true, 230.0),
        reading(80, false, 0.0),
        reading(60, false, 0.0),
    ];
    send(&app, outage_batch.clone()).await;
    send(&app, vec![reading(40, true, 230.0)]).await;
    assert_eq!(GridOutage::query().count().await?, 1);

    // The sidecar resends its backlog after a restart.
    send(&app, outage_batch).await;
    assert_eq!(GridOutage::query().count().await?, 1);
    assert!(GridOutage::query().first().await?.unwrap().ended_at.is_some());
    let state = GridState::query().first().await?.unwrap();
    assert!(state.high_water.is_some());
    Ok(())
}

#[laravel::test(app = app_with_token)]
async fn voltage_events_need_the_margin_to_clear(app: Application) -> laravel::Result<()> {
    send(
        &app,
        vec![
            reading(50, true, 230.0),
            reading(45, true, 255.0),
            reading(40, true, 261.0),
        ],
    )
    .await;
    let event = GridVoltageEvent::query()
        .first()
        .await?
        .expect("high voltage opens an event");
    assert_eq!(event.kind, VoltageKind::High);
    assert_eq!(event.extreme_voltage, 261.0);
    assert!(event.alerted_at.is_some());

    // Back under the threshold but inside the margin: still open.
    send(&app, vec![reading(35, true, 248.0)]).await;
    assert_eq!(GridVoltageEvent::query().first().await?.unwrap().ended_at, None);

    send(&app, vec![reading(30, true, 240.0)]).await;
    let event = GridVoltageEvent::query().first().await?.unwrap();
    assert_eq!(event.duration_seconds, Some(15));
    assert_eq!(GridVoltageEvent::query().count().await?, 1);
    Ok(())
}

#[laravel::test(app = app_with_token)]
async fn a_long_gap_mid_outage_records_the_battery_running_out(app: Application) -> laravel::Result<()> {
    send(
        &app,
        vec![
            reading(1000, true, 230.0),
            reading(980, false, 0.0),
            reading(700, false, 0.0),
        ],
    )
    .await;
    // Nothing for 600 seconds: the server was dark, then the grid came back.
    send(&app, vec![reading(100, true, 230.0)]).await;
    let outage = GridOutage::query().first().await?.unwrap();
    assert_eq!(outage.ips_runtime_seconds, Some(300));
    assert_eq!(outage.dark_seconds(), Some(600));
    assert!(outage.ended_at.is_some());
    Ok(())
}

#[laravel::test(app = app_with_token)]
async fn rollups_fold_finished_minutes_once(app: Application) -> laravel::Result<()> {
    send(
        &app,
        vec![
            reading(200, true, 228.0),
            reading(190, true, 232.0),
            reading(180, false, 0.0),
        ],
    )
    .await;
    let written = power::rollup("smart-plug-ac").await?;
    assert!(written >= 1);
    assert_eq!(power::rollup("smart-plug-ac").await?, 0);
    let rows = GridRollup::query().get().await?;
    let samples: i32 = rows.iter().map(|row| row.samples).sum();
    assert_eq!(samples, 3);
    assert!(rows.iter().any(|row| row.had_outage));
    Ok(())
}

#[laravel::test(app = app_with_token)]
async fn the_power_screen_shows_state_uptime_and_the_log(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    send(
        &app,
        vec![
            reading(400, true, 230.0),
            reading(380, false, 0.0),
            reading(300, false, 0.0),
        ],
    )
    .await;
    app.get("/power")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Power/Index")
        .equals("configured", true)
        .equals("power.state.kind", "outage")
        .has_count("power.uptime", 4)
        .has_count("power.outages", 1)
        .equals("badges.power", 1);
    Ok(())
}

#[laravel::test(app = app_with_token)]
async fn uptime_counts_from_the_oldest_rollup_once_raw_readings_are_pruned(app: Application) -> laravel::Result<()> {
    send(
        &app,
        vec![
            reading(7200, true, 230.0),
            reading(7100, false, 0.0),
            reading(6500, false, 0.0),
        ],
    )
    .await;
    send(&app, vec![reading(6400, true, 230.0)]).await;
    power::rollup("smart-plug-ac").await?;
    // Raw readings past retention are gone; only a fresh one is left.
    GridReading::query().delete().await?;
    send(&app, vec![reading(10, true, 230.0)]).await;
    let day = app::power::stats::uptime("smart-plug-ac", 86_400, base()).await?;
    assert_eq!(day.outages, 1);
    assert!(day.tracked_seconds.unwrap_or(0) >= 7000);
    Ok(())
}
