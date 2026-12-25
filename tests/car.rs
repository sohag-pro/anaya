mod support;

use app::car::{self, State, alerts, papers, trips};
use app::models::{Task, Vehicle, VehicleAlert, VehicleDocument, VehicleEvent, VehiclePosition, VehicleService};
use laravel::http::client::{self, Request};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};
use support::*;

const API: &str = "tracker.example.test/api/";

fn app_with_tracker() -> Application {
    app::testing::configure()
        .with_env("CAR_TRACKER_URL", "https://tracker.example.test")
        .with_env("CAR_TRACKER_API_HASH", "hash-1")
        .with_env("CAR_TRACKER_EMAIL", "owner@example.test")
        .with_env("CAR_TRACKER_PASSWORD", "secret")
        .create()
}

fn at(path: &str) -> String {
    format!("{API}{path}*")
}

fn device(id: u64, speed: f64, timestamp: i64) -> Value {
    json!({
        "id": id, "online": "online", "lat": 23.75, "lng": 90.39, "speed": speed, "course": 45,
        "timestamp": timestamp, "total_distance": 1000.0 + speed,
        "device_data": {"name": format!("Car {id}"), "plate_number": format!("TEST-{id:04}"), "sim_expiration_date": "2027-02-01"},
        "sensors": [{"tag_name": "ignition", "val": true}]
    })
}

fn tracker(devices: Value, events: Value) -> client::HttpFake {
    client::fake()
        .with(&at("get_devices_latest"), json!({ "items": devices }))
        .with(&at("get_events"), json!({ "items": { "data": events } }))
}

#[laravel::test(app = app_with_tracker)]
async fn the_sync_adds_each_car_with_its_tracker_sim(_app: Application) -> laravel::Result<()> {
    let _owner = enrolled_operator().await?;
    let _http = tracker(json!([device(7, 0.0, 1_800_000_000)]), json!([]));
    assert_eq!(car::sync().await?, Ok(1));
    assert_eq!(car::sync().await?, Ok(1));

    let vehicles = Vehicle::query().get().await?;
    assert_eq!(vehicles.len(), 1);
    assert_eq!(vehicles[0].name, "Car 7");
    assert_eq!(vehicles[0].plate.as_deref(), Some("TEST-0007"));
    let sim = VehicleDocument::query()
        .first()
        .await?
        .expect("the SIM expiry is a document");
    assert!(sim.automatic);
    assert_eq!(sim.expires_on.to_string(), "2027-02-01");
    assert_eq!(VehicleDocument::query().count().await?, 1);
    Ok(())
}

#[laravel::test(app = app_with_tracker)]
async fn a_tick_banks_fixes_and_alerts_on_overspeed_once(_app: Application) -> laravel::Result<()> {
    let _owner = enrolled_operator().await?;
    let now = Timestamp::now().as_second();
    let event_time = Timestamp::now()
        .to_zoned_datetime(app::settings::timezone().await?)
        .strftime("%Y-%m-%d %H:%M:%S")
        .to_string();
    let events = json!([
        {"device_id": 7, "type": "overspeed", "time": event_time, "speed": 96},
        {"device_id": 9, "type": "overspeed", "time": event_time, "speed": 120}
    ]);
    {
        let _http = tracker(json!([device(7, 42.0, now)]), events.clone());
        car::sync().await?.unwrap();
        assert_eq!(car::tick().await?, Ok(1));
    }
    let vehicle = Vehicle::query().first().await?.unwrap();
    let position = car::latest_position(vehicle.id).await?.unwrap();
    assert_eq!(position.speed, 42);
    assert_eq!(State::of_position(&position, Timestamp::now()), State::Moving);
    assert_eq!(
        VehicleEvent::query().count().await?,
        1,
        "only this car's events are kept"
    );
    assert_eq!(VehicleAlert::query().count().await?, 1);

    // The same fix and the same event again change nothing.
    let _http = tracker(json!([device(7, 42.0, now)]), events);
    assert_eq!(car::tick().await?, Ok(0));
    assert_eq!(VehiclePosition::query().count().await?, 1);
    assert_eq!(VehicleAlert::query().count().await?, 1);
    Ok(())
}

