mod support;

use app::internet::{self, devices, wan};
use app::models::{AlertDelivery, DeviceStatus, NetworkDevice, WanOutage};
use laravel::Application;
use laravel::http::client;
use serde_json::{Value, json};
use support::*;

const REST: &str = "router.example.test/rest/";

fn app_with_router() -> Application {
    app::testing::configure()
        .with_env("MIKROTIK_HOST", "router.example.test")
        .with_env("MIKROTIK_USER", "anaya")
        .with_env("MIKROTIK_PASSWORD", "secret")
        .create()
}

fn at(path: &str) -> String {
    format!("{REST}{path}")
}

fn lan(leases: Value, bindings: Value) -> client::HttpFake {
    client::fake()
        .with(&at("ip/dhcp-server/lease"), leases)
        .with(&at("ip/arp"), json!([]))
        .with(
            &at("interface/bridge/host"),
            json!([{ "mac-address": "aa:00:00:00:00:01", "interface": "ether2" }]),
        )
        .with(&at("ip/hotspot/ip-binding"), bindings)
}

fn lease(id: &str, mac: &str, ip: &str, host: &str) -> Value {
    json!({ ".id": id, "mac-address": mac, "address": ip, "host-name": host, "server": "defconf", "dynamic": "true" })
}

#[laravel::test(app = app_with_router)]
async fn the_first_sweep_is_quiet_and_later_arrivals_alert(_app: Application) -> laravel::Result<()> {
    let _owner = enrolled_operator().await?;
    {
        let _http = lan(
            json!([lease("*1", "aa:00:00:00:00:01", "192.168.88.10", "phone")]),
            json!([]),
        );
        assert_eq!(internet::poll().await?, Ok(0));
    }
    let phone = NetworkDevice::query()
        .first()
        .await?
        .expect("the sweep records the phone");
    assert_eq!(phone.mac, "AA:00:00:00:00:01");
    assert_eq!(phone.port.as_deref(), Some("ether2"));
    assert_eq!(phone.alert_delivery, AlertDelivery::Skipped);

    let _http = lan(
        json!([
            lease("*1", "aa:00:00:00:00:01", "192.168.88.10", "phone"),
            lease("*2", "aa:00:00:00:00:02", "192.168.88.11", "tablet"),
            lease("*3", "aa:00:00:00:00:03", "192.168.88.12", "tv"),
        ]),
        json!([{ ".id": "*b", "mac-address": "AA:00:00:00:00:03", "type": "blocked", "comment": "by hand" }]),
    );
    assert_eq!(internet::poll().await?, Ok(1));
    let tablet = NetworkDevice::query()
        .filter(NetworkDevice::mac.eq("AA:00:00:00:00:02"))
        .first()
        .await?
        .unwrap();
    assert_eq!(tablet.status, DeviceStatus::New);
    // No browser took the push, so it waits for the digest.
    assert_eq!(tablet.alert_delivery, AlertDelivery::Pending);
    let tv = NetworkDevice::query()
        .filter(NetworkDevice::mac.eq("AA:00:00:00:00:03"))
        .first()
        .await?
        .unwrap();
    assert_eq!(tv.status, DeviceStatus::Blocked);
    assert_eq!(tv.alert_delivery, AlertDelivery::Skipped);
    Ok(())
}

#[laravel::test(app = app_with_router)]
async fn allowing_a_device_pins_its_lease_and_bypasses_the_hotspot(_app: Application) -> laravel::Result<()> {
    let _owner = enrolled_operator().await?;
    {
        let _http = lan(
            json!([lease("*1", "aa:00:00:00:00:01", "192.168.88.10", "phone")]),
            json!([]),
        );
        internet::poll().await?.unwrap();
    }
    let mut phone = NetworkDevice::query().first().await?.unwrap();
    let http = lan(
        json!([lease("*1", "aa:00:00:00:00:01", "192.168.88.10", "phone")]),
        json!([]),
    )
    .with(&at("ip/dhcp-server/lease/make-static"), json!([]))
    .with(&at("ip/dhcp-server/lease/*1"), json!({}));
    let outcome = devices::allow(&internet::router(), &mut phone).await?;
    assert_eq!(outcome, Ok("Allowed phone. It keeps 192.168.88.10.".to_owned()));
    assert_eq!(phone.status, DeviceStatus::Known);
    http.assert_sent(|request| {
        request.url().ends_with("/rest/ip/hotspot/ip-binding")
            && String::from_utf8_lossy(request.body()).contains("\"type\":\"bypassed\"")
            && String::from_utf8_lossy(request.body()).contains("\"comment\":\"anaya:bypassed phone\"")
    });
    http.assert_sent(|request| request.url().ends_with("/rest/ip/dhcp-server/lease/make-static"));
    Ok(())
}

