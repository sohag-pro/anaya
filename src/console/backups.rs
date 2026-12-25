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
