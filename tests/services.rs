mod support;

use app::uptime;
use laravel::Application;
use laravel::http::client;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value, json};
use support::*;

const MONITORS: &str = "status.example.test/api/monitor/get-list*";
const TIMELINE: &str = "status.example.test/api/monitor-status-timeline/get-list*";

fn app_with_oneuptime() -> Application {
    app::testing::configure()
        .with_env("ONEUPTIME_URL", "https://status.example.test")
        .with_env("ONEUPTIME_PROJECT_ID", "project-1")
        .with_env("ONEUPTIME_API_KEY", "key-1")
        .create()
}

fn monitor(id: &str, name: &str, operational: bool) -> Value {
    json!({
        "_id": id,
        "name": name,
        "monitorType": "Website",
        "monitoringInterval": "*/5 * * * *",
        "monitorSteps": { "monitorStepsInstanceArray": [
            { "monitorDestination": format!("https://{name}.example.com/health") }
        ] },
        "currentMonitorStatus": { "name": if operational { "Operational" } else { "Offline" }, "isOperationalState": operational, "isOfflineState": !operational },
    })
}

#[laravel::test]
async fn without_oneuptime_the_screen_explains_the_setup(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    app.get("/services")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .component("Services/Index")
        .equals("configured", false)
        .has_count("monitors", 0);
    Ok(())
}

#[laravel::test(app = app_with_oneuptime)]
async fn the_board_lists_monitors_worst_first_and_opens_one(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let now = laravel::now().timestamp();
    let _http = client::fake()
        .with(
            MONITORS,
            json!({ "count": 2, "data": [monitor("m1", "web", true), monitor("m2", "api", false)] }),
        )
        .with(
            TIMELINE,
            json!({ "count": 1, "data": [{
                "_id": "e1", "monitorId": "m2", "startsAt": (now - 10.minutes()).to_string(),
                "updatedAt": (now - 10.minutes()).to_string(),
                "monitorStatus": { "name": "Offline", "isOperationalState": false, "isOfflineState": true },
            }] }),
        );
    uptime::sync().await?.expect("sync");

    app.get("/services")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .equals("configured", true)
        .equals("counts.offline", 1)
        .equals("counts.online", 1)
        .equals("monitors.0.name", "api")
        .equals("monitors.0.state", "offline")
        .equals("monitors.0.interval", "Every 5 minutes")
        .equals("monitors.0.downSince", (now - 10.minutes()).to_string())
        .equals("monitors.1.domain", "example.com")
        .equals("badges.services", 1)
        .equals("detail", Value::Null);

    let api = app::models::UptimeMonitor::query()
        .filter(app::models::UptimeMonitor::external_id.eq("m2"))
        .first()
        .await?
        .unwrap();
    app.get(format!("/services?monitor={}", api.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .equals("detail.monitor.name", "api")
        .equals(
            "detail.link",
            "https://status.example.test/dashboard/project-1/monitors/m2",
        )
        .has_count("detail.windows", 4)
        .has_count("detail.days", 90);
    Ok(())
}