#[laravel::test(app = app_with_tracker)]
async fn a_refused_hash_signs_in_again_once(_app: Application) -> laravel::Result<()> {
    let http = client::fake()
        .with(&at("login"), json!({ "status": 1, "user_api_hash": "hash-2" }))
        .with(&at("get_devices_latest"), |request: &Request| {
            if request.url().contains("user_api_hash=hash-2") {
                json!({ "items": [device(7, 0.0, 1_800_000_000)] })
            } else {
                json!({ "status": 0, "message": "Wrong credentials" })
            }
        });
    let devices = car::tracker().devices().await.expect("the retry succeeds");
    assert_eq!(devices.len(), 1);
    http.assert_sent_count(3);
    Ok(())
}

#[laravel::test(app = app_with_tracker)]
async fn a_failed_login_latches_the_tracker(_app: Application) -> laravel::Result<()> {
    let http = client::fake()
        .with(&at("login"), json!({ "status": 0, "message": "Wrong credentials" }))
        .with(
            &at("get_devices_latest"),
            json!({ "status": 0, "message": "Wrong credentials" }),
        );
    assert!(car::tracker().devices().await.is_err());
    http.assert_sent_count(2);
    // While latched, nothing reaches the vendor.
    assert!(car::tracker().devices().await.is_err());
    http.assert_sent_count(2);
    Ok(())
}

#[laravel::test(app = app_with_tracker)]
async fn a_screen_read_serves_the_cache_while_the_vendor_is_down(_app: Application) -> laravel::Result<()> {
    {
        let _http = tracker(json!([device(7, 0.0, 1_800_000_000)]), json!([]));
        assert_eq!(car::tracker().devices_cached().await.len(), 1);
    }
    let http = client::fake().with(&at("get_devices_latest"), 503);
    // Fresh for half a minute: no second request.
    assert_eq!(car::tracker().devices_cached().await.len(), 1);
    http.assert_sent_count(0);
    Ok(())
}

#[laravel::test(app = app_with_tracker)]
async fn the_rollup_prefers_the_tracker_report(_app: Application) -> laravel::Result<()> {
    let _owner = enrolled_operator().await?;
    {
        let _http = tracker(json!([device(7, 0.0, 1_800_000_000)]), json!([]));
        car::sync().await?.unwrap();
    }
    let vehicle = Vehicle::query().first().await?.unwrap();
    let http = client::fake().with(
        &at("generate_report"),
        json!({"items": [{"totals": {"distance": {"value": "38.08 Km"}, "speed_max": {"value": "72 kph"}}}]}),
    );
    let zone = laravel::time::tz::TimeZone::UTC;
    let day: laravel::time::civil::Date = "2026-12-24".parse().unwrap();
    let summary = trips::roll_up(&vehicle, day, &zone, &car::config()).await?;
    assert_eq!(summary.distance_km, 38.08);
    http.assert_sent(|request| request.url().contains("date_from=2026-12-24") && request.url().contains("from_time="));
    // Again: the day is replaced, not added.
    trips::roll_up(&vehicle, day, &zone, &car::config()).await?;
    assert_eq!(app::models::VehicleTrip::query().count().await?, 1);
    Ok(())
}

