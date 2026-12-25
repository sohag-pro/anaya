use laravel::console::{Console, command};

use crate::uptime;

/// Copy monitors and their status timeline from OneUptime now.
#[command("uptime:sync")]
pub async fn uptime_sync(console: &mut Console) -> laravel::Result<u8> {
    match uptime::sync().await? {
        Ok(counts) => {
            console.info(format!(
                "Synced {} monitors and {} timeline rows. {} flagged for the digest.",
                counts.monitors, counts.events, counts.flagged
            ));
            Ok(0)
        }
        Err(error) => {
            console.error(error);
            Ok(1)
        }
    }
}

/// Keep Anaya's own monitor out of the digest for a while, around a deploy.
#[command("uptime:quiet")]
pub async fn uptime_quiet(
    /// How many minutes to stay quiet.
    #[arg(default_value_t = 15)]
    minutes: i64,
    console: &mut Console,
) -> laravel::Result<u8> {
    let until = uptime::quiet_self(minutes).await?;
    console.info(format!("Anaya's own monitor is quiet until {until}."));
    Ok(0)
}

/// Send the Services digest now, if anything is waiting.
#[command("uptime:digest")]
pub async fn uptime_digest(console: &mut Console) -> laravel::Result<u8> {
    if uptime::digest::run(true).await? {
        console.info("Digest sent.");
    } else {
        console.line("Nothing to send, or no browser took it.");
    }
    Ok(0)
}
