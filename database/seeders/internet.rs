//! Sample Internet data for development and screenshots: `anaya db:seed internet`. Fictional
//! devices, two uplinks with a few weeks of checks, outages and speed tests.

use laravel::db::seeder;
use laravel::model::create;
use laravel::time::{Timestamp, ToSpan};

use crate::models::{AlertDelivery, DeviceStatus, NetworkDevice, WanCheck, WanOutage, WanSpeedTest};

#[seeder]
pub async fn internet() -> laravel::Result<()> {
    let now = Timestamp::now();
    let devices = [
        (
            "02:1A:11:00:00:01",
            Some("Living room TV"),
            Some("tv-living"),
            Some("LG Electronics"),
            "192.168.88.20",
            Some("ether3"),
            DeviceStatus::Known,
            1,
            None,
        ),
        (
            "02:1A:11:00:00:02",
            Some("Sam's phone"),
            Some("sams-phone"),
            Some("Apple"),
            "192.168.88.31",
            None,
            DeviceStatus::Known,
            3,
            None,
        ),
        (
            "02:1A:11:00:00:03",
            None,
            Some("ESP-3F21A0"),
            Some("Espressif"),
            "192.168.88.57",
            None,
            DeviceStatus::New,
            2,
            None,
        ),
        (
            "02:1A:11:00:00:04",
            Some("Work laptop"),
            Some("laptop-01"),
            Some("Intel"),
            "192.168.88.44",
            Some("ether2"),
            DeviceStatus::Known,
            1,
            Some(10_240),
        ),
        (
            "02:1A:11:00:00:05",
            None,
            None,
            Some("Xiaomi Communications"),
            "192.168.88.73",
            None,
            DeviceStatus::Blocked,
            600,
            None,
        ),
        (
            "02:1A:11:00:00:06",
            Some("Printer"),
            Some("printer"),
            Some("Brother Industries"),
            "192.168.88.9",
            Some("ether4"),
            DeviceStatus::Known,
            5,
            None,
        ),
        (
            "02:1A:11:00:00:07",
            Some("Guest tablet"),
            Some("tablet"),
            Some("Samsung Electronics"),
            "192.168.88.66",
            None,
            DeviceStatus::Known,
            4_000,
            Some(5_120),
        ),
    ];
    for (mac, label, host, vendor, ip, port, status, minutes_ago, cap) in devices {
        create!(NetworkDevice {
            mac: mac.to_owned(),
            label: label.map(str::to_owned),
            host_name: host.map(str::to_owned),
            vendor: vendor.map(str::to_owned),
            ip: Some(ip.to_owned()),
            port: port.map(str::to_owned),
            status: status,
            approved_at: (status == DeviceStatus::Known).then_some(now - 240.hours()),
            blocked_at: (status == DeviceStatus::Blocked).then_some(now - 48.hours()),
            speed_down_kbps: cap,
            speed_up_kbps: cap,
            first_seen_at: now - 240.hours(),
            last_seen_at: now - i64::from(minutes_ago).minutes(),
            alert_delivery: if status == DeviceStatus::New {
                AlertDelivery::Sent
            } else {
                AlertDelivery::Skipped
            },
        })
        .await?;
    }

    // A minute-by-minute history is a lot of rows: sample every ten minutes for 40 days instead.
    let links = [("Fiber", "ether1", true, 9.0), ("LTE backup", "lte1", false, 38.0)];
    for (link, interface, active, rtt) in links {
        let mut at = now - (40 * 24).hours();
        let mut step = 0_i64;
        while at <= now {
            let down = link == "Fiber" && (step % 997 == 0 || (step > 5200 && step < 5203));
            create!(WanCheck {
                link: link.to_owned(),
                checked_at: at,
                up: !down,
                active: active && !down,
                route_enabled: true,
                iface_running: true,
                interface: Some(interface.to_owned()),
                rtt_ms: (!down).then_some(rtt + (step % 7) as f64 * 0.8),
                loss_pct: Some(if down { 100 } else { 0 }),
            })
            .await?;
            at += 10.minutes();
            step += 1;
        }
    }
    for (hours_ago, minutes, reason) in [
        (30 * 24 + 5, 34, "The gateway 100.64.0.1 doesn't answer"),
        (12 * 24 + 2, 8, "Link down: ether1 isn't running"),
        (2 * 24 + 7, 22, "The gateway 100.64.0.1 doesn't answer"),
    ] {
        let started = now - i64::from(hours_ago).hours();
        create!(WanOutage {
            link: "Fiber".to_owned(),
            started_at: started,
            ended_at: Some(started + i64::from(minutes).minutes()),
            duration_seconds: Some(minutes * 60),
            reason: Some(reason.to_owned()),
            alerted_down_at: Some(started + 2.minutes()),
            alerted_up_at: Some(started + i64::from(minutes).minutes()),
        })
        .await?;
    }

    for (hours_ago, down, up, ping, trigger) in [
        (3, 94.6, 41.2, 9.1, "auto"),
        (7, 92.1, 40.8, 9.4, "auto"),
        (11, 95.3, 39.9, 8.8, "manual"),
        (15, 61.0, 38.5, 12.2, "auto"),
        (19, 93.7, 41.0, 9.0, "auto"),
    ] {
        create!(WanSpeedTest {
            link: Some("Fiber".to_owned()),
            tested_at: now - i64::from(hours_ago).hours(),
            trigger: trigger.to_owned(),
            down_mbps: Some(down),
            up_mbps: Some(up),
            ping_ms: Some(ping),
            jitter_ms: Some(0.6),
            bytes_down: 25_000_000,
            bytes_up: 8_000_000,
            server: Some("speed.cloudflare.com".to_owned()),
        })
        .await?;
    }
    Ok(())
}
