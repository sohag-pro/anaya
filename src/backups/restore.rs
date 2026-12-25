//! Restoring an archive over the live app. Everything that can refuse happens before anything
//! changes: the passphrase, the format, the database driver and the migration set. A snapshot of
//! the live app is taken first, and the app shows a restoring page while the import runs.

use std::path::{Path, PathBuf};

use laravel::cache;
use laravel::model::{create, update};
use laravel::process::Process;
use laravel::time::{Timestamp, ToSpan};
use serde_json::Value;

use super::archive::{self, ArchiveError};
use super::catalog;
use super::env_merge;
use super::postgres::Target;
use super::run::{self, BUSY_LOCK, MAX_RUN_HOURS, finish, note, step};
use crate::models::{BackupRun, RunKind, RunStatus, RunTrigger};

#[derive(Debug, Clone)]
pub struct Request {
    pub name: String,
    pub password: String,
    pub with_env: bool,
}

/// A refusal before anything changed, or a failure after, with the step it happened at.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Busy,
    Refused(String),
    Failed {
        step: String,
        error: String,
        snapshot: Option<String>,
    },
    Restored {
        snapshot: Option<String>,
        env: Option<String>,
    },
}

/// The file that holds every other request while a restore runs. It lives on disk because the
/// import replaces the database, cache included.
pub fn gate_path() -> PathBuf {
    laravel::config().app.storage_path("framework/restoring")
}

pub fn restoring() -> bool {
    gate_path().exists()
}

fn gate(on: bool) {
    let path = gate_path();
    if on {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&path, Timestamp::now().to_string());
    } else {
        let _ = std::fs::remove_file(&path);
    }
}

/// Checks the manifest against this app. Every message says nothing was touched.
pub fn validate(manifest: &Value, live_migrations: &[String]) -> Result<(), String> {
    if manifest["format"].as_u64() != Some(archive::FORMAT) {
        return Err("Not a format 1 backup manifest; nothing was touched.".into());
    }
    if manifest["layout"].as_str() != Some(archive::LAYOUT) {
        return Err(format!(
            "Unsupported archive layout '{}'; nothing was touched.",
            manifest["layout"].as_str().unwrap_or("none")
        ));
    }
    if manifest["db_driver"].as_str() != Some("postgres") {
        return Err(format!(
            "The archive holds a '{}' dump but this app runs Postgres; nothing was touched.",
            manifest["db_driver"].as_str().unwrap_or("unknown")
        ));
    }
    let newer: Vec<&str> = manifest["migrations"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .filter(|name| !live_migrations.iter().any(|live| live == name))
                .collect()
        })
        .unwrap_or_default();
    if !newer.is_empty() {
        return Err(format!(
            "The archive is newer than this app: migrations {} aren't here. Deploy a newer Anaya, then restore again.",
            newer.join(", ")
        ));
    }
    Ok(())
}

async fn live_migrations() -> laravel::Result<Vec<String>> {
    let rows = laravel::db::query!("SELECT migration FROM migrations ORDER BY id")
        .select()
        .await?;
    rows.iter().map(|row| row.try_get::<String>("migration")).collect()
}

/// Where the archive is on this machine, downloading a Drive-only copy to `temp` first.
async fn source(name: &str, temp: &Path) -> laravel::Result<Result<PathBuf, String>> {
    if !catalog::valid_name(name) {
        return Ok(Err("That archive isn't in the catalog.".into()));
    }
    let local = catalog::root().join(name);
    if local.is_file() {
        return Ok(Ok(local));
    }
    let files = match super::drive::list().await? {
        Ok(files) => files,
        Err(error) => {
            return Ok(Err(format!(
                "The archive isn't on this disk and Drive is unavailable: {error}"
            )));
        }
    };
    let Some((_, id)) = files.iter().find(|(found, _)| found.name == name) else {
        return Ok(Err("That archive isn't in the catalog.".into()));
    };
    let dest = temp.join("download.zip");
    Ok(super::drive::download(id, &dest).await?.map(|()| dest))
}

