//! Internet: the home MikroTik router. Devices on the LAN, the uplinks to the internet, speed tests.

use crate::config::internet::Internet;

pub mod oui;
pub mod router;

pub const NOT_CONFIGURED: &str = "The router isn't set up.";

pub fn config() -> Internet {
    let app = laravel::config();
    app.section::<Internet>().clone()
}

pub fn router() -> router::Router {
    router::Router::new(config())
}
