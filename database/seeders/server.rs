//! A sample Server snapshot for development and screenshots: `anaya db:seed server`. A fictional
//! TrueNAS box. The next real check replaces it.

use laravel::db::seeder;
use laravel::model::update;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::server::{self, parse};

fn graph(name: &str, column: &str, base: f64, swing: f64) -> Value {
    let data: Vec<Value> = (0..180)
        .map(|i| {
            let wave = (f64::from(i) / 9.0).sin() * swing;
            json!([i, ((base + wave) * 100.0).round() / 100.0])
        })
        .collect();
    json!({ "name": name, "legend": ["time", column], "data": data })
}

#[seeder]
pub async fn server() -> laravel::Result<()> {
    const GB: i64 = 1_000_000_000;
    const TB: i64 = 1_000 * GB;
    let now = Timestamp::now();
    let ms = |hours_ago: i64| (now.as_second() - hours_ago * 3600) * 1000;
    let mut interface = graph("interface", "received", 1840.0, 900.0);
    interface["legend"] = json!(["time", "received", "sent"]);
    for row in interface["data"].as_array_mut().into_iter().flatten() {
        let rx = row[1].as_f64().unwrap_or(0.0);
        if let Some(cells) = row.as_array_mut() {
            cells.push(json!((rx * 0.18).round()));
        }
    }
    let raw = parse::Raw {
        info: json!({
            "hostname": "vault", "version": "25.04.2", "physmem": 32 * GB, "cores": 8, "physical_cores": 4,
            "system_manufacturer": "Example Systems", "system_product_version": "Mini 4",
            "uptime_seconds": 1_123_200, "loadavg": [0.84, 0.92, 1.03],
        }),
        pools: json!([
            { "name": "tank", "status": "ONLINE", "healthy": true,
              "topology": { "data": [{ "type": "RAIDZ1", "children": [{ "disk": "sda" }, { "disk": "sdb" }, { "disk": "sdc" }, { "disk": "sdd" }] }] },
              "scan": { "function": "SCRUB", "state": "FINISHED", "errors": 0, "end_time": { "$date": ms(52) } } },
            { "name": "fast", "status": "ONLINE", "healthy": true,
              "topology": { "data": [{ "type": "MIRROR", "children": [{ "disk": "nvme0n1" }, { "disk": "nvme1n1" }] }] } },
        ]),
        datasets: json!([
            { "name": "tank", "used": { "parsed": 8_420 * GB }, "available": { "parsed": 2_580 * GB } },
            { "name": "fast", "used": { "parsed": 312 * GB }, "available": { "parsed": 648 * GB } },
        ]),
        apps: json!([
            { "name": "photos", "state": "RUNNING", "human_version": "1.132.3", "portals": { "Web UI": "http://vault.local:2283/" },
              "active_workloads": { "container_details": [
                { "id": "4f1c2a9be0d17c33", "service_name": "server", "image": "ghcr.io/example/photos-server:1.132.3", "state": "running",
                  "port_config": [{ "container_port": 2283, "protocol": "tcp", "host_ports": [{ "host_port": 2283 }] }] },
                { "id": "9ab03c71d2e4f5a6", "service_name": "database", "image": "postgres:16", "state": "running" },
              ] } },
            { "name": "media", "state": "RUNNING", "human_version": "10.10.3", "upgrade_available": true, "portals": { "Web UI": "http://vault.local:8096/" },
              "active_workloads": { "container_details": [{ "id": "c0ffee1234567890", "service_name": "media", "image": "example/media:10.10.3", "state": "running",
                "port_config": [{ "container_port": 8096, "protocol": "tcp", "host_ports": [{ "host_port": 8096 }] }] }] } },
            { "name": "files", "state": "RUNNING", "human_version": "29.0.4", "custom_app": true,
              "active_workloads": { "container_details": [{ "id": "1234abcd5678ef90", "service_name": "app", "image": "example/files:29", "state": "running" }] } },
            { "name": "backup-target", "state": "STOPPED", "human_version": "2.4.1" },
        ]),
        alerts: json!([
            { "level": "WARNING", "formatted": "Disk sdc is 47 °C, above its usual range.", "dismissed": false, "datetime": { "$date": ms(3) } },
            { "level": "INFO", "formatted": "An update to TrueNAS 25.04.3 is available.", "dismissed": false, "datetime": { "$date": ms(30) } },
        ]),
        docker: json!({ "status": "RUNNING" }),
        disks: json!([
            { "name": "sda", "model": "WDC_WD40EFRX-68N32N0", "size": 4 * TB, "type": "HDD" },
            { "name": "sdb", "model": "WDC_WD40EFRX-68N32N0", "size": 4 * TB, "type": "HDD" },
            { "name": "sdc", "model": "ST4000VN008-2DR166", "size": 4 * TB, "type": "HDD" },
            { "name": "sdd", "model": "ST4000VN008-2DR166", "size": 4 * TB, "type": "HDD" },
            { "name": "nvme0n1", "model": "Samsung SSD 980 1TB", "size": TB, "type": "SSD" },
            { "name": "nvme1n1", "model": "Samsung SSD 980 1TB", "size": TB, "type": "SSD" },
            { "name": "sde", "model": "KINGSTON SA400S37120G", "size": 120 * GB, "type": "SSD" },
        ]),
        temps: json!({ "sda": 38, "sdb": 39, "sdc": 47, "sdd": 41, "nvme0n1": 44, "nvme1n1": 43, "sde": 33 }),
        report: json!([
            graph("cpu", "cpu", 14.0, 6.0),
            graph("cputemp", "cpu", 52.0, 3.0),
            graph("memory", "available", 11.5e9, 0.6e9),
            graph("arcsize", "size", 9.2e9, 0.2e9),
            interface,
        ]),
        virt: Some(json!([
            { "name": "dev-box", "type": "CONTAINER", "status": "RUNNING", "autostart": true, "cpu": "0-1", "memory": 4 * GB,
              "image": { "os": "Debian", "release": "12" },
              "aliases": [{ "type": "INET", "address": "10.0.40.12" }, { "type": "INET", "address": "100.64.10.3" }] },
            { "name": "sandbox", "type": "CONTAINER", "status": "STOPPED", "cpu": "1", "memory": 2 * GB,
              "image": { "os": "Ubuntu", "release": "24.04" } },
        ])),
        probe: Some(
            json!({ "instances": { "dev-box": { "cpu_cores": 0.36, "mem_used": 1_350_000_000_i64, "pids": 84, "rx_bps": 21_000, "tx_bps": 4_000 } } }),
        ),
    };
    let snapshot = parse::snapshot(&raw, Some("enp3s0"));
    let mut row = server::current().await?;
    update!(row {
        data: Some(snapshot.to_string()),
        ok: true,
        reason: None,
        error: None,
        checked_at: Some(now),
        ok_at: Some(now),
    })
    .await?;
    Ok(())
}
