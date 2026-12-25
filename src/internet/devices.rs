//! LAN devices: the sweep that finds them, and the actions that allow, block, rename or cap them.

use std::collections::HashMap;
use std::net::Ipv4Addr;

use laravel::model::{create, update};
use laravel::time::Timestamp;

use super::router::{self, Router, RouterError};
use super::{oui, writes};
use crate::config::internet::Internet;
use crate::models::{AlertDelivery, DeviceStatus, NetworkDevice};

/// At most this many new devices alert per sweep, so a flood can't bury the owner.
pub const NEW_PER_SWEEP: usize = 25;
const LABEL_MAX: usize = 60;
/// A device counts as online when the router saw it in the last ten minutes.
pub const ONLINE_SECONDS: i64 = 600;

/// What the router knows about one MAC in one sweep.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Seen {
    pub ip: Option<String>,
    pub host: Option<String>,
    pub comment: Option<String>,
    pub port: Option<String>,
    pub vendor: Option<String>,
    pub lease: Option<String>,
}

fn subnet(cidr: &str) -> Option<(u32, u32)> {
    let (address, bits) = cidr.trim().split_once('/').unwrap_or((cidr.trim(), "32"));
    let address: Ipv4Addr = address.parse().ok()?;
    let bits: u32 = bits.parse().ok().filter(|bits| *bits <= 32)?;
    Some((u32::from(address), bits))
}

pub fn in_subnet(ip: Option<&str>, cidr: &str) -> bool {
    let (Some(ip), Some((network, bits))) = (ip.and_then(|ip| ip.parse::<Ipv4Addr>().ok()), subnet(cidr)) else {
        return false;
    };
    let mask = if bits == 0 { 0 } else { u32::MAX << (32 - bits) };
    u32::from(ip) & mask == network & mask
}

pub fn status_for(binding: Option<&str>) -> DeviceStatus {
    match binding {
        Some("bypassed") => DeviceStatus::Known,
        Some("blocked") => DeviceStatus::Blocked,
        _ => DeviceStatus::New,
    }
}

/// A router comment the owner wrote by hand names the device. Anaya's own comments don't.
pub fn seed_label(comment: Option<&str>) -> Option<String> {
    let comment = comment?.trim();
    (!comment.is_empty() && !comment.starts_with(router::TAG)).then(|| comment.chars().take(LABEL_MAX).collect())
}

/// Devices from DHCP leases, then from ARP for devices with a fixed address. Leases from another
/// DHCP server and addresses outside the LAN subnet are left out: WAN, CGNAT and management
/// networks are not devices to watch.
pub fn collect(
    config: &Internet,
    leases: &[router::Lease],
    arp: &[router::Arp],
    ports: &HashMap<String, String>,
) -> Vec<(String, Seen)> {
    let mut out: Vec<(String, Seen)> = Vec::new();
    let dhcp = config.lan_dhcp_server.trim();
    for lease in leases {
        if lease.mac.is_empty()
            || (!dhcp.is_empty() && lease.server.as_deref().is_some_and(|server| server != dhcp))
            || !in_subnet(lease.address.as_deref(), &config.lan_subnet)
            || out.iter().any(|(mac, _)| *mac == lease.mac)
        {
            continue;
        }
        out.push((
            lease.mac.clone(),
            Seen {
                ip: lease.address.clone(),
                host: lease.host.clone(),
                comment: lease.comment.clone(),
                port: ports.get(&lease.mac).cloned(),
                vendor: oui::vendor(&lease.mac),
                lease: lease.id.clone(),
            },
        ));
    }
    for entry in arp {
        if entry.mac.is_empty()
            || !entry.complete
            || entry.interface.as_deref() != Some(config.lan_interface.as_str())
            || !in_subnet(entry.address.as_deref(), &config.lan_subnet)
            || out.iter().any(|(mac, _)| *mac == entry.mac)
        {
            continue;
        }
        out.push((
            entry.mac.clone(),
            Seen {
                ip: entry.address.clone(),
                port: ports.get(&entry.mac).cloned(),
                vendor: oui::vendor(&entry.mac),
                ..Seen::default()
            },
        ));
    }
    out
}

