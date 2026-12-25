mod support;

use std::path::PathBuf;

use app::backups::{archive, run};
use app::models::{BackupRun, RunStatus, RunTrigger};
use laravel::http::client;
use laravel::process::{self, Invocation};
use laravel::testing::prelude::*;
use serde_json::json;
use support::*;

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

fn with_drive() -> Application {
    app::testing::configure()
        .with_env("BACKUP_ARCHIVE_PASSWORD", PASSWORD)
        .with_env("BACKUP_GDRIVE_CLIENT_ID", "client-id.apps.example.test")
        .with_env("BACKUP_GDRIVE_CLIENT_SECRET", "client-secret")
        .with_env("APP_BASE_PATH", fresh_base().to_string_lossy().as_ref())
        .create()
}

async fn link_drive() -> laravel::Result<()> {
    use laravel::model::create;
    let token = laravel::crypt::encrypt_string("refresh-token")?;
    create!(app::models::BackupDrive {
        refresh_token: token,
        linked_at: laravel::time::Timestamp::now()
    })
    .await?;
    Ok(())
}

fn google(upload: client::FakeResponse) -> client::HttpFake {
    client::fake()
        .with(
            "oauth2.googleapis.com/token",
            client::response().json(json!({ "access_token": "access" })),
        )
        .with(
            "www.googleapis.com/drive/v3/files*",
            client::response().json(json!({ "files": [{ "id": "folder-1", "name": "Anaya Backups" }] })),
        )
        .with(
            "www.googleapis.com/upload/drive/v3/files*",
            client::response()
                .json(json!({}))
                .header("location", "https://upload.example.test/session/1"),
        )
        .with("upload.example.test/*", upload)
}

#[laravel::test(app = with_drive)]
async fn a_linked_drive_gets_each_archive(_app: Application) -> laravel::Result<()> {
    link_drive().await?;
    let _processes = fake_dump();
    let http = google(client::response().json(json!({ "id": "file-1" })));
    let outcome = run::backup(RunTrigger::Schedule, None).await?;
    let row = BackupRun::query().first().await?.unwrap();
    assert_eq!(outcome, run::Outcome::Finished(RunStatus::Ok), "{:?}", row.error);
    assert_eq!(row.drive, Some(true));
    http.assert_sent(|request| {
        request.url().contains("uploadType=resumable")
            && String::from_utf8_lossy(request.body()).contains(row.archive.as_deref().unwrap())
            && String::from_utf8_lossy(request.body()).contains("folder-1")
    });
    http.assert_sent(|request| request.url().starts_with("https://upload.example.test/session/1"));
    Ok(())
}

#[laravel::test(app = with_drive)]
async fn a_failed_drive_upload_keeps_the_local_copy_and_reads_partial(_app: Application) -> laravel::Result<()> {
    link_drive().await?;
    let _processes = fake_dump();
    let _http = google(
        client::response()
            .status(503)
            .json(json!({ "error": { "message": "Backend Error" } })),
    );
    let outcome = run::backup(RunTrigger::Schedule, None).await?;
    assert_eq!(outcome, run::Outcome::Finished(RunStatus::Partial));
    let row = BackupRun::query().first().await?.unwrap();
    assert_eq!(row.local, Some(true));
    assert_eq!(row.drive, Some(false));
    assert!(row.error.unwrap().contains("Backend Error"));
    // Two retries after the first attempt.
    assert!(row.log.unwrap().contains("drive retry 2"));
    Ok(())
}

#[laravel::test(app = with_drive)]
async fn linking_drive_round_trips_the_oauth_state(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let response = app
        .get("/backups/drive/connect")
        .acting_as(&user)
        .with_session(passed_session())
        .await;
    let location = response
        .headers()
        .get("location")
        .or_else(|| response.headers().get("x-inertia-location"))
        .and_then(|value| value.to_str().ok())
        .expect("a redirect to Google")
        .to_owned();
    assert!(location.starts_with("https://accounts.google.com/o/oauth2/v2/auth"));
    assert!(location.contains("drive.file"));
    let state = url::Url::parse(&location)
        .unwrap()
        .query_pairs()
        .find(|(key, _)| key == "state")
        .map(|(_, value)| value.into_owned())
        .unwrap();

    let _http = client::fake().with(
        "oauth2.googleapis.com/token",
        client::response().json(json!({ "refresh_token": "r1" })),
    );
    app.get(format!("/backups/drive/callback?code=abc&state={state}"))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect_to("/backups");
    let link = app::models::BackupDrive::query().first().await?.expect("a stored link");
    assert_ne!(link.refresh_token, "r1");
    assert_eq!(laravel::crypt::decrypt_string(&link.refresh_token)?, "r1");

    // The state works once.
    app.get(format!("/backups/drive/callback?code=abc&state={state}"))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect_to("/backups")
        .assert_session_has(
            "error",
            "The Drive link expired or was started elsewhere. Link Drive again.",
        );
    Ok(())
}
