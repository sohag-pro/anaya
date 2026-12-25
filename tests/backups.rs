mod support;

use std::path::PathBuf;

use app::backups::{archive, run};
use app::models::{BackupRun, RunStatus, RunTrigger};
use laravel::process::{self, Invocation};
use laravel::testing::prelude::*;

const PASSWORD: &str = "test archive passphrase";

/// A fresh app directory per test, so parallel runs never share files.
fn fresh_base() -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("anaya-backups-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("storage/app/notes")).unwrap();
    std::fs::write(dir.join("storage/app/notes/hello.txt"), "hello").unwrap();
    std::fs::write(dir.join(".env"), "APP_NAME=Anaya\n").unwrap();
    dir
}

fn armed() -> Application {
    app::testing::configure()
        .with_env("BACKUP_ARCHIVE_PASSWORD", PASSWORD)
        .with_env("APP_BASE_PATH", fresh_base().to_string_lossy().as_ref())
        .create()
}

/// A pg_dump stand-in that writes a small dump where `--file` points.
fn fake_dump() -> process::ProcessFake {
    process::fake().with("pg_dump *", |invocation: &Invocation| {
        let file = invocation
            .command()
            .split_whitespace()
            .find_map(|arg| arg.trim_matches('\'').strip_prefix("--file="))
            .map(str::to_owned);
        if let Some(file) = file {
            std::fs::write(file, "-- fake dump\n").unwrap();
        }
        process::result()
    })
}

#[laravel::test]
async fn an_unarmed_backup_stands_down_without_a_row(_app: Application) -> laravel::Result<()> {
    assert_eq!(run::backup(RunTrigger::Schedule, None).await?, run::Outcome::NotArmed);
    assert_eq!(BackupRun::query().count().await?, 0);
    Ok(())
}

#[laravel::test(app = armed)]
async fn a_backup_seals_the_dump_files_and_env(_app: Application) -> laravel::Result<()> {
    let processes = fake_dump();
    let outcome = run::backup(RunTrigger::Cli, None).await?;
    let row = BackupRun::query().first().await?.unwrap();
    assert_eq!(outcome, run::Outcome::Finished(RunStatus::Ok), "{:?}", row.error);
    processes.assert_ran_where(|invocation: &Invocation| invocation.command().starts_with("pg_dump"));
    let row = BackupRun::query().first().await?.unwrap();
    assert_eq!(row.local, Some(true));
    let name = row.archive.clone().unwrap();
    let path = app::backups::catalog::root().join(&name);
    let manifest = archive::open(&path, PASSWORD).unwrap();
    assert_eq!(manifest["format"], 1);
    assert_eq!(manifest["db_driver"], "postgres");
    let out = laravel::config().app.base_path.join("extract");
    let _ = std::fs::remove_dir_all(&out);
    let names = archive::extract(&path, PASSWORD, &out).unwrap();
    assert!(names.contains(&".env".to_owned()));
    assert!(names.contains(&"storage/app/notes/hello.txt".to_owned()));
    assert!(names.iter().any(|name| name.starts_with("db-dumps/postgres-")));
    // The archives folder never archives itself.
    assert!(!names.iter().any(|name| name.contains("storage/app/backups")));
    assert!(row.log.unwrap().contains("dump"));
    Ok(())
}

#[laravel::test(app = armed)]
async fn a_failed_dump_fails_the_run_and_writes_nothing(_app: Application) -> laravel::Result<()> {
    let _processes = process::fake().with(
        "pg_dump *",
        process::result().error_output("connection refused").exit_code(1),
    );
    let outcome = run::backup(RunTrigger::Cli, None).await?;
    assert_eq!(outcome, run::Outcome::Finished(RunStatus::Failed));
    let row = BackupRun::query().first().await?.unwrap();
    assert!(row.error.unwrap().contains("connection refused"));
    assert_eq!(row.archive, None);
    Ok(())
}