#[laravel::test(app = app_with_tracker)]
async fn the_watch_opens_one_task_and_alerts_once_per_band(_app: Application) -> laravel::Result<()> {
    let owner = enrolled_operator().await?;
    let vehicle = create!(Vehicle {
        device_id: "7".to_owned(),
        name: "Blue hatchback".to_owned(),
        active: true,
    })
    .await?;
    let zone = app::settings::timezone().await?;
    let today = papers::today(&zone);
    create!(VehicleDocument {
        vehicle_id: vehicle.id,
        kind: "insurance".to_owned(),
        label: "Insurance".to_owned(),
        expires_on: today.checked_add(5.days()).unwrap(),
        remind_days: "30,15,7,1".to_owned(),
        automatic: false,
    })
    .await?;
    create!(VehicleService {
        vehicle_id: vehicle.id,
        kind: "engine_oil".to_owned(),
        performed_on: today.checked_sub(200.days()).unwrap(),
        next_due_on: Some(today.checked_sub(20.days()).unwrap()),
    })
    .await?;

    alerts::watch().await?;
    alerts::watch().await?;
    let tasks = Task::query().filter(Task::user_id.eq(owner.id)).get().await?;
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].title, "Renew Insurance for Blue hatchback");
    let kinds: Vec<String> = VehicleAlert::query()
        .get()
        .await?
        .into_iter()
        .map(|alert| alert.kind)
        .collect();
    assert_eq!(kinds.iter().filter(|kind| *kind == "papers").count(), 1);
    assert_eq!(kinds.iter().filter(|kind| *kind == "service").count(), 1);
    assert_eq!(car::badge().await?, 2);
    Ok(())
}

async fn blue_car() -> laravel::Result<Vehicle> {
    create!(Vehicle {
        device_id: "7".to_owned(),
        name: "Blue hatchback".to_owned(),
        plate: Some("TEST-0007".to_owned()),
        active: true,
    })
    .await
}

#[laravel::test]
async fn one_car_opens_straight_to_its_screen(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let vehicle = blue_car().await?;
    app.get("/car")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect_to(format!("/car/{}", vehicle.id));
    app.get(format!("/car/{}", vehicle.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Car/Show")
        .equals("configured", false)
        .equals("detail.vehicle.name", "Blue hatchback")
        .equals("detail.live.state", "offline")
        .equals("badges.car", 0);
    Ok(())
}

#[laravel::test]
async fn papers_and_services_come_from_the_forms(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let vehicle = blue_car().await?;
    let back = format!("/car/{}", vehicle.id);
    app.post(format!("/car/{}/documents", vehicle.id))
        .acting_as(&user)
        .with_session(passed_session())
        .header("referer", &back)
        .form([("kind", "insurance"), ("label", ""), ("expires_on", "2027-01-01")])
        .await
        .assert_redirect_back_with_errors(&["label"]);
    app.post(format!("/car/{}/documents", vehicle.id))
        .acting_as(&user)
        .with_session(passed_session())
        .header("referer", &back)
        .form([
            ("kind", "passport"),
            ("label", "Passport"),
            ("expires_on", "2027-01-01"),
        ])
        .await
        .assert_redirect_back_with_errors(&["kind"]);
    app.post(format!("/car/{}/documents", vehicle.id))
        .acting_as(&user)
        .with_session(passed_session())
        .header("referer", &back)
        .form([
            ("kind", "insurance"),
            ("label", "Insurance 2027"),
            ("expires_on", "2027-01-01"),
            ("remind_days", "7 30"),
        ])
        .await
        .assert_redirect_to(&back);
    let document = VehicleDocument::query().first().await?.unwrap();
    assert_eq!(document.remind_days, "30,7");

    app.post(format!("/car/{}/services", vehicle.id))
        .acting_as(&user)
        .with_session(passed_session())
        .header("referer", &back)
        .form([
            ("kind", "engine_oil"),
            ("performed_on", "2026-06-01"),
            ("odometer_km", "40000"),
        ])
        .await
        .assert_redirect_to(&back);
    let service = VehicleService::query().first().await?.unwrap();
    assert_eq!(service.next_due_km, Some(45_000.0));
    assert_eq!(
        service.next_due_on.map(|day| day.to_string()).as_deref(),
        Some("2026-11-28")
    );
    Ok(())
}
