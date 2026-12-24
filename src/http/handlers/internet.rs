//! The Internet screen: uplinks, speed tests and LAN devices, with the actions on each device.

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

use crate::internet::devices::{self, ONLINE_SECONDS};
use crate::internet::{self, speed, wan};
use crate::models::{DeviceStatus, NetworkDevice, WanCheck, WanOutage, WanSpeedTest};

const SPEED_TESTS: u64 = 12;
const LINK_OUTAGES: u64 = 20;
const STRIP_DAYS: i64 = 90;
/// Speed presets offered for a cap, in megabits a second each way.
pub const PRESETS: [i64; 3] = [1, 5, 10];

#[laravel::query]
pub struct InternetQuery {
    link: Option<String>,
}

fn status_rank(status: DeviceStatus) -> u8 {
    match status {
        DeviceStatus::New => 0,
        DeviceStatus::Blocked => 1,
        DeviceStatus::Known => 2,
    }
}

fn device_json(device: &NetworkDevice, now: Timestamp) -> Value {
    json!({
        "id": device.id,
        "name": device.display_name(),
        "label": device.label,
        "host": device.host_name,
        "vendor": device.vendor,
        "ip": device.ip,
        "mac": device.mac,
        "port": device.port,
        "status": device.status,
        "online": now.as_second() - device.last_seen_at.as_second() <= ONLINE_SECONDS,
        "firstSeenAt": device.first_seen_at,
        "lastSeenAt": device.last_seen_at,
        "speedDownKbps": device.speed_down_kbps,
        "speedUpKbps": device.speed_up_kbps,
    })
}

fn test_json(test: &WanSpeedTest) -> Value {
    json!({
        "id": test.id,
        "link": test.link,
        "testedAt": test.tested_at,
        "trigger": test.trigger,
        "down": test.down_mbps,
        "up": test.up_mbps,
        "ping": test.ping_ms,
        "jitter": test.jitter_ms,
        "error": test.error,
    })
}

fn outage_json(outage: &WanOutage) -> Value {
    json!({
        "id": outage.id,
        "link": outage.link,
        "startedAt": outage.started_at,
        "endedAt": outage.ended_at,
        "durationSeconds": outage.duration_seconds,
        "reason": outage.reason,
        "alerted": outage.alerted_down_at.is_some(),
    })
}

/// Every uplink checked in the last week, with its latest state.
async fn uplinks(now: Timestamp) -> laravel::Result<Vec<Value>> {
    let since = now - (7 * 24).hours();
    let recent = WanCheck::query()
        .filter(WanCheck::checked_at.ge(since))
        .order_by(WanCheck::checked_at.desc())
        .limit(5000)
        .get()
        .await?;
    let mut latest: Vec<&WanCheck> = Vec::new();
    for check in &recent {
        if !latest.iter().any(|seen| seen.link == check.link) {
            latest.push(check);
        }
    }
    let mut out = Vec::with_capacity(latest.len());
    for check in latest {
        let fresh = now.as_second() - check.checked_at.as_second() <= wan::FRESH_SECONDS;
        let open = WanOutage::query()
            .filter(WanOutage::link.eq(&check.link))
            .filter(WanOutage::ended_at.is_null())
            .order_by(WanOutage::started_at.desc())
            .first()
            .await?;
        let last_speed = WanSpeedTest::query()
            .filter(WanSpeedTest::link.eq(&check.link))
            .filter(WanSpeedTest::error.is_null())
            .order_by(WanSpeedTest::tested_at.desc())
            .first()
            .await?;
        let state = if !check.up {
            "down"
        } else if check.active {
            "active"
        } else {
            "standby"
        };
        out.push(json!({
            "link": check.link,
            "state": if fresh { state } else { "unknown" },
            "checkedAt": check.checked_at,
            "interface": check.interface,
            "routeEnabled": check.route_enabled,
            "rtt": check.rtt_ms,
            "loss": check.loss_pct,
            "downSince": open.as_ref().map(|outage| outage.started_at),
            "reason": open.as_ref().and_then(|outage| outage.reason.clone()),
            "uptime24h": wan::window(&check.link, "24 hours", 24).await?.pct,
            "lastSpeed": last_speed.as_ref().map(test_json),
        }));
    }
    // Active first, then standby, then down, then the rest.
    out.sort_by_key(|uplink| match uplink["state"].as_str() {
        Some("active") => 0,
        Some("standby") => 1,
        Some("down") => 2,
        _ => 3,
    });
    Ok(out)
}

async fn link_detail(link: &str, timezone: &str) -> laravel::Result<Value> {
    let windows = vec![
        wan::window(link, "24 hours", 24).await?,
        wan::window(link, "7 days", 24 * 7).await?,
        wan::window(link, "30 days", 24 * 30).await?,
        wan::window(link, "90 days", 24 * 90).await?,
    ];
    let outages = WanOutage::query()
        .filter(WanOutage::link.eq(link))
        .order_by(WanOutage::started_at.desc())
        .limit(LINK_OUTAGES)
        .get()
        .await?;
    Ok(json!({
        "link": link,
        "windows": windows,
        "days": wan::daily(link, STRIP_DAYS, timezone).await?,
        "outages": outages.iter().map(outage_json).collect::<Vec<_>>(),
    }))
}

