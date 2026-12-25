//! Pure functions that turn TrueNAS REST answers into the snapshot Server shows. Every field is
//! optional on the way in, so a TrueNAS update that drops one leaves a gap instead of an error.

use serde_json::{Map, Value, json};

/// Points kept per sparkline, and how many trailing samples make up "now".
const POINTS: usize = 60;
const NOW_SAMPLES: usize = 10;

const ALERT_ORDER: [&str; 6] = ["CRITICAL", "ALERT", "ERROR", "WARNING", "NOTICE", "INFO"];

/// The answers of one refresh. `virt` and `probe` are optional extras.
#[derive(Debug, Default, Clone)]
pub struct Raw {
    pub info: Value,
    pub pools: Value,
    pub datasets: Value,
    pub apps: Value,
    pub alerts: Value,
    pub docker: Value,
    pub disks: Value,
    pub temps: Value,
    pub report: Value,
    pub virt: Option<Value>,
    pub probe: Option<Value>,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Series {
    pub now: Option<f64>,
    pub mean: Option<f64>,
    pub points: Vec<f64>,
}

fn round(value: f64, places: i32) -> f64 {
    let factor = 10f64.powi(places);
    (value * factor).round() / factor
}

fn int(value: Option<&Value>) -> i64 {
    value
        .and_then(|value| value.as_i64().or_else(|| value.as_f64().map(|number| number as i64)))
        .unwrap_or(0)
}

fn text(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(text) if !text.trim().is_empty() => Some(text.trim().to_owned()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

/// TrueNAS dates arrive as `{"$date": milliseconds}`.
fn seconds(value: Option<&Value>) -> Option<i64> {
    value?.get("$date")?.as_f64().map(|ms| (ms / 1000.0) as i64)
}

/// One legend column of a reporting graph: the smoothed latest value, the mean and a series
/// averaged down to 60 points.
pub fn series(graph: Option<&Value>, column: &str) -> Series {
    let Some(graph) = graph else { return Series::default() };
    let Some(index) = list(graph.get("legend").unwrap_or(&Value::Null))
        .iter()
        .position(|name| name.as_str() == Some(column))
    else {
        return Series::default();
    };
    let values: Vec<f64> = list(graph.get("data").unwrap_or(&Value::Null))
        .iter()
        .filter_map(|row| row.get(index)?.as_f64())
        .collect();
    if values.is_empty() {
        return Series::default();
    }
    let size = values.len().div_ceil(POINTS).max(1);
    let points = values
        .chunks(size)
        .map(|chunk| round(chunk.iter().sum::<f64>() / chunk.len() as f64, 2))
        .collect();
    let tail = &values[values.len().saturating_sub(NOW_SAMPLES)..];
    let mean = graph
        .pointer(&format!("/aggregations/mean/{column}"))
        .and_then(Value::as_f64)
        .unwrap_or_else(|| values.iter().sum::<f64>() / values.len() as f64);
    Series {
        now: Some(round(tail.iter().sum::<f64>() / tail.len() as f64, 2)),
        mean: Some(round(mean, 2)),
        points,
    }
}

/// TrueNAS leaves the vendor empty on most consumer drives, so the brand usually comes from the
/// start of the model. Returns the brand and the rest of the model.
pub fn split_brand(vendor: &str, model: &str) -> (Option<String>, String) {
    let model = model.replace('_', " ").trim().to_owned();
    let brand = |key: &str| -> Option<&'static str> {
        Some(match key.to_uppercase().as_str() {
            "WDC" | "WD" => "WD",
            "HGST" => "HGST",
            "HITACHI" => "Hitachi",
            "TOSHIBA" => "Toshiba",
            "SEAGATE" | "ST" => "Seagate",
            "SAMSUNG" => "Samsung",
            "CRUCIAL" => "Crucial",
            "KINGSTON" => "Kingston",
            "NETAC" => "Netac",
            "MIPHI" => "MIPHI",
            "INTEL" => "Intel",
            "MICRON" => "Micron",
            "SANDISK" => "SanDisk",
            "ADATA" => "ADATA",
            _ => return None,
        })
    };
    let vendor = vendor.trim();
    if let Some(name) = brand(vendor) {
        return (Some(name.to_owned()), model);
    }
    let first = model.split(' ').next().unwrap_or_default();
    if let Some(name) = brand(first) {
        return (Some(name.to_owned()), model[first.len()..].trim().to_owned());
    }
    let bytes = model.as_bytes();
    if bytes.len() > 2 && model[..2].eq_ignore_ascii_case("st") && bytes[2].is_ascii_digit() {
        return (Some("Seagate".to_owned()), model);
    }
    ((!vendor.is_empty()).then(|| vendor.to_owned()), model)
}

/// The disks at the leaves of a pool's topology tree.
pub fn leaf_disks(topology: &Value) -> Vec<String> {
    fn walk(nodes: &[Value], out: &mut Vec<String>) {
        for node in nodes {
            if let Some(disk) = text(node.get("disk")) {
                out.push(disk);
            }
            walk(list(node.get("children").unwrap_or(&Value::Null)), out);
        }
    }
    let mut out = Vec::new();
    if let Some(groups) = topology.as_object() {
        for nodes in groups.values() {
            walk(list(nodes), &mut out);
        }
    }
    out
}

/// An Incus `limits.cpu`: "2" is two cores, "0-1,3" is a pinned set of three.
pub fn cpu_limit(limit: Option<&str>) -> Option<i64> {
    let limit = limit?.trim();
    if limit.is_empty() {
        return None;
    }
    if let Ok(count) = limit.parse::<i64>() {
        return Some(count);
    }
    let count: i64 = limit
        .split(',')
        .map(|part| match part.trim().split_once('-') {
            Some((from, to)) => {
                (to.trim().parse::<i64>().unwrap_or(0) - from.trim().parse::<i64>().unwrap_or(0) + 1).max(0)
            }
            None => 1,
        })
        .sum();
    (count > 0).then_some(count)
}

fn alert_rank(level: &str) -> usize {
    ALERT_ORDER
        .iter()
        .position(|known| *known == level)
        .unwrap_or(ALERT_ORDER.len())
}

fn running_first(state: &str) -> u8 {
    u8::from(state != "RUNNING")
}

fn system(info: &Value) -> Value {
    let product = [info.get("system_manufacturer"), info.get("system_product_version")]
        .into_iter()
        .filter_map(text)
        .collect::<Vec<_>>()
        .join(" ");
    json!({
        "hostname": text(info.get("hostname")).unwrap_or_else(|| "truenas".to_owned()),
        "version": text(info.get("version")),
        "model": text(info.get("model")),
        "product": (!product.is_empty()).then_some(product),
        "cores": info.get("cores").and_then(Value::as_i64),
        "physicalCores": info.get("physical_cores").and_then(Value::as_i64),
        "memory": int(info.get("physmem")),
        "ecc": info.get("ecc_memory").and_then(Value::as_bool).unwrap_or(false),
        "uptimeSeconds": int(info.get("uptime_seconds")),
        "load": list(info.get("loadavg").unwrap_or(&Value::Null))
            .iter()
            .filter_map(Value::as_f64)
            .map(|load| round(load, 2))
            .collect::<Vec<_>>(),
    })
}

fn pools(raw: &Raw) -> Value {
    // The root dataset's used + available is what the pool can hold after parity. The zpool's own
    // size counts parity, which overstates a four-wide RAIDZ1 by about a third.
    let mut usable: Map<String, Value> = Map::new();
    for dataset in list(&raw.datasets) {
        let Some(name) = text(dataset.get("name")) else {
            continue;
        };
        if name.contains('/') {
            continue;
        }
        let used = int(dataset.pointer("/used/parsed"));
        let free = int(dataset.pointer("/available/parsed"));
        usable.insert(name, json!([used, free]));
    }
    list(&raw.pools)
        .iter()
        .filter_map(|pool| {
            let name = text(pool.get("name"))?;
            let (used, free) = match usable.get(&name).and_then(Value::as_array) {
                Some(pair) => (int(pair.first()), int(pair.get(1))),
                None => (int(pool.get("allocated")), int(pool.get("free"))),
            };
            let size = if usable.contains_key(&name) {
                used + free
            } else {
                int(pool.get("size"))
            };
            let scan = pool
                .get("scan")
                .filter(|scan| text(scan.get("function")).is_some())
                .map(|scan| {
                    json!({
                        "function": text(scan.get("function")),
                        "state": text(scan.get("state")),
                        "percent": scan.get("percentage").and_then(Value::as_f64).map(|percent| round(percent, 1)),
                        "errors": int(scan.get("errors")),
                        "endedAt": seconds(scan.get("end_time")),
                    })
                });
            Some(json!({
                "name": name,
                "status": text(pool.get("status")).unwrap_or_else(|| "UNKNOWN".to_owned()),
                "healthy": pool.get("healthy").and_then(Value::as_bool).unwrap_or(false),
                "size": size,
                "used": used,
                "free": free,
                "scan": scan,
            }))
        })
        .collect()
}

fn disks(raw: &Raw) -> Value {
    let mut owner: Map<String, Value> = Map::new();
    for pool in list(&raw.pools) {
        let Some(name) = text(pool.get("name")) else { continue };
        for disk in leaf_disks(pool.get("topology").unwrap_or(&Value::Null)) {
            owner.insert(disk, Value::String(name.clone()));
        }
    }
    let mut disks: Vec<Value> = list(&raw.disks)
        .iter()
        .filter_map(|disk| {
            let name = text(disk.get("name"))?;
            let (brand, model) = split_brand(
                &text(disk.get("vendor")).unwrap_or_default(),
                &text(disk.get("model")).unwrap_or_default(),
            );
            Some(json!({
                "name": name,
                "brand": brand,
                "model": model,
                "size": int(disk.get("size")),
                "type": text(disk.get("type")),
                "temperature": raw.temps.get(&name).and_then(Value::as_f64),
                "pool": owner.get(&name).cloned(),
            }))
        })
        .collect();
    disks.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    Value::Array(disks)
}

fn alerts(raw: &Raw) -> Value {
    let mut alerts: Vec<Value> = list(&raw.alerts)
        .iter()
        .filter(|alert| !alert.get("dismissed").and_then(Value::as_bool).unwrap_or(false))
        .map(|alert| {
            json!({
                "level": text(alert.get("level")).unwrap_or_else(|| "INFO".to_owned()),
                "text": text(alert.get("formatted")).or_else(|| text(alert.get("text"))).unwrap_or_default(),
                "at": seconds(alert.get("datetime")),
            })
        })
        .collect();
    alerts.sort_by_key(|alert| {
        (
            alert_rank(alert["level"].as_str().unwrap_or_default()),
            -alert["at"].as_i64().unwrap_or(0),
        )
    });
    Value::Array(alerts)
}

fn apps(raw: &Raw) -> Value {
    let mut apps: Vec<Value> = list(&raw.apps)
        .iter()
        .filter_map(|app| {
            let name = text(app.get("name"))?;
            let flag = |key: &str| app.get(key).and_then(Value::as_bool).unwrap_or(false);
            let containers: Vec<Value> = list(app.pointer("/active_workloads/container_details").unwrap_or(&Value::Null))
                .iter()
                .map(|container| {
                    let image = text(container.get("image")).unwrap_or_default();
                    let image = image.split("@sha256:").next().unwrap_or_default().to_owned();
                    let mut ports: Vec<String> = Vec::new();
                    for port in list(container.get("port_config").unwrap_or(&Value::Null)) {
                        let host = list(port.get("host_ports").unwrap_or(&Value::Null))
                            .iter()
                            .find_map(|host| text(host.get("host_port")));
                        let inside = text(port.get("container_port"));
                        let protocol = text(port.get("protocol")).unwrap_or_else(|| "tcp".to_owned()).to_uppercase();
                        let label = match (host, inside) {
                            (Some(host), Some(inside)) => format!("{host} to {inside}/{protocol}"),
                            (None, Some(inside)) => format!("{inside}/{protocol}"),
                            (Some(host), None) => format!("{host}/{protocol}"),
                            (None, None) => continue,
                        };
                        if !ports.contains(&label) {
                            ports.push(label);
                        }
                    }
                    json!({
                        "id": text(container.get("id")).unwrap_or_default().chars().take(12).collect::<String>(),
                        "name": text(container.get("service_name")).unwrap_or_else(|| "container".to_owned()),
                        "image": image,
                        "state": text(container.get("state")).unwrap_or_else(|| "unknown".to_owned()),
                        "ports": ports,
                    })
                })
                .collect();
            Some(json!({
                "name": name,
                "state": text(app.get("state")).unwrap_or_else(|| "UNKNOWN".to_owned()),
                "version": text(app.get("human_version")).or_else(|| text(app.get("version"))),
                "update": flag("upgrade_available") || flag("image_updates_available"),
                "custom": flag("custom_app"),
                "portal": app.get("portals").and_then(Value::as_object).and_then(|portals| portals.values().find_map(|url| text(Some(url)))),
                "containers": containers,
            }))
        })
        .collect();
    apps.sort_by(|a, b| {
        let key = |app: &Value| {
            (
                running_first(app["state"].as_str().unwrap_or_default()),
                app["name"].as_str().unwrap_or_default().to_lowercase(),
            )
        };
        key(a).cmp(&key(b))
    });
    Value::Array(apps)
}

fn instances(raw: &Raw, host_cores: i64) -> Value {
    let live = raw.probe.as_ref().and_then(|probe| probe.get("instances"));
    let mut instances: Vec<Value> = list(raw.virt.as_ref().unwrap_or(&Value::Null))
        .iter()
        .filter_map(|instance| {
            let name = text(instance.get("name"))?;
            let stats = live.and_then(|live| live.get(&name));
            let limit = cpu_limit(instance.get("cpu").and_then(Value::as_str)).unwrap_or(host_cores.max(1));
            let addresses: Vec<String> = list(instance.get("aliases").unwrap_or(&Value::Null))
                .iter()
                .filter(|alias| alias.get("type").and_then(Value::as_str) == Some("INET"))
                .filter_map(|alias| text(alias.get("address")))
                .collect();
            let os = [instance.pointer("/image/os"), instance.pointer("/image/release")]
                .into_iter()
                .filter_map(text)
                .collect::<Vec<_>>()
                .join(" ");
            let memory_limit = instance
                .get("memory")
                .and_then(Value::as_i64)
                .or_else(|| stats.and_then(|stats| stats.get("mem_max")).and_then(Value::as_i64));
            Some(json!({
                "name": name,
                "kind": text(instance.get("type")).unwrap_or_else(|| "CONTAINER".to_owned()),
                "status": text(instance.get("status")).unwrap_or_else(|| "UNKNOWN".to_owned()),
                "autostart": instance.get("autostart").and_then(Value::as_bool).unwrap_or(false),
                "os": (!os.is_empty()).then_some(os),
                "cpuLimit": limit,
                "memoryLimit": memory_limit,
                "lan": addresses.iter().find(|address| address.starts_with("192.168.") || address.starts_with("10.")),
                "tailnet": addresses.iter().find(|address| address.starts_with("100.")),
                "live": stats.map(|stats| {
                    let cores = stats.get("cpu_cores").and_then(Value::as_f64).unwrap_or(0.0);
                    json!({
                        "cpuPercent": round(100.0 * cores / limit as f64, 1),
                        "memoryUsed": int(stats.get("mem_used")),
                        "processes": int(stats.get("pids")),
                        "rx": stats.get("rx_bps").and_then(Value::as_f64),
                        "tx": stats.get("tx_bps").and_then(Value::as_f64),
                    })
                }),
            }))
        })
        .collect();
    instances.sort_by(|a, b| {
        let key = |instance: &Value| {
            (
                running_first(instance["status"].as_str().unwrap_or_default()),
                instance["name"].as_str().unwrap_or_default().to_lowercase(),
            )
        };
        key(a).cmp(&key(b))
    });
    Value::Array(instances)
}

/// The snapshot Server shows, built from one refresh's answers.
pub fn snapshot(raw: &Raw, interface: Option<&str>) -> Value {
    let graphs: Map<String, Value> = list(&raw.report)
        .iter()
        .filter_map(|graph| Some((text(graph.get("name"))?, graph.clone())))
        .collect();
    let memory = int(raw.info.get("physmem"));
    let cpu = series(graphs.get("cpu"), "cpu");
    let temperature = series(graphs.get("cputemp"), "cpu");
    let available = series(graphs.get("memory"), "available");
    let arc = series(graphs.get("arcsize"), "size");
    let rx = series(graphs.get("interface"), "received");
    let tx = series(graphs.get("interface"), "sent");
    let memory_points: Vec<f64> = available
        .points
        .iter()
        .map(|free| {
            if memory > 0 {
                round(100.0 * (1.0 - free / memory as f64), 1)
            } else {
                0.0
            }
        })
        .collect();
    json!({
        "system": system(&raw.info),
        "cpu": { "now": cpu.now, "mean": cpu.mean, "points": cpu.points },
        "temperature": { "now": temperature.now, "points": temperature.points },
        "memory": {
            "total": memory,
            "used": available.now.map(|free| (memory - free as i64).max(0)),
            "arc": arc.now.map(|size| size as i64),
            "points": memory_points,
        },
        "network": { "interface": interface, "rx": rx.now, "tx": tx.now, "rxPoints": rx.points, "txPoints": tx.points },
        "pools": pools(raw),
        "disks": disks(raw),
        "alerts": alerts(raw),
        "docker": { "status": text(raw.docker.get("status")).unwrap_or_else(|| "UNKNOWN".to_owned()), "description": text(raw.docker.get("description")) },
        "apps": apps(raw),
        "instances": instances(raw, raw.info.get("cores").and_then(Value::as_i64).unwrap_or(1)),
        "probe": raw.probe.is_some(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn series_smooths_now_and_downsamples() {
        let data: Vec<Value> = (0..120).map(|i| json!([i, f64::from(i)])).collect();
        let graph = json!({ "legend": ["time", "cpu"], "data": data, "aggregations": { "mean": { "cpu": 59.5 } } });
        let cpu = series(Some(&graph), "cpu");
        assert_eq!(cpu.points.len(), 60);
        assert_eq!(cpu.points[0], 0.5);
        assert_eq!(cpu.now, Some(114.5));
        assert_eq!(cpu.mean, Some(59.5));
        assert_eq!(series(Some(&graph), "missing"), Series::default());
        assert_eq!(series(None, "cpu"), Series::default());
    }

    #[test]
    fn brands_come_from_vendor_or_model() {
        assert_eq!(
            split_brand("", "WDC_WD40EFRX-68N32N0"),
            (Some("WD".to_owned()), "WD40EFRX-68N32N0".to_owned())
        );
        assert_eq!(
            split_brand("", "ST4000VN008-2DR166"),
            (Some("Seagate".to_owned()), "ST4000VN008-2DR166".to_owned())
        );
        assert_eq!(
            split_brand("samsung", "SSD 870 EVO"),
            (Some("Samsung".to_owned()), "SSD 870 EVO".to_owned())
        );
        assert_eq!(split_brand("", "Generic Disk"), (None, "Generic Disk".to_owned()));
    }

    #[test]
    fn cpu_limits_count_cores_and_sets() {
        assert_eq!(cpu_limit(Some("2")), Some(2));
        assert_eq!(cpu_limit(Some("0-1,3")), Some(3));
        assert_eq!(cpu_limit(Some(" ")), None);
        assert_eq!(cpu_limit(None), None);
    }

    #[test]
    fn leaf_disks_walk_the_topology() {
        let topology = json!({
            "data": [{ "type": "RAIDZ1", "disk": null, "children": [{ "disk": "sda" }, { "disk": "sdb" }] }],
            "cache": [{ "disk": "nvme0n1", "children": [] }],
        });
        let mut disks = leaf_disks(&topology);
        disks.sort();
        assert_eq!(disks, ["nvme0n1", "sda", "sdb"]);
    }

    #[test]
    fn snapshot_uses_usable_capacity_and_sorts() {
        let raw = Raw {
            info: json!({ "hostname": "nas", "physmem": 1000, "cores": 4, "loadavg": [0.123, 0.5, 1.0] }),
            pools: json!([{ "name": "tank", "status": "ONLINE", "healthy": true, "size": 4000, "allocated": 1000, "free": 3000,
                "topology": { "data": [{ "children": [{ "disk": "sda" }] }] },
                "scan": { "function": "SCRUB", "state": "FINISHED", "errors": 0, "end_time": { "$date": 1_700_000_000_000_i64 } } }]),
            datasets: json!([{ "name": "tank", "used": { "parsed": 600 }, "available": { "parsed": 2400 } }, { "name": "tank/media", "used": { "parsed": 1 } }]),
            apps: json!([
                { "name": "zeta", "state": "RUNNING" },
                { "name": "alpha", "state": "STOPPED", "upgrade_available": true },
                { "name": "beta", "state": "RUNNING", "portals": { "Web UI": "http://nas.local:8080/" },
                  "active_workloads": { "container_details": [{ "id": "0123456789abcdef", "service_name": "web", "image": "nginx:1@sha256:abc", "state": "running",
                    "port_config": [{ "container_port": 80, "protocol": "tcp", "host_ports": [{ "host_port": 8080 }, { "host_port": 8080 }] }] }] } },
            ]),
            alerts: json!([
                { "level": "INFO", "formatted": "Info", "dismissed": false },
                { "level": "CRITICAL", "formatted": "Pool degraded", "dismissed": false, "datetime": { "$date": 1000 } },
                { "level": "WARNING", "formatted": "Old", "dismissed": true },
            ]),
            docker: json!({ "status": "RUNNING" }),
            disks: json!([{ "name": "sdb", "model": "Samsung SSD" }, { "name": "sda", "model": "WDC WD40", "size": 4 }]),
            temps: json!({ "sda": 38.0 }),
            report: json!([{ "name": "memory", "legend": ["time", "available"], "data": [[0, 250.0]] }]),
            virt: Some(
                json!([{ "name": "box", "status": "RUNNING", "cpu": "0-1", "aliases": [{ "type": "INET", "address": "10.0.0.5" }, { "type": "INET", "address": "100.64.0.2" }] }]),
            ),
            probe: Some(json!({ "instances": { "box": { "cpu_cores": 0.5, "mem_used": 10, "pids": 3 } } })),
        };
        let snap = snapshot(&raw, Some("eth0"));
        assert_eq!(snap["pools"][0]["size"], 3000);
        assert_eq!(snap["pools"][0]["used"], 600);
        assert_eq!(snap["pools"][0]["scan"]["endedAt"], 1_700_000_000);
        assert_eq!(snap["memory"]["used"], 750);
        assert_eq!(snap["memory"]["points"], json!([75.0]));
        assert_eq!(snap["system"]["load"], json!([0.12, 0.5, 1.0]));
        assert_eq!(snap["disks"][0]["name"], "sda");
        assert_eq!(snap["disks"][0]["pool"], "tank");
        assert_eq!(snap["disks"][0]["brand"], "WD");
        assert_eq!(snap["disks"][0]["temperature"], 38.0);
        assert_eq!(snap["disks"][1]["pool"], Value::Null);
        assert_eq!(snap["alerts"].as_array().unwrap().len(), 2);
        assert_eq!(snap["alerts"][0]["text"], "Pool degraded");
        let names: Vec<&str> = snap["apps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|app| app["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["beta", "zeta", "alpha"]);
        assert_eq!(snap["apps"][0]["portal"], "http://nas.local:8080/");
        assert_eq!(snap["apps"][0]["containers"][0]["id"], "0123456789ab");
        assert_eq!(snap["apps"][0]["containers"][0]["image"], "nginx:1");
        assert_eq!(snap["apps"][0]["containers"][0]["ports"], json!(["8080 to 80/TCP"]));
        assert_eq!(snap["apps"][2]["update"], true);
        assert_eq!(snap["instances"][0]["cpuLimit"], 2);
        assert_eq!(snap["instances"][0]["lan"], "10.0.0.5");
        assert_eq!(snap["instances"][0]["tailnet"], "100.64.0.2");
        assert_eq!(snap["instances"][0]["live"]["cpuPercent"], 25.0);
        assert_eq!(snap["probe"], true);
    }
}