/// Reads the LAN from the router and records every device. Returns the devices that should alert.
/// The very first sweep records the LAN as it is without alerting: only later arrivals are news.
pub async fn sweep(
    router: &Router,
    config: &Internet,
    owner: Option<u64>,
) -> laravel::Result<Result<Vec<NetworkDevice>, RouterError>> {
    let read = async {
        let leases = router.leases().await?;
        let arp = router.arp().await?;
        let ports = router.bridge_hosts().await?;
        let bindings = router.bindings().await?;
        Ok::<_, RouterError>((leases, arp, ports, bindings))
    };
    let (leases, arp, ports, bindings) = match read.await {
        Ok(read) => read,
        Err(error) => return Ok(Err(error)),
    };
    let seen = collect(config, &leases, &arp, &ports);
    let baseline = NetworkDevice::query().count().await? == 0;
    let now = Timestamp::now();
    let mut fresh = Vec::new();

    for (mac, found) in seen {
        let binding = bindings.get(&mac).map(String::as_str);
        let status = status_for(binding);
        if let Some(mut device) = NetworkDevice::query()
            .filter(NetworkDevice::mac.eq(&mac))
            .first()
            .await?
        {
            let approved_at = device.approved_at.or((status == DeviceStatus::Known).then_some(now));
            let blocked_at = device.blocked_at.or((status == DeviceStatus::Blocked).then_some(now));
            update!(device {
                ip: found.ip.clone().or(device.ip.clone()),
                host_name: found.host.clone().or(device.host_name.clone()),
                port: found.port.clone().or(device.port.clone()),
                vendor: device.vendor.clone().or(found.vendor.clone()),
                lease_ref: found.lease.clone().or(device.lease_ref.clone()),
                status: status,
                approved_at: approved_at,
                blocked_at: blocked_at,
                last_seen_at: now,
            })
            .await?;
            continue;
        }
        let quiet = baseline || binding.is_some_and(|kind| kind == "bypassed" || kind == "blocked");
        let device = create!(NetworkDevice {
            user_id: owner,
            mac: mac.clone(),
            vendor: found.vendor.clone(),
            ip: found.ip.clone(),
            host_name: found.host.clone(),
            label: seed_label(found.comment.as_deref()),
            port: found.port.clone(),
            status: status,
            approved_at: (status == DeviceStatus::Known).then_some(now),
            blocked_at: (status == DeviceStatus::Blocked).then_some(now),
            first_seen_at: now,
            last_seen_at: now,
            alert_delivery: if quiet {
                AlertDelivery::Skipped
            } else {
                AlertDelivery::Pending
            },
            lease_ref: found.lease.clone(),
        })
        .await?;
        if !quiet && device.status == DeviceStatus::New && fresh.len() < NEW_PER_SWEEP {
            fresh.push(device);
        }
    }
    Ok(Ok(fresh))
}

/// What a device action did, as one line for the screen.
pub type Outcome = Result<String, String>;

async fn armed(action: &str) -> laravel::Result<Option<String>> {
    Ok((!writes().await?).then(|| format!("Router changes are off. Turn them on to {action}.")))
}

fn refused(error: RouterError) -> String {
    error.0
}

/// Lets the device through the hotspot and pins its address.
pub async fn allow(router: &Router, device: &mut NetworkDevice) -> laravel::Result<Outcome> {
    if let Some(message) = armed("allow devices").await? {
        return Ok(Err(message));
    }
    let name = device.display_name();
    let pinned = match router
        .pin_lease(&device.mac, device.ip.as_deref(), "bypassed", Some(&name))
        .await
    {
        Ok(pinned) => pinned,
        Err(error) => return Ok(Err(refused(error))),
    };
    let ip = pinned.as_ref().and_then(|(_, ip)| ip.clone()).or(device.ip.clone());
    if let Err(error) = router.bind(&device.mac, "bypassed", Some(&name), ip.as_deref()).await {
        return Ok(Err(refused(error)));
    }
    let now = Timestamp::now();
    update!(device {
        status: DeviceStatus::Known,
        approved_at: Some(now),
        blocked_at: None,
        lease_ref: pinned.as_ref().map(|(id, _)| id.clone()).or(device.lease_ref.clone()),
        ip: ip.clone(),
    })
    .await?;
    Ok(Ok(match ip {
        Some(ip) if pinned.is_some() => format!("Allowed {name}. It keeps {ip}."),
        _ => format!("Allowed {name}."),
    }))
}