/// `GET /internet`.
pub async fn index(Query(query): Query<InternetQuery>) -> laravel::Result<Page> {
    let config = internet::config();
    let now = Timestamp::now();
    let timezone = crate::settings::get_str("general.timezone").await?;
    let mut rows = NetworkDevice::query().get().await?;
    rows.sort_by(|a, b| {
        status_rank(a.status)
            .cmp(&status_rank(b.status))
            .then(b.last_seen_at.cmp(&a.last_seen_at))
    });
    let count = |status: DeviceStatus| rows.iter().filter(|device| device.status == status).count();
    let tests = WanSpeedTest::query()
        .order_by(WanSpeedTest::tested_at.desc())
        .limit(SPEED_TESTS)
        .get()
        .await?;
    let detail = match query.link.as_deref() {
        Some(link) => Some(link_detail(link, &timezone).await?),
        None => None,
    };
    Ok(inertia::render(
        "Internet/Index",
        props! {
            configured => config.configured(),
            monitoring => internet::monitoring().await?,
            writes => internet::writes().await?,
            router => internet::health().await?,
            uplinks => uplinks(now).await?,
            tests => tests.iter().map(test_json).collect::<Vec<_>>(),
            counts => json!({
                "all": rows.len(),
                "new": count(DeviceStatus::New),
                "known": count(DeviceStatus::Known),
                "blocked": count(DeviceStatus::Blocked),
            }),
            devices => rows.iter().map(|device| device_json(device, now)).collect::<Vec<_>>(),
            presets => PRESETS,
            detail => detail,
            timezone => timezone,
        },
    ))
}

async fn device(id: u64) -> laravel::Result<NetworkDevice> {
    NetworkDevice::find(id).await?.or_abort(404)
}

fn outcome(result: devices::Outcome) -> Redirect {
    match result {
        Ok(message) => Redirect::back().with("status", message),
        Err(message) => Redirect::back().with("error", message),
    }
}

/// `POST /internet/devices/{id}/{action}`: allow, block, unblock, unlimit or forget.
pub async fn act(Params((id, action)): Params<(u64, String)>) -> laravel::Result<Redirect> {
    let router = internet::router();
    let mut found = device(id).await?;
    let result = match action.as_str() {
        "allow" => devices::allow(&router, &mut found).await?,
        "block" => devices::block(&router, &mut found).await?,
        "unblock" => devices::unblock(&router, &mut found).await?,
        "unlimit" => devices::unlimit(&router, &mut found).await?,
        "forget" => devices::forget(&router, found).await?,
        _ => laravel::abort!(404),
    };
    Ok(outcome(result))
}

/// `POST /internet/devices/{id}/rename` with `name`.
pub async fn rename(Params(id): Params<u64>, request: Request) -> laravel::Result<Redirect> {
    let body: Value = request.json().unwrap_or(Value::Null);
    let name = body.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
    let mut found = device(id).await?;
    Ok(outcome(devices::rename(&internet::router(), &mut found, &name).await?))
}

/// `POST /internet/devices/{id}/limit` with `mbps`, one of the presets.
pub async fn limit(Params(id): Params<u64>, request: Request) -> laravel::Result<Redirect> {
    let body: Value = request.json().unwrap_or(Value::Null);
    let Some(mbps) = body
        .get("mbps")
        .and_then(Value::as_i64)
        .filter(|mbps| PRESETS.contains(mbps))
    else {
        return Ok(Redirect::back().with("error", "Choose one of the speed limits."));
    };
    let mut found = device(id).await?;
    let kbps = mbps * 1024;
    Ok(outcome(
        devices::limit(&internet::router(), &mut found, kbps, kbps).await?,
    ))
}

/// `POST /internet/sweep`: read the LAN now.
pub async fn sweep() -> laravel::Result<Redirect> {
    let config = internet::config();
    if !config.configured() {
        return Ok(Redirect::back().with("error", internet::NOT_CONFIGURED));
    }
    let owner = internet::alerts::owner().await?.map(|user| user.id);
    let result = devices::sweep(&internet::router(), &config, owner).await?;
    Ok(match result {
        Ok(fresh) => {
            for mut found in fresh.iter().cloned() {
                internet::alerts::send_new_device(&mut found).await?;
            }
            Redirect::back().with(
                "status",
                match fresh.len() {
                    0 => "Checked the network. Nothing new.".to_owned(),
                    1 => "Checked the network. 1 new device.".to_owned(),
                    n => format!("Checked the network. {n} new devices."),
                },
            )
        }
        Err(error) => Redirect::back().with("error", error.to_string()),
    })
}

/// `POST /internet/speedtest`: test the active uplink now.
pub async fn speedtest() -> laravel::Result<Redirect> {
    let config = internet::config();
    if !config.configured() {
        return Ok(Redirect::back().with("error", internet::NOT_CONFIGURED));
    }
    Ok(
        match speed::maybe_run(&internet::router(), &config, speed::Trigger::Manual).await? {
            Ok(test) => match (&test.error, test.down_mbps, test.up_mbps) {
                (None, Some(down), Some(up)) => Redirect::back().with(
                    "status",
                    format!(
                        "{down} Mb/s down, {up} Mb/s up through {}.",
                        test.link.unwrap_or_default()
                    ),
                ),
                (error, _, _) => Redirect::back().with(
                    "error",
                    format!("The speed test failed. {}", error.clone().unwrap_or_default()),
                ),
            },
            Err(skipped) => Redirect::back().with("error", skipped.message()),
        },
    )
}
