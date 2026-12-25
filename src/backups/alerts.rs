//! Push alerts for Backups. Each kind fires at most once every six hours until Drive copies
//! succeed again, which sends one "back" message and clears them all.

use laravel::cache;
use laravel::time::{Timestamp, ToSpan};

use crate::internet::alerts::owner;
use crate::models::{BackupRun, RunKind, RunStatus};
use crate::push::{self, Notification};

const FAILED: &str = "backups:alert:failed";
const DRIVE: &str = "backups:alert:drive";
const STALE: &str = "backups:alert:stale";
const MARKERS: [&str; 3] = [FAILED, DRIVE, STALE];

fn excerpt(text: &str) -> String {
    let squished = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if squished.chars().count() > 300 {
        format!("{}…", squished.chars().take(299).collect::<String>())
    } else {
        squished
    }
}

async fn send(marker: &str, title: &str, body: String) -> laravel::Result<bool> {
    if !cache::add(marker, true, 6.hours()).await? {
        return Ok(false);
    }
    let Some(user) = owner().await? else { return Ok(false) };
    let note = Notification::new(title, body, "/backups")
        .tag("backups", marker.rsplit(':').next().unwrap_or("alert"))
        .urgent();
    Ok(push::notify(user.id, &note).await > 0)
}

/// Called when a backup run finishes.
pub async fn concluded(run: &BackupRun) -> laravel::Result<()> {
    if run.kind != RunKind::Backup {
        return Ok(());
    }
    let error = run.error.as_deref().map(excerpt).unwrap_or_default();
    match run.status {
        RunStatus::Failed => {
            send(
                FAILED,
                "Backup failed",
                if error.is_empty() {
                    "No archive was written.".into()
                } else {
                    error
                },
            )
            .await?;
        }
        RunStatus::Partial => {
            let body = format!("The local archive is safe, but Google Drive didn't get it. {error}");
            send(DRIVE, "Drive copy failed", body.trim().to_owned()).await?;
        }
        _ => {}
    }
    if run.drive == Some(true) {
        recovered().await?;
    }
    Ok(())
}

pub async fn recovered() -> laravel::Result<()> {
    let mut any = false;
    for marker in MARKERS {
        if cache::has(marker).await? {
            any = true;
            cache::forget(marker).await?;
        }
    }
    if any && let Some(user) = owner().await? {
        let note = Notification::new(
            "Backups reach Drive again",
            "The latest archive is on Google Drive.",
            "/backups",
        )
        .tag("backups", "recovered");
        push::notify(user.id, &note).await;
    }
    Ok(())
}

pub async fn drive_offline(reason: &str) -> laravel::Result<bool> {
    send(
        DRIVE,
        "Google Drive is offline",
        format!("{}. Backups still land locally.", excerpt(reason)),
    )
    .await
}

pub async fn stale(since: Timestamp) -> laravel::Result<bool> {
    let tz = crate::settings::timezone().await?;
    let hours = (Timestamp::now().as_second() - since.as_second()) / 3600;
    let when = since.to_zoned_datetime(tz).strftime("%a %-d %b, %-I:%M %p").to_string();
    send(
        STALE,
        "No offsite backup",
        format!("The last Drive copy is {hours} hours old ({when})."),
    )
    .await
}