/// Opens and checks an archive without changing anything: the panel calls this before it queues
/// a restore, so a wrong passphrase fails on the form.
pub async fn check(name: &str, password: &str) -> laravel::Result<Result<(), String>> {
    let temp = std::env::temp_dir().join(format!("anaya-check-{}", laravel::str::random(12)));
    std::fs::create_dir_all(&temp)?;
    let result = async {
        let path = match source(name, &temp).await? {
            Ok(path) => path,
            Err(error) => return Ok(Err(error)),
        };
        let password = password.to_owned();
        let opened = tokio::task::spawn_blocking(move || archive::open(&path, &password)).await?;
        Ok(match opened {
            Ok(manifest) => validate(&manifest, &live_migrations().await?),
            Err(error) => Err(error.to_string()),
        })
    }
    .await;
    let _ = std::fs::remove_dir_all(&temp);
    result
}

/// Empties `dir` except for the top-level names in `keep`, then moves everything from `from` in.
fn replace_dir(dir: &Path, from: &Path, keep: &[&str]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if keep.iter().any(|name| entry.file_name() == *name) {
            continue;
        }
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            std::fs::remove_dir_all(&path)?;
        } else {
            std::fs::remove_file(&path)?;
        }
    }
    if !from.exists() {
        return Ok(());
    }
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        if keep.iter().any(|name| entry.file_name() == *name) {
            continue;
        }
        let target = dir.join(entry.file_name());
        if std::fs::rename(entry.path(), &target).is_err() {
            copy_tree(&entry.path(), &target)?;
        }
    }
    Ok(())
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(from, to).map(|_| ())
    }
}

/// Writes `.env` atomically with mode 0600.
fn write_env(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let temp = path.with_extension(format!("restore-{}", std::process::id()));
    {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
    }
    std::fs::rename(&temp, path)
}

async fn psql(target: &Target, args: &[&str]) -> Result<(), String> {
    let config = super::config();
    let mut command = vec![config.psql.as_str(), "--quiet", "--no-psqlrc", "-v", "ON_ERROR_STOP=1"];
    command.extend_from_slice(args);
    let result = Process::new(command)
        .envs(target.envs())
        .timeout(60.minutes())
        .run()
        .await
        .map_err(|error| format!("psql didn't run: {error}"))?;
    if result.failed() {
        return Err(format!("psql failed: {}", result.error_output().trim()));
    }
    Ok(())
}

/// Runs a restore under the busy lock. `run` is the row the caller made for it.
pub async fn restore(request: Request, mut run: BackupRun) -> laravel::Result<Outcome> {
    let lock = cache::lock(BUSY_LOCK, MAX_RUN_HOURS.hours())?;
    if !lock.acquire().await? {
        update!(run { step: Some("lock") }).await?;
        finish(&mut run, RunStatus::Failed, Some("busy".into())).await?;
        return Ok(Outcome::Busy);
    }
    update!(run {
        status: RunStatus::Running,
        started_at: Some(Timestamp::now()),
        archive: Some(request.name.clone()),
    })
    .await?;
    let temp = laravel::config()
        .app
        .storage_path(format!("app/backup-temp/restore-{}", laravel::str::random(12)));
    std::fs::create_dir_all(&temp)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o700));
    }
    let outcome = steps(&request, &mut run, &temp).await;
    let _ = std::fs::remove_dir_all(&temp);
    gate(false);
    // The import replaced the cache table, lock included; releasing is best effort.
    let _ = lock.release().await;
    let outcome = outcome?;
    match &outcome {
        Outcome::Restored { .. } => finish(&mut run, RunStatus::Ok, None).await?,
        Outcome::Refused(error) => finish(&mut run, RunStatus::Failed, Some(error.clone())).await?,
        Outcome::Failed { error, snapshot, .. } => {
            let mut text = error.clone();
            if let Some(snapshot) = snapshot {
                text.push_str(&format!("\nPre-restore snapshot: {snapshot}"));
            }
            finish(&mut run, RunStatus::Failed, Some(text)).await?;
        }
        Outcome::Busy => {}
    }
    Ok(outcome)
}

