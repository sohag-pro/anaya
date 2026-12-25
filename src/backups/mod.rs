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
