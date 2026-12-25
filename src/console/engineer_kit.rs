use laravel::console::{Console, command};

use crate::campaigns::lane::{self, kit};

/// Install or update the engineer agent kit on the runner: the pinned Claude Code CLI, the
/// session wrapper and the credential proxy.
#[command("missions:engineer-kit")]
pub async fn engineer_kit(
    /// List the steps without touching the runner.
    #[arg(long)]
    dry_run: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    let config = lane::config();
    let version = config
        .cli_version()
        .unwrap_or("(ENGINEER_CLI_VERSION is not set)")
        .to_owned();
    if dry_run {
        for (number, step) in kit::steps(&version).iter().enumerate() {
            console.line(format!("{}. {step}", number + 1));
        }
        console.line("Dry run: nothing was sent to the runner.");
        return Ok(0);
    }
    let engine = crate::runner::engine().await?;
    let mut lines = Vec::new();
    let result = kit::install(&*engine, &config, |step| lines.push(step.to_owned())).await;
    for (number, step) in lines.iter().enumerate() {
        console.line(format!("{}. {step}", number + 1));
    }
    match result {
        Ok(stamp) => {
            console.info(format!("The engineer kit is ready ({}).", &stamp[..12]));
            let missing = lane::missing();
            if !missing.is_empty() {
                console.line(format!(
                    "Engineer lanes stay off until these are set: {}.",
                    missing.join(", ")
                ));
            }
            Ok(0)
        }
        Err(error) => {
            console.error(error);
            Ok(1)
        }
    }
}
