mod support;

use app::server;
use laravel::Application;
use laravel::http::client;
use laravel::testing::prelude::*;
use serde_json::json;
use support::*;

const API: &str = "nas.example.test/api/v2.0/";

fn app_with_truenas() -> Application {
    app::testing::configure()
        .with_env("TRUENAS_HOST", "nas.example.test")
        .with_env("TRUENAS_API_KEY", "key-1")
        .with_env("TRUENAS_INTERFACE", "eth0")
        .create()
}

fn healthy() -> client::HttpFake {
    let at = |path: &str| format!("{API}{path}");
    client::fake()
        .with(&at("system/info"), json!({ "hostname": "nas", "version": "25.04", "physmem": 1000, "cores": 4, "uptime_seconds": 90000 }))
        .with(&at("pool/dataset/details"), json!([{ "name": "tank", "used": { "parsed": 600 }, "available": { "parsed": 2400 } }]))
        .with(&at("pool"), json!([{ "name": "tank", "status": "ONLINE", "healthy": true, "topology": { "data": [{ "children": [{ "disk": "sda" }] }] } }]))
        .with(&at("app"), json!([{ "name": "media", "state": "RUNNING" }]))
        .with(&at("alert/list"), json!([{ "level": "WARNING", "formatted": "A disk is warm.", "dismissed": false }]))
        .with(&at("docker/status"), json!({ "status": "RUNNING" }))
        .with(&at("disk/temperatures"), json!({ "sda": 41 }))
        .with(&at("disk"), json!([{ "name": "sda", "model": "WDC WD40EFRX" }]))
        .with(&at("reporting/netdata_get_data"), json!([{ "name": "cpu", "legend": ["time", "cpu"], "data": [[0, 12.0]] }]))
        .with(&at("virt/instance"), 404)
}

#[laravel::test]
async fn without_truenas_the_screen_explains_the_setup(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    app.get("/server")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .component("Server/Index")
        .equals("configured", false)
        .equals("snapshot", serde_json::Value::Null);
    Ok(())
}

#[laravel::test(app = app_with_truenas)]
async fn a_refresh_stores_the_snapshot_and_the_screen_shows_it(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let http = healthy();
    app.post("/server/refresh")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect()
        .assert_session_has("status", "Updated just now.");
    http.assert_sent(|request| {
        request.url().ends_with("/api/v2.0/system/info") && request.header("authorization") == Some("Bearer key-1")
    });

    app.get("/server")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .component("Server/Index")
        .equals("configured", true)
        .equals("check.ok", true)
        .equals("check.stale", false)
        .equals("snapshot.system.hostname", "nas")
        .equals("snapshot.pools.0.size", 3000)
        .equals("snapshot.disks.0.pool", "tank")
        .equals("snapshot.disks.0.temperature", 41.0)
        .equals("snapshot.network.interface", "eth0")
        .has_count("snapshot.instances", 0);
    Ok(())
}

#[laravel::test(app = app_with_truenas)]
async fn a_failed_refresh_keeps_the_last_good_snapshot(_app: Application) -> laravel::Result<()> {
    {
        let _http = healthy();
        assert_eq!(server::refresh().await?, None);
    }
    let _down = client::fake().with(&format!("{API}*"), 500);
    let failure = server::refresh().await?.expect("the refresh fails");
    assert_eq!(failure.reason(), "failed");
    assert!(!failure.message().contains("nas.example.test"));

    let row = server::current().await?;
    assert!(!row.ok);
    assert!(server::stale(&row, laravel::time::Timestamp::now()));
    assert!(
        row.data
            .as_deref()
            .is_some_and(|data| data.contains("\"hostname\":\"nas\""))
    );
    assert!(row.ok_at.is_some());
    Ok(())
}
