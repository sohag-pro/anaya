//! One backup run: dump the database, seal it with the stored files and `.env`, keep it locally,
//! copy it to Drive and sweep old archives. Every step lands in the run's log.

use std::path::PathBuf;

use laravel::cache;
use laravel::model::{create, update};
use laravel::process::Process;
use laravel::time::{Timestamp, ToSpan};
use serde_json::json;

use super::archive::{self, Source};
use super::catalog;
use super::drive;
use super::postgres::Target;
use crate::models::{BackupRun, RunKind, RunStatus, RunTrigger};

/// Shared by backups and restores, so only one runs at a time.
pub const BUSY_LOCK: &str = "backups:busy";
/// Longest a run may hold the lock. A run still `running` after this died.
pub const MAX_RUN_HOURS: i64 = 2;
const LOG_LIMIT: usize = 4096;

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    NotArmed,
    Busy,
    Finished(RunStatus),
}

pub async fn clock(at: Timestamp) -> String {
    let tz = crate::settings::timezone()
        .await
        .unwrap_or(laravel::time::tz::TimeZone::UTC);
    at.to_zoned_datetime(tz).strftime("%H:%M:%S").to_string()
}

fn trim_log(log: &mut String) {
    if log.len() > LOG_LIMIT {
        let mut cut = log.len() - LOG_LIMIT;
        while !log.is_char_boundary(cut) {
            cut += 1;
        }
        let rest = &log[cut..];
        let start = rest.find('\n').map_or(0, |at| at + 1);
        *log = rest[start..].to_owned();
    }
}

async fn append(run: &mut BackupRun, line: String) -> laravel::Result<()> {
    let mut log = run.log.clone().unwrap_or_default();
    log.push_str(&line);
    log.push('\n');
    trim_log(&mut log);
    update!(run { log: Some(log) }).await?;
    Ok(())
}

pub async fn step(run: &mut BackupRun, name: &str) -> laravel::Result<()> {
    let line = format!("{} {name}", clock(Timestamp::now()).await);
    update!(run {
        step: Some(name.to_owned())
    })
    .await?;
    append(run, line).await
}

pub async fn note(run: &mut BackupRun, text: &str) -> laravel::Result<()> {
    let line = format!("{}   {text}", clock(Timestamp::now()).await);
    append(run, line).await
}

pub async fn finish(run: &mut BackupRun, status: RunStatus, error: Option<String>) -> laravel::Result<()> {
    update!(run {
        status: status,
        error: error,
        finished_at: Some(Timestamp::now())
    })
    .await?;
    Ok(())
}

pub async fn begin(kind: RunKind, trigger: RunTrigger) -> laravel::Result<BackupRun> {
    create!(BackupRun {
        kind: kind,
        trigger: trigger,
        status: RunStatus::Running,
        started_at: Some(Timestamp::now()),
    })
    .await
}

fn temp_dir(run: &BackupRun) -> PathBuf {
    laravel::config()
        .app
        .storage_path(format!("app/backup-temp/run-{}", run.id))
}

/// `pg_dump` into `dest`, credentials in the environment.
pub async fn dump(target: &Target, dest: &std::path::Path) -> Result<(), String> {
    let config = super::config();
    let file = format!("--file={}", dest.display());
    let result = Process::new([
        config.pg_dump.as_str(),
        "--format=plain",
        "--no-owner",
        "--no-privileges",
        "--clean",
        "--if-exists",
        file.as_str(),
    ])
    .envs(target.envs())
    .timeout(30.minutes())
    .run()
    .await
    .map_err(|error| format!("pg_dump didn't run: {error}"))?;
    if result.failed() {
        let output = result.error_output();
        return Err(format!("pg_dump failed: {}", output.trim()));
    }
    Ok(())
}

/// What a restore checks before it touches anything.
pub async fn manifest(target: &Target) -> laravel::Result<serde_json::Value> {
    let tables = laravel::db::query!("SELECT relname, n_live_tup FROM pg_stat_user_tables ORDER BY relname")
        .select()
        .await?;
    let mut counts = serde_json::Map::new();
    for row in tables {
        counts.insert(
            row.try_get::<String>("relname")?,
            json!(row.try_get::<i64>("n_live_tup")?),
        );
    }
    let migrations: Vec<String> = laravel::db::query!("SELECT migration FROM migrations ORDER BY id")
        .select()
        .await?
        .iter()
        .map(|row| row.try_get::<String>("migration"))
        .collect::<Result<_, _>>()?;
    Ok(json!({
        "format": archive::FORMAT,
        "layout": archive::LAYOUT,
        "created_at": Timestamp::now(),
        "app_env": laravel::config().app.env.to_string(),
        "db_driver": "postgres",
        "database": target.database,
        "tables": counts,
        "migrations": migrations,
    }))
}

