//! Backups: hourly AES-256 archives of the database, stored files and `.env`, kept on local disk
//! and copied to Google Drive, with tiered retention and a guarded restore.

pub mod alerts;
pub mod archive;
pub mod catalog;
pub mod drive;
pub mod env_merge;
pub mod postgres;
pub mod restore;
pub mod retention;
pub mod run;

pub fn config() -> crate::config::backups::Backups {
    laravel::config().section::<crate::config::backups::Backups>().clone()
}

/// Deletes local archives that fell out of every tier. Returns one line per failure.
pub async fn sweep() -> laravel::Result<Vec<String>> {
    let config = config();
    let tz = crate::settings::timezone().await?;
    let now = laravel::time::Timestamp::now();
    let root = catalog::root();
    let found = catalog::scan_local(&root);
    let archives: Vec<retention::Archive> = catalog::merge(&found, &[], now, &tz)
        .into_iter()
        .map(|entry| retention::Archive {
            name: entry.name,
            at: entry.at,
            pre_restore: entry.pre_restore,
        })
        .collect();
    let mut errors = Vec::new();
    for name in retention::expired(&archives, now, &tz, config.pre_restore_days) {
        if let Err(error) = std::fs::remove_file(root.join(&name)) {
            errors.push(format!("cleanup local {name}: {error}"));
        }
    }
    Ok(errors)
}

/// Deletes Drive archives that fell out of every tier. Returns one line per failure.
pub async fn sweep_drive() -> laravel::Result<Vec<String>> {
    let config = config();
    let files = match drive::list().await? {
        Ok(files) => files,
        Err(error) => return Ok(vec![format!("cleanup drive: {error}")]),
    };
    let tz = crate::settings::timezone().await?;
    let now = laravel::time::Timestamp::now();
    let found: Vec<catalog::Found> = files.iter().map(|(found, _)| found.clone()).collect();
    let archives: Vec<retention::Archive> = catalog::merge(&[], &found, now, &tz)
        .into_iter()
        .map(|entry| retention::Archive {
            name: entry.name,
            at: entry.at,
            pre_restore: entry.pre_restore,
        })
        .collect();
    let mut errors = Vec::new();
    for name in retention::expired(&archives, now, &tz, config.pre_restore_days) {
        for (found, id) in files.iter().filter(|(found, _)| found.name == name) {
            if let Err(error) = drive::delete(id).await? {
                errors.push(format!("cleanup drive {}: {error}", found.name));
            }
        }
    }
    Ok(errors)
}

/// The hourly health check: alert when Drive is offline or the newest Drive copy is too old.
/// Unlinked Drive is never stale, because offsite was never set up.
pub async fn health() -> laravel::Result<drive::Status> {
    let config = config();
    let status = drive::status().await?;
    if !config.armed() || !status.linked() {
        return Ok(status);
    }
    if let drive::Status::Offline(reason) = &status {
        alerts::drive_offline(reason).await?;
    }
    let since = last_offsite()
        .await?
        .or(drive::link().await?.map(|link| link.linked_at));
    if let Some(since) = since
        && laravel::time::Timestamp::now().as_second() - since.as_second() > config.stale_hours * 3600
    {
        alerts::stale(since).await?;
    }
    Ok(status)
}

/// When the newest backup reached Drive.
pub async fn last_offsite() -> laravel::Result<Option<laravel::time::Timestamp>> {
    use crate::models::{BackupRun, RunKind};
    Ok(BackupRun::query()
        .filter(BackupRun::kind.eq(RunKind::Backup))
        .filter(BackupRun::drive.eq(true))
        .order_by(BackupRun::finished_at.desc())
        .first()
        .await?
        .and_then(|run| run.finished_at))
}

/// Closes runs that died: `running` past the run limit, `queued` past fifteen minutes.
pub async fn expire_stale() -> laravel::Result<()> {
    use crate::models::{BackupRun, RunStatus};
    use laravel::time::{Timestamp, ToSpan};
    let now = Timestamp::now();
    BackupRun::query()
        .filter(BackupRun::status.eq(RunStatus::Running))
        .filter(BackupRun::started_at.lt(now - run::MAX_RUN_HOURS.hours()))
        .update()
        .status(RunStatus::Failed)
        .error(Some("abandoned: no progress for two hours".to_owned()))
        .finished_at(Some(now))
        .await?;
    BackupRun::query()
        .filter(BackupRun::status.eq(RunStatus::Queued))
        .filter(BackupRun::created_at.lt(now - 15.minutes()))
        .update()
        .status(RunStatus::Failed)
        .step(Some("queue".to_owned()))
        .error(Some("never started: the app restarted before it ran".to_owned()))
        .finished_at(Some(now))
        .await?;
    // Drive downloads handed to the browser.
    let temp = laravel::config().app.storage_path("app/backup-temp");
    if let Ok(entries) = std::fs::read_dir(&temp) {
        for entry in entries.flatten() {
            let old = entry
                .metadata()
                .and_then(|meta| meta.modified())
                .is_ok_and(|at| at.elapsed().is_ok_and(|age| age.as_secs() > 3600));
            if old && entry.file_name().to_string_lossy().starts_with("download-") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    Ok(())
}

/// Drive's archives with ids, cached for five minutes per finished run so a new archive shows at
/// once. A failed listing is cached for a minute with its reason.
pub async fn drive_files() -> laravel::Result<Result<Vec<(catalog::Found, String)>, String>> {
    use crate::models::BackupRun;
    use laravel::cache;
    use laravel::time::ToSpan;

    if drive::status().await? != drive::Status::Online {
        return Ok(Ok(Vec::new()));
    }
    let newest = BackupRun::query()
        .order_by(BackupRun::id.desc())
        .first()
        .await?
        .map_or(0, |run| run.id);
    let key = format!("backups:catalog:drive:{newest}");
    if let Some(cached) = cache::get::<Result<Vec<(catalog::Found, String)>, String>>(&key).await? {
        return Ok(cached);
    }
    let listed = drive::list().await?;
    let ttl = if listed.is_ok() { 5.minutes() } else { 1.minutes() };
    cache::put(&key, &listed, ttl).await?;
    Ok(listed)
}

/// The sidebar count: one when the newest backup failed or the offsite copy is overdue.
pub async fn badge() -> laravel::Result<u64> {
    use crate::models::{BackupRun, RunKind, RunStatus};
    let config = config();
    if !config.armed() {
        return Ok(0);
    }
    let latest = BackupRun::query()
        .filter(BackupRun::kind.eq(RunKind::Backup))
        .filter(BackupRun::status.is_in([RunStatus::Ok, RunStatus::Partial, RunStatus::Failed]))
        .order_by(BackupRun::id.desc())
        .first()
        .await?;
    if latest.is_some_and(|run| run.status != RunStatus::Ok) {
        return Ok(1);
    }
    if drive::status().await?.linked() {
        let since = last_offsite()
            .await?
            .or(drive::link().await?.map(|link| link.linked_at));
        if since
            .is_some_and(|at| laravel::time::Timestamp::now().as_second() - at.as_second() > config.stale_hours * 3600)
        {
            return Ok(1);
        }
    }
    Ok(0)
}
