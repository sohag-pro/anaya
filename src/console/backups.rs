use laravel::console::{Console, command};

use crate::backups::run::{self, Outcome};
use crate::models::RunTrigger;

/// Take one backup now.
#[command("backups:run")]
pub async fn backups_run(console: &mut Console) -> laravel::Result<u8> {
    match run::backup(RunTrigger::Cli, None).await? {
        Outcome::NotArmed => {
            console.error("Backups are off. Set BACKUP_ARCHIVE_PASSWORD to turn them on.");
            Ok(1)
        }
        Outcome::Busy => {
            console.error("Another backup or restore is running. This one stands down.");
            Ok(1)
        }
        Outcome::Finished(status) => {
            let latest = crate::models::BackupRun::query()
                .order_by(crate::models::BackupRun::id.desc())
                .first()
                .await?;
            let archive = latest.as_ref().and_then(|run| run.archive.clone()).unwrap_or_default();
            console.info(format!("Backup {status:?}: {archive}"));
            if let Some(error) = latest.and_then(|run| run.error) {
                console.error(error);
            }
            Ok(u8::from(status == crate::models::RunStatus::Failed))
        }
    }
}

/// Restore an archive over the live app. The passphrase comes from BACKUP_RESTORE_PASSWORD or a
/// prompt, never from the command line.
#[command("backups:restore")]
pub async fn backups_restore(
    /// The archive's name, such as 2026-12-25-10-00-00.zip or pre-restore/2026-12-25-10-00-00.zip.
    name: Option<String>,
    /// Merge the archived .env into this host's. Database, URL and backup keys stay local.
    #[arg(long)]
    with_env: bool,
    /// Skip the confirmation.
    #[arg(long)]
    force: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    use crate::backups::{catalog, restore};

    let name = match name {
        Some(name) => name,
        None => {
            let mut local: Vec<String> = catalog::scan_local(&catalog::root())
                .into_iter()
                .map(|found| found.name)
                .collect();
            local.sort();
            local.reverse();
            console.error("Name the archive to restore. The newest local ones:");
            for name in local.iter().take(5) {
                console.line(name);
            }
            return Ok(2);
        }
    };
    let password = match std::env::var("BACKUP_RESTORE_PASSWORD")
        .ok()
        .filter(|value| !value.is_empty())
    {
        Some(password) => password,
        None => console.password("Archive passphrase").required(true).await?,
    };
    if let Err(error) = restore::check(&name, &password).await? {
        console.error(error);
        return Ok(1);
    }
    if !force
        && !console
            .confirm("Restore this archive over the live app? It replaces the database and stored files.")
            .default(false)
            .await?
    {
        console.info("Stood down. Nothing was touched.");
        return Ok(0);
    }
    let run = restore::begin(RunTrigger::Cli, &name).await?;
    let request = restore::Request {
        name,
        password,
        with_env,
    };
    match restore::restore(request, run).await? {
        restore::Outcome::Restored { snapshot, env } => {
            console.info("Restored.");
            if let Some(snapshot) = snapshot {
                console.line(format!(
                    "Pre-restore snapshot: {snapshot}. Roll back with: backups:restore {snapshot}"
                ));
            }
            if let Some(env) = env {
                console.line(env);
            }
            Ok(0)
        }
        restore::Outcome::Busy => {
            console.error("Another backup or restore is running.");
            Ok(1)
        }
        restore::Outcome::Refused(error) => {
            console.error(error);
            Ok(1)
        }
        restore::Outcome::Failed { step, error, snapshot } => {
            console.error(format!("The restore failed at {step}: {error}"));
            if let Some(snapshot) = snapshot {
                console.line(format!("Roll back with: backups:restore {snapshot}"));
            }
            Ok(1)
        }
    }
}