/// Everything that goes into an archive besides the manifest.
pub fn sources(dump: &std::path::Path, database: &str) -> std::io::Result<Vec<Source>> {
    let app = &laravel::config().app;
    let mut sources = vec![Source {
        name: format!("{}postgres-{database}.sql", archive::DUMP_DIR),
        path: dump.to_path_buf(),
    }];
    let env = app.base_path.join(".env");
    if env.is_file() {
        sources.push(Source {
            name: ".env".into(),
            path: env,
        });
    }
    let storage = app.storage_path("app");
    let exclude = [catalog::root(), app.storage_path("app/backup-temp")];
    sources.extend(archive::collect(&storage, "storage/app", &exclude)?);
    Ok(sources)
}

/// Writes one archive into `folder` ("" or "pre-restore/") and returns its name and size.
pub async fn write_archive(run: &mut BackupRun, folder: &str) -> Result<(String, u64), String> {
    let config = super::config();
    let password = config
        .password
        .clone()
        .filter(|password| !password.is_empty())
        .ok_or_else(|| "BACKUP_ARCHIVE_PASSWORD is not set; refusing to write an unencrypted archive.".to_owned())?;
    let target = Target::current()?;
    let temp = temp_dir(run);
    std::fs::create_dir_all(&temp).map_err(|error| error.to_string())?;
    let dump_path = temp.join("dump.sql");

    step(run, "dump").await.map_err(|error| error.to_string())?;
    dump(&target, &dump_path).await?;
    let manifest = manifest(&target).await.map_err(|error| error.to_string())?;

    step(run, "archive").await.map_err(|error| error.to_string())?;
    let tz = crate::settings::timezone().await.map_err(|error| error.to_string())?;
    let name = format!("{folder}{}", catalog::file_name(Timestamp::now(), &tz));
    let dest = catalog::root().join(&name);
    let sources = sources(&dump_path, &target.database).map_err(|error| error.to_string())?;
    let size = tokio::task::spawn_blocking(move || archive::write(&dest, &password, &manifest, &sources))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())?;
    let _ = std::fs::remove_dir_all(&temp);
    Ok((name, size))
}

/// The waits between Drive upload attempts: the configured one, then four times it.
fn retry_delays() -> Vec<u64> {
    let first = super::config().drive_retry_seconds.max(0) as u64;
    vec![first, first * 4]
}

/// Runs one backup. A busy vault or a missing passphrase returns without a row, unless `run` is
/// a row the caller already made, which then records why it stood down.
pub async fn backup(trigger: RunTrigger, run: Option<BackupRun>) -> laravel::Result<Outcome> {
    let config = super::config();
    if !config.armed() {
        if let Some(mut run) = run {
            finish(
                &mut run,
                RunStatus::Failed,
                Some("Backups are off: set BACKUP_ARCHIVE_PASSWORD.".into()),
            )
            .await?;
        }
        return Ok(Outcome::NotArmed);
    }
    let lock = cache::lock(BUSY_LOCK, MAX_RUN_HOURS.hours())?;
    if !lock.acquire().await? {
        if let Some(mut run) = run {
            update!(run { step: Some("lock") }).await?;
            finish(&mut run, RunStatus::Failed, Some("busy".into())).await?;
        }
        return Ok(Outcome::Busy);
    }
    let mut run = match run {
        Some(mut run) => {
            update!(run {
                status: RunStatus::Running,
                started_at: Some(Timestamp::now())
            })
            .await?;
            run
        }
        None => begin(RunKind::Backup, trigger).await?,
    };
    let result = backup_steps(&mut run).await;
    let _ = std::fs::remove_dir_all(temp_dir(&run));
    lock.release().await?;
    let status = result?;
    super::alerts::concluded(&run).await?;
    Ok(Outcome::Finished(status))
}

async fn backup_steps(run: &mut BackupRun) -> laravel::Result<RunStatus> {
    let (name, size) = match write_archive(run, "").await {
        Ok(written) => written,
        Err(error) => {
            finish(run, RunStatus::Failed, Some(error)).await?;
            return Ok(RunStatus::Failed);
        }
    };
    update!(run {
        archive: Some(name.clone()),
        size_bytes: Some(size as i64),
        local: Some(true)
    })
    .await?;
    note(run, &format!("sealed {name}, {size} bytes")).await?;

    let mut errors = Vec::new();
    let link = drive::status().await?;
    if link.linked() {
        step(run, "drive").await?;
        match drive::upload_with_retries(run, &name, &retry_delays()).await? {
            Ok(()) => update!(run { drive: Some(true) }).await?,
            Err(error) => {
                update!(run { drive: Some(false) }).await?;
                errors.push(format!("drive: {error}"));
            }
        }
    }

    step(run, "retention").await?;
    errors.extend(super::sweep().await?);
    if run.drive == Some(true) {
        errors.extend(super::sweep_drive().await?);
    }

    let status = if link.linked() && run.drive != Some(true) {
        RunStatus::Partial
    } else {
        RunStatus::Ok
    };
    let error = (!errors.is_empty()).then(|| errors.join("\n"));
    finish(run, status, error).await?;
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::trim_log;

    #[test]
    fn the_log_keeps_its_newest_whole_lines() {
        let mut log: String = (0..400).map(|n| format!("10:00:00 line {n}\n")).collect();
        trim_log(&mut log);
        assert!(log.len() <= 4096);
        assert!(log.starts_with("10:00:00 line"));
        assert!(log.ends_with("line 399\n"));
    }
}
