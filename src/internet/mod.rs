//! Internet: the home MikroTik router. Devices on the LAN, the uplinks to the internet, speed tests.

use crate::config::internet::Internet;

pub mod alerts;
pub mod devices;
pub mod oui;
pub mod router;
pub mod speed;
pub mod wan;

pub const NOT_CONFIGURED: &str = "The router isn't set up.";

pub fn config() -> Internet {
    let app = laravel::config();
    app.section::<Internet>().clone()
}

pub fn router() -> router::Router {
    router::Router::new(config())
}

/// Whether the per-minute sweep runs and reports new devices.
pub async fn monitoring() -> laravel::Result<bool> {
    crate::settings::get_bool("internet.monitoring").await
}

/// The kill switch: with it off, no action touches the router.
pub async fn writes() -> laravel::Result<bool> {
    crate::settings::get_bool("internet.writes").await
}

/// The per-minute sweep: records LAN devices and alerts on new ones. Off when the router isn't
/// set up or monitoring is off. Returns how many new devices it found.
pub async fn poll() -> laravel::Result<Result<usize, router::RouterError>> {
    let config = config();
    if !config.configured() || !monitoring().await? {
        return Ok(Ok(0));
    }
    let owner = alerts::owner().await?.map(|user| user.id);
    let fresh = match devices::sweep(&router::Router::new(config.clone()), &config, owner).await? {
        Ok(fresh) => fresh,
        Err(error) => return Ok(Err(error)),
    };
    for mut device in fresh.iter().cloned() {
        alerts::send_new_device(&mut device).await?;
    }
    Ok(Ok(fresh.len()))
}

/// The per-minute uplink check.
pub async fn watch() -> laravel::Result<Result<Vec<wan::Sample>, router::RouterError>> {
    let config = config();
    if !config.configured() {
        return Ok(Ok(Vec::new()));
    }
    wan::check(&router::Router::new(config.clone()), &config).await
}
