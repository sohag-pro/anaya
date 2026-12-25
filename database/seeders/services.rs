//! Sample Services for development and screenshots: `anaya db:seed services`. Fictional monitors
//! with a few weeks of history. A real OneUptime sync replaces them.

use laravel::db::seeder;
use laravel::model::create;
use laravel::time::ToSpan;

use crate::models::{AlertKind, UptimeEvent, UptimeMonitor};

#[seeder]
pub async fn services() -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    let history = now - (60 * 24).hours();
    let samples = [
        ("Website", "https://www.example.com/", true, false),
        ("Shop checkout", "https://shop.example.com/health", true, false),
        ("API", "https://api.example.com/health", false, true),
        ("Status page", "https://status.example.org/", true, false),
        ("Photo library", "https://photos.example.net/", false, false),
        ("Old blog", "https://blog.example.org/", true, false),
    ];
    for (index, (name, target, operational, offline)) in samples.into_iter().enumerate() {
        let paused = name == "Old blog";
        let monitor = create!(UptimeMonitor {
            external_id: format!("sample-{index}"),
            name: name.to_owned(),
            kind: Some("Website".to_owned()),
            target: Some(target.to_owned()),
            interval: Some(if index % 2 == 0 { "* * * * *" } else { "*/5 * * * *" }.to_owned()),
            status: Some(
                match (operational, offline) {
                    (true, _) => "Operational",
                    (false, true) => "Offline",
                    _ => "Degraded",
                }
                .to_owned()
            ),
            operational: operational,
            offline: offline,
            paused: paused,
            last_seen_at: now,
        })
        .await?;
        // A short outage every so often, then the current status.
        let mut cursor = history;
        let mut serial = 0;
        while cursor < now - 2.hours() {
            let outage_at = cursor + ((7 + index as i64 * 3) * 24).hours();
            if outage_at >= now - 2.hours() {
                break;
            }
            for (status, ok, off, from, to) in [
                ("Operational", true, false, cursor, outage_at),
                (
                    "Offline",
                    false,
                    true,
                    outage_at,
                    outage_at + (12 + index as i64 * 7).minutes(),
                ),
            ] {
                create!(UptimeEvent {
                    external_id: format!("sample-{index}-{serial}"),
                    uptime_monitor_id: monitor.id,
                    status: status.to_owned(),
                    operational: ok,
                    offline: off,
                    root_cause: (!ok).then(|| "**Cause**: Response status code 503".to_owned()),
                    started_at: from,
                    ended_at: Some(to),
                    alerted_at: (!ok).then_some(to),
                    alert_kind: (!ok).then_some(AlertKind::Blip),
                })
                .await?;
                serial += 1;
            }
            cursor = outage_at + (12 + index as i64 * 7).minutes();
        }
        let current_from = if operational { cursor } else { now - 25.minutes() };
        if !operational {
            create!(UptimeEvent {
                external_id: format!("sample-{index}-{serial}"),
                uptime_monitor_id: monitor.id,
                status: "Operational".to_owned(),
                operational: true,
                offline: false,
                started_at: cursor,
                ended_at: Some(current_from),
            })
            .await?;
            serial += 1;
        }
        create!(UptimeEvent {
            external_id: format!("sample-{index}-{serial}"),
            uptime_monitor_id: monitor.id,
            status: monitor.status.clone().unwrap_or_default(),
            operational: operational,
            offline: offline,
            root_cause: (!operational).then(|| "**Cause**: Request timed out after 30 seconds".to_owned()),
            started_at: current_from,
        })
        .await?;
        let mut monitor = monitor;
        laravel::model::update!(monitor {
            status_since: Some(current_from)
        })
        .await?;
    }
    Ok(())
}