async fn steps(request: &Request, run: &mut BackupRun, temp: &Path) -> laravel::Result<Outcome> {
    let refused = |message: String| Ok(Outcome::Refused(message));

    step(run, "decrypt").await?;
    let path = match source(&request.name, temp).await? {
        Ok(path) => path,
        Err(error) => return refused(error),
    };
    let password = request.password.clone();
    let opened = {
        let path = path.clone();
        tokio::task::spawn_blocking(move || archive::open(&path, &password)).await?
    };
    let manifest = match opened {
        Ok(manifest) => manifest,
        Err(error @ ArchiveError::WrongPassphrase) => return refused(error.to_string()),
        Err(error) => return refused(error.to_string()),
    };

    step(run, "validate").await?;
    let live = live_migrations().await?;
    if let Err(error) = validate(&manifest, &live) {
        return refused(error);
    }
    let extracted = temp.join("files");
    let names = {
        let (path, password, dest) = (path.clone(), request.password.clone(), extracted.clone());
        tokio::task::spawn_blocking(move || archive::extract(&path, &password, &dest)).await?
    };
    let names = match names {
        Ok(names) => names,
        Err(error) => return refused(error.to_string()),
    };
    let dumps: Vec<&String> = names
        .iter()
        .filter(|name| name.starts_with(archive::DUMP_DIR) && name.ends_with(".sql"))
        .collect();
    let [dump] = dumps.as_slice() else {
        return refused(format!(
            "The archive should hold exactly one database dump, not {}.",
            dumps.len()
        ));
    };
    let dump = extracted.join(dump);
    let target = match Target::current() {
        Ok(target) => target,
        Err(error) => return refused(error),
    };

    // A fresh host has nothing worth a snapshot.
    let snapshot = if live.is_empty() {
        note(run, "no live data; snapshot skipped").await?;
        None
    } else {
        step(run, "snapshot").await?;
        match run::write_archive(run, &format!("{}/", catalog::PRE_RESTORE)).await {
            Ok((name, _)) => {
                note(run, &format!("pre-restore snapshot: {name}")).await?;
                Some(name)
            }
            Err(error) => {
                return refused(format!(
                    "The pre-restore snapshot failed, so the restore stopped before any change: {error}"
                ));
            }
        }
    };
    let failed = |step: &str, error: String| {
        Ok(Outcome::Failed {
            step: step.to_owned(),
            error,
            snapshot: snapshot.clone(),
        })
    };

    gate(true);
    step(run, "import").await?;
    let keep = run.clone();
    if let Err(error) = psql(&target, &["-c", "DROP SCHEMA public CASCADE; CREATE SCHEMA public;"]).await {
        return failed("import", error);
    }
    let file = dump.to_string_lossy().into_owned();
    if let Err(error) = psql(&target, &["-f", file.as_str()]).await {
        return failed("import", error);
    }
    *run = carry_over(&keep).await?;

    step(run, "files").await?;
    let app = &laravel::config().app;
    let storage = app.storage_path("app");
    let backups_dir = super::config()
        .path
        .trim_start_matches("app/")
        .split('/')
        .next()
        .unwrap_or("backups")
        .to_owned();
    if let Err(error) = replace_dir(
        &storage,
        &extracted.join("storage/app"),
        &[backups_dir.as_str(), "backup-temp"],
    ) {
        return failed("files", error.to_string());
    }

    let mut env_note = None;
    if request.with_env {
        step(run, "env").await?;
        let archived = extracted.join(".env");
        if archived.is_file() {
            let path = app.base_path.join(".env");
            let current = std::fs::read_to_string(&path).unwrap_or_default();
            let archived = std::fs::read_to_string(&archived)?;
            let merged = env_merge::merge(&current, &archived, env_merge::KEEP);
            if let Err(error) = write_env(&path, &merged.text) {
                return failed("env", error.to_string());
            }
            let line = format!(
                "env: {} changed, {} added, kept {}",
                merged.changed.len(),
                merged.added.len(),
                merged.kept.join(", ")
            );
            note(run, &line).await?;
            env_note = Some(line);
        } else {
            note(run, "the archive has no .env; this host's is unchanged").await?;
        }
    }

    step(run, "migrate").await?;
    let exe = std::env::current_exe()?.to_string_lossy().into_owned();
    match Process::new([exe.as_str(), "migrate", "--force"])
        .timeout(10.minutes())
        .run()
        .await
    {
        Ok(result) if result.successful() => {}
        Ok(result) => return failed("migrate", result.error_output().trim().to_owned()),
        Err(error) => return failed("migrate", error.to_string()),
    }
    Ok(Outcome::Restored {
        snapshot,
        env: env_note,
    })
}