pub async fn block(router: &Router, device: &mut NetworkDevice) -> laravel::Result<Outcome> {
    if let Some(message) = armed("block devices").await? {
        return Ok(Err(message));
    }
    let name = device.display_name();
    if let Err(error) = router.bind(&device.mac, "blocked", Some(&name), None).await {
        return Ok(Err(refused(error)));
    }
    let _ = router.unlimit(&device.mac).await;
    update!(device {
        status: DeviceStatus::Blocked,
        blocked_at: Some(Timestamp::now()),
        speed_down_kbps: None,
        speed_up_kbps: None,
    })
    .await?;
    Ok(Ok(format!("Blocked {name}. It can't use the network.")))
}

pub async fn unblock(router: &Router, device: &mut NetworkDevice) -> laravel::Result<Outcome> {
    if let Some(message) = armed("unblock devices").await? {
        return Ok(Err(message));
    }
    if let Err(error) = router.unbind(&device.mac).await {
        return Ok(Err(refused(error)));
    }
    update!(device {
        status: DeviceStatus::Known,
        blocked_at: None
    })
    .await?;
    Ok(Ok(format!("Unblocked {}.", device.display_name())))
}

/// Renames the device. This works with router changes off; the router's comments follow when it can.
pub async fn rename(router: &Router, device: &mut NetworkDevice, name: &str) -> laravel::Result<Outcome> {
    let name: String = name.trim().chars().take(LABEL_MAX).collect();
    if name.is_empty() {
        return Ok(Err("Enter a name.".to_owned()));
    }
    update!(device {
        label: Some(name.clone())
    })
    .await?;
    if writes().await? {
        let kind = match device.status {
            DeviceStatus::Blocked => "blocked",
            _ => "bypassed",
        };
        if device.status != DeviceStatus::New {
            let _ = router.bind(&device.mac, kind, Some(&name), None).await;
        }
        if let Some(lease) = &device.lease_ref {
            let _ = router.set_lease_comment(lease, kind, &name).await;
        }
    }
    Ok(Ok(format!("Renamed to {name}.")))
}

