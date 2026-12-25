//! Push alerts for Internet: a new device on the LAN, and uplinks going down and coming back.

use laravel::model::update;
use laravel::time::Timestamp;

use crate::models::{AlertDelivery, DeviceStatus, NetworkDevice, User};
use crate::push::{self, Notification};

const DIGEST_LINES: usize = 5;

/// The single owner of this Anaya: the first user.
pub async fn owner() -> laravel::Result<Option<User>> {
    User::query().order_by(User::id).first().await
}

fn device_line(device: &NetworkDevice) -> String {
    let mut parts = vec![device.display_name()];
    let name = device.display_name();
    if let Some(vendor) = device.vendor.as_ref().filter(|vendor| **vendor != name) {
        parts.push(vendor.clone());
    }
    if let Some(ip) = &device.ip {
        parts.push(ip.clone());
    }
    parts.join(" · ")
}

pub fn new_device(device: &NetworkDevice) -> Notification {
    Notification::new(
        "New device on your network",
        device_line(device),
        format!("/internet?device={}", device.id),
    )
    .tag("internet-device", device.id)
}

/// Alerts at once, even in quiet hours: a stranger on the LAN is a security signal. A device no
/// browser took stays pending for the digest.
pub async fn send_new_device(device: &mut NetworkDevice) -> laravel::Result<bool> {
    if device.status != DeviceStatus::New || device.alert_delivery != AlertDelivery::Pending {
        return Ok(false);
    }
    let Some(user_id) = device.user_id else {
        return Ok(false);
    };
    if push::notify(user_id, &new_device(device)).await == 0 {
        return Ok(false);
    }
    update!(device {
        alert_delivery: AlertDelivery::Sent,
        alerted_at: Some(Timestamp::now())
    })
    .await?;
    Ok(true)
}

pub fn digest(devices: &[NetworkDevice]) -> Notification {
    let count = devices.len();
    let mut lines: Vec<String> = devices.iter().take(DIGEST_LINES).map(device_line).collect();
    if count > DIGEST_LINES {
        lines.push(format!("and {} more", count - DIGEST_LINES));
    }
    let title = if count == 1 {
        "1 new device on your network".to_owned()
    } else {
        format!("{count} new devices on your network")
    };
    Notification::new(title, lines.join("\n"), "/internet?filter=new").tag("internet-digest", "new")
}

/// Sends new devices that no browser took when they arrived. Returns how many went out.
pub async fn send_digest() -> laravel::Result<usize> {
    let pending = NetworkDevice::query()
        .filter(NetworkDevice::status.eq(DeviceStatus::New))
        .filter(NetworkDevice::alert_delivery.eq(AlertDelivery::Pending))
        .order_by(NetworkDevice::first_seen_at)
        .get()
        .await?;
    let Some(user) = owner().await? else { return Ok(0) };
    if pending.is_empty() || push::notify(user.id, &digest(&pending)).await == 0 {
        return Ok(0);
    }
    let ids: Vec<u64> = pending.iter().map(|device| device.id).collect();
    NetworkDevice::query()
        .filter(NetworkDevice::id.is_in(ids))
        .update()
        .alert_delivery(AlertDelivery::Digested)
        .alerted_at(Some(Timestamp::now()))
        .await?;
    Ok(pending.len())
}