#[laravel::test(app = app_with_router)]
async fn with_router_changes_off_actions_leave_the_router_alone(_app: Application) -> laravel::Result<()> {
    let _owner = enrolled_operator().await?;
    {
        let _http = lan(
            json!([lease("*1", "aa:00:00:00:00:01", "192.168.88.10", "phone")]),
            json!([]),
        );
        internet::poll().await?.unwrap();
    }
    app::settings::put("internet.writes", &json!(false), None).await?;
    let mut phone = NetworkDevice::query().first().await?.unwrap();
    let http = client::fake();
    let outcome = devices::block(&internet::router(), &mut phone).await?;
    assert_eq!(
        outcome,
        Err("Router changes are off. Turn them on to block devices.".to_owned())
    );
    http.assert_nothing_sent();
    assert_eq!(
        devices::rename(&internet::router(), &mut phone, "Sam's phone").await?,
        Ok("Renamed to Sam's phone.".to_owned())
    );
    http.assert_nothing_sent();
    Ok(())
}

#[laravel::test(app = app_with_router)]
async fn an_uplink_that_stays_down_opens_an_outage_and_alerts(_app: Application) -> laravel::Result<()> {
    let _owner = enrolled_operator().await?;
    let routes = json!([
        { "dst-address": "0.0.0.0/0", "gateway": "100.64.0.1", "immediate-gw": "100.64.0.1%ether1", "distance": "1", "active": "true", "comment": "Fiber" },
    ]);
    let down = || {
        client::fake()
            .with(&at("ip/route"), routes.clone())
            .with(&at("interface"), json!([{ "name": "ether1", "running": "true" }]))
            .with(&at("ping"), json!([{ "sent": "3", "received": "0" }]))
    };
    for _ in 0..2 {
        let _http = down();
        let samples = internet::watch().await?.unwrap();
        assert!(!samples[0].up);
    }
    let outage = WanOutage::query().first().await?.expect("an outage opens");
    assert_eq!(outage.reason.as_deref(), Some("The gateway 100.64.0.1 doesn't answer"));
    assert!(outage.alerted_down_at.is_some());

    let _http = client::fake()
        .with(&at("ip/route"), routes.clone())
        .with(&at("interface"), json!([{ "name": "ether1", "running": "true" }]))
        .with(&at("ping"), json!([{ "sent": "3", "received": "3", "avg-rtt": "9ms" }]));
    let samples = internet::watch().await?.unwrap();
    assert!(samples[0].up);
    assert_eq!(samples[0].rtt_ms, Some(9.0));
    let outage = WanOutage::find(outage.id).await?.unwrap();
    assert!(outage.ended_at.is_some());

    let day = wan::window("Fiber", "24 hours", 24).await?;
    assert_eq!(day.outages, 1);
    assert_eq!(day.pct, Some(33.33));
    Ok(())
}

#[laravel::test]
async fn without_a_router_the_screen_explains_the_setup(app: Application) -> laravel::Result<()> {
    use laravel::testing::prelude::*;
    let user = enrolled_operator().await?;
    app.get("/internet")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .component("Internet/Index")
        .equals("configured", false)
        .has_count("devices", 0);
    Ok(())
}

#[laravel::test(app = app_with_router)]
async fn the_screen_lists_devices_and_acts_on_them(app: Application) -> laravel::Result<()> {
    use laravel::testing::prelude::*;
    let user = enrolled_operator().await?;
    {
        let _http = lan(
            json!([lease("*1", "aa:00:00:00:00:01", "192.168.88.10", "phone")]),
            json!([]),
        );
        internet::poll().await?.unwrap();
    }
    let phone = NetworkDevice::query().first().await?.unwrap();
    app.get("/internet")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .component("Internet/Index")
        .equals("configured", true)
        .equals("writes", true)
        .equals("counts.new", 1)
        .equals("devices.0.name", "phone")
        .equals("devices.0.online", true)
        .equals("badges.internet", 1);

    app.post(format!("/internet/devices/{}/limit", phone.id))
        .json(json!({ "mbps": 7 }))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect()
        .assert_session_has("error", "Choose one of the speed limits.");

    let http = client::fake().with(&at("queue/simple"), json!([]));
    app.post(format!("/internet/devices/{}/limit", phone.id))
        .json(json!({ "mbps": 5 }))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect()
        .assert_session_has("status", "Capped phone at 5 Mbps each way.");
    http.assert_sent(|request| String::from_utf8_lossy(request.body()).contains("\"max-limit\":\"5120000/5120000\""));
    Ok(())
}