/// The import replaced `backup_runs`. Writes this run into the restored table and closes rows
/// the archive caught mid-run.
async fn carry_over(run: &BackupRun) -> laravel::Result<BackupRun> {
    BackupRun::query()
        .filter(BackupRun::status.is_in([RunStatus::Running, RunStatus::Queued]))
        .update()
        .status(RunStatus::Failed)
        .step(Some("restored-snapshot".to_owned()))
        .error(Some("captured mid-run in the restored archive".to_owned()))
        .await?;
    create!(BackupRun {
        kind: RunKind::Restore,
        trigger: run.trigger,
        status: RunStatus::Running,
        step: run.step.clone(),
        archive: run.archive.clone(),
        log: run.log.clone(),
        started_at: run.started_at,
    })
    .await
}

pub async fn begin(trigger: RunTrigger, name: &str) -> laravel::Result<BackupRun> {
    create!(BackupRun {
        kind: RunKind::Restore,
        trigger: trigger,
        status: RunStatus::Queued,
        archive: Some(name.to_owned()),
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_manifest_must_match_this_app() {
        let live = vec!["a".to_owned(), "b".to_owned()];
        let good = json!({ "format": 1, "layout": "app-relative", "db_driver": "postgres", "migrations": ["a"] });
        assert_eq!(validate(&good, &live), Ok(()));
        let mysql = json!({ "format": 1, "layout": "app-relative", "db_driver": "mysql", "migrations": [] });
        assert!(validate(&mysql, &live).unwrap_err().contains("mysql"));
        let newer = json!({ "format": 1, "layout": "app-relative", "db_driver": "postgres", "migrations": ["a", "c"] });
        assert!(validate(&newer, &live).unwrap_err().contains("c aren't here"));
        let old = json!({ "format": 1, "layout": "base_path-relative", "db_driver": "postgres" });
        assert!(validate(&old, &live).is_err());
    }

    #[test]
    fn replacing_a_folder_keeps_the_named_entries() {
        let root = std::env::temp_dir().join(format!("anaya-replace-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (dir, from) = (root.join("live"), root.join("archive"));
        std::fs::create_dir_all(dir.join("backups")).unwrap();
        std::fs::write(dir.join("backups/a.zip"), "keep").unwrap();
        std::fs::write(dir.join("stale.txt"), "drop").unwrap();
        std::fs::create_dir_all(from.join("notes")).unwrap();
        std::fs::write(from.join("notes/n.txt"), "new").unwrap();
        replace_dir(&dir, &from, &["backups"]).unwrap();
        assert!(dir.join("backups/a.zip").exists());
        assert!(!dir.join("stale.txt").exists());
        assert_eq!(std::fs::read_to_string(dir.join("notes/n.txt")).unwrap(), "new");
        let _ = std::fs::remove_dir_all(&root);
    }
}
