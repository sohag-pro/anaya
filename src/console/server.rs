use laravel::console::{Console, command};

use crate::server;

/// Ask the TrueNAS box for a fresh snapshot now.
#[command("server:refresh")]
pub async fn server_refresh(console: &mut Console) -> laravel::Result<u8> {
    match server::refresh().await? {
        None => {
            console.info("Server snapshot updated.");
            Ok(0)
        }
        Some(failure) => {
            console.error(failure.message());
            Ok(1)
        }
    }
}