fn mbps(kbps: i64) -> String {
    let value = kbps as f64 / 1024.0;
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Caps the device's speed, in kilobits a second each way.
pub async fn limit(
    router: &Router,
    device: &mut NetworkDevice,
    down_kbps: i64,
    up_kbps: i64,
) -> laravel::Result<Outcome> {
    if let Some(message) = armed("set speed limits").await? {
        return Ok(Err(message));
    }
    let name = device.display_name();
    let Some(ip) = device.ip.clone() else {
        return Ok(Err(format!(
            "{name} has no address yet. Try again once it has a lease."
        )));
    };
    if let Err(error) = router.limit(&device.mac, &ip, down_kbps, up_kbps, Some(&name)).await {
        return Ok(Err(refused(error)));
    }
    update!(device {
        speed_down_kbps: Some(down_kbps as i32),
        speed_up_kbps: Some(up_kbps as i32)
    })
    .await?;
    Ok(Ok(if down_kbps == up_kbps {
        format!("Capped {name} at {} Mbps each way.", mbps(down_kbps))
    } else {
        format!(
            "Capped {name} at {} Mbps down and {} Mbps up.",
            mbps(down_kbps),
            mbps(up_kbps)
        )
    }))
}

pub async fn unlimit(router: &Router, device: &mut NetworkDevice) -> laravel::Result<Outcome> {
    if let Some(message) = armed("remove speed limits").await? {
        return Ok(Err(message));
    }
    if let Err(error) = router.unlimit(&device.mac).await {
        return Ok(Err(refused(error)));
    }
    update!(device {
        speed_down_kbps: None,
        speed_up_kbps: None
    })
    .await?;
    Ok(Ok(format!("Removed the speed limit on {}.", device.display_name())))
}

/// Forgets the device and drops its lease. It counts as new if it comes back.
pub async fn forget(router: &Router, device: NetworkDevice) -> laravel::Result<Outcome> {
    if let Some(message) = armed("forget devices").await? {
        return Ok(Err(message));
    }
    let name = device.display_name();
    if let Some(lease) = &device.lease_ref {
        let _ = router.remove_lease(lease).await;
    }
    let _ = router.unlimit(&device.mac).await;
    device.delete().await?;
    Ok(Ok(format!("Forgot {name}. Anaya tells you if it comes back.")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::internet::router::{Arp, Lease};

    fn config() -> Internet {
        Internet {
            host: None,
            user: None,
            password: None,
            timeout_seconds: 10,
            verify_cert: false,
            lan_interface: "bridge".to_owned(),
            lan_subnet: "192.168.88.0/24".to_owned(),
            lan_dhcp_server: "defconf".to_owned(),
            alert_after_checks: 2,
            retain_days: 400,
            speed_test: true,
            speed_test_every_hours: 4,
            idle_down_kbps: 3000,
            idle_up_kbps: 1000,
            speed_test_url: String::new(),
        }
    }

    #[test]
    fn subnets_contain_their_addresses() {
        assert!(in_subnet(Some("192.168.88.42"), "192.168.88.0/24"));
        assert!(!in_subnet(Some("192.168.89.1"), "192.168.88.0/24"));
        assert!(!in_subnet(Some("not an ip"), "192.168.88.0/24"));
        assert!(!in_subnet(None, "192.168.88.0/24"));
        assert!(in_subnet(Some("10.1.2.3"), "0.0.0.0/0"));
    }

    #[test]
    fn bindings_decide_status_and_hand_comments_name_devices() {
        assert_eq!(status_for(Some("bypassed")), DeviceStatus::Known);
        assert_eq!(status_for(Some("blocked")), DeviceStatus::Blocked);
        assert_eq!(status_for(Some("regular")), DeviceStatus::New);
        assert_eq!(status_for(None), DeviceStatus::New);
        assert_eq!(seed_label(Some("Living room TV")).as_deref(), Some("Living room TV"));
        assert_eq!(seed_label(Some("anaya:bypassed Phone")), None);
        assert_eq!(seed_label(Some("  ")), None);
    }

    #[test]
    fn collect_reads_leases_then_fixed_address_devices() {
        let leases = vec![
            Lease {
                id: Some("*1".into()),
                mac: "AA:00:00:00:00:01".into(),
                address: Some("192.168.88.10".into()),
                host: Some("phone".into()),
                comment: None,
                server: Some("defconf".into()),
                dynamic: true,
            },
            Lease {
                id: Some("*2".into()),
                mac: "AA:00:00:00:00:02".into(),
                address: Some("192.168.88.11".into()),
                host: None,
                comment: None,
                server: Some("guest".into()),
                dynamic: true,
            },
            Lease {
                id: Some("*3".into()),
                mac: "AA:00:00:00:00:03".into(),
                address: Some("10.0.0.5".into()),
                host: None,
                comment: None,
                server: Some("defconf".into()),
                dynamic: true,
            },
        ];
        let arp = vec![
            Arp {
                mac: "AA:00:00:00:00:01".into(),
                address: Some("192.168.88.10".into()),
                interface: Some("bridge".into()),
                complete: true,
            },
            Arp {
                mac: "AA:00:00:00:00:04".into(),
                address: Some("192.168.88.4".into()),
                interface: Some("bridge".into()),
                complete: true,
            },
            Arp {
                mac: "AA:00:00:00:00:05".into(),
                address: Some("192.168.88.5".into()),
                interface: Some("ether1".into()),
                complete: true,
            },
            Arp {
                mac: "AA:00:00:00:00:06".into(),
                address: Some("192.168.88.6".into()),
                interface: Some("bridge".into()),
                complete: false,
            },
        ];
        let ports = HashMap::from([("AA:00:00:00:00:04".to_owned(), "ether3".to_owned())]);
        let seen = collect(&config(), &leases, &arp, &ports);
        let macs: Vec<&str> = seen.iter().map(|(mac, _)| mac.as_str()).collect();
        assert_eq!(macs, ["AA:00:00:00:00:01", "AA:00:00:00:00:04"]);
        assert_eq!(seen[0].1.lease.as_deref(), Some("*1"));
        assert_eq!(seen[1].1.port.as_deref(), Some("ether3"));
        assert_eq!(seen[1].1.lease, None);
    }

    #[test]
    fn speed_caps_read_in_megabits() {
        assert_eq!(mbps(5120), "5");
        assert_eq!(mbps(1536), "1.5");
    }
}
