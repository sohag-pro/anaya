use laravel::console::{Console, command};

use crate::power;

/// Fold finished minutes of plug readings into the rollup table.
#[command("power:rollup")]
pub async fn power_rollup(console: &mut Console) -> laravel::Result<u8> {
    let config = power::config();
    let written = power::rollup(&config.device).await?;
    console.info(format!("Rolled up {written} minutes."));
    Ok(0)
}

/// Check whether the plug sidecar has gone quiet.
#[command("power:watchdog")]
pub async fn power_watchdog(console: &mut Console) -> laravel::Result<u8> {
    power::watchdog().await?;
    console.info("Watchdog checked.");
    Ok(0)
}
