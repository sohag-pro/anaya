use laravel::console::{Console, command};

use crate::internet::{self, alerts, speed};

/// Read the LAN from the router now and alert on new devices.
#[command("internet:sweep")]
pub async fn internet_sweep(console: &mut Console) -> laravel::Result<u8> {
    match internet::poll().await? {
        Ok(count) => {
            console.info(format!("Swept the LAN. {count} new devices."));
            Ok(0)
        }
        Err(error) => {
            console.error(error.to_string());
            Ok(1)
        }
    }
}

/// Check every uplink now.
#[command("internet:watch")]
pub async fn internet_watch(console: &mut Console) -> laravel::Result<u8> {
    match internet::watch().await? {
        Ok(samples) => {
            for sample in samples {
                let state = if sample.up { "up" } else { "down" };
                console.line(format!("{}: {state}", sample.link));
            }
            Ok(0)
        }
        Err(error) => {
            console.error(error.to_string());
            Ok(1)
        }
    }
}

/// Run a speed test through the active uplink, even when one isn't due.
#[command("internet:speedtest")]
pub async fn internet_speedtest(console: &mut Console) -> laravel::Result<u8> {
    let config = internet::config();
    if !config.configured() {
        console.error(internet::NOT_CONFIGURED);
        return Ok(1);
    }
    match speed::maybe_run(&internet::router(), &config, speed::Trigger::Manual).await? {
        Ok(test) => match (&test.error, test.down_mbps, test.up_mbps) {
            (None, Some(down), Some(up)) => {
                console.info(format!("{down} Mb/s down, {up} Mb/s up."));
                Ok(0)
            }
            (error, _, _) => {
                console.error(error.clone().unwrap_or_else(|| "The test failed.".to_owned()));
                Ok(1)
            }
        },
        Err(skipped) => {
            console.line(skipped.message());
            Ok(0)
        }
    }
}

/// Send the new-device digest now, if anything is waiting.
#[command("internet:digest")]
pub async fn internet_digest(console: &mut Console) -> laravel::Result<u8> {
    let sent = alerts::send_digest().await?;
    console.line(format!("{sent} devices in the digest."));
    Ok(0)
}
