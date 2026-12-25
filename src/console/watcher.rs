use laravel::console::{Console, command};

use crate::github::Gh;
use crate::watcher;

/// Look at the watched repositories' open pull requests now and start reviews for new heads.
#[command("watcher:tick")]
pub async fn watcher_tick(console: &mut Console) -> laravel::Result<u8> {
    if !watcher::enabled().await? {
        console.error("The watcher is off. Turn it on in Settings > Reviews.");
        return Ok(1);
    }
    let gh = laravel::resolve::<dyn Gh>().await?;
    let run = watcher::tick(&*gh).await?;
    console.info(format!(
        "Read {} repositories and {} open pull requests. Started {}; skipped {} drafts, {} too old, {} already seen and {} over the caps.",
        run.repos_scanned, run.prs_seen, run.started, run.skipped_draft, run.skipped_age, run.skipped_seen, run.skipped_cap
    ));
    if let Some(note) = &run.note {
        console.line(note);
    }
    Ok(if run.errors > 0 { 1 } else { 0 })
}
