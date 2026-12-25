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

/// pg_dump writes a dump; psql and migrate succeed without touching anything.
fn fake_tools() -> process::ProcessFake {
    process::fake().with("*", |invocation: &Invocation| {
        if invocation.command().starts_with("pg_dump")
            && let Some(file) = invocation
                .command()
                .split_whitespace()
                .find_map(|arg| arg.trim_matches('\'').strip_prefix("--file="))
        {
            std::fs::write(file, "-- fake dump\n").unwrap();
        }
        process::result()
    })
}

async fn one_backup() -> laravel::Result<String> {
    run::backup(RunTrigger::Cli, None).await?;
    Ok(BackupRun::query().first().await?.unwrap().archive.unwrap())
}

#[laravel::test(app = armed)]
async fn a_restore_snapshots_first_then_imports_files_and_env(_app: Application) -> laravel::Result<()> {
    use app::backups::restore;
    let processes = fake_tools();
    let name = one_backup().await?;
    let base = laravel::config().app.base_path.clone();
    std::fs::write(base.join("storage/app/notes/hello.txt"), "changed since").unwrap();
    std::fs::write(base.join("storage/app/new.txt"), "made later").unwrap();
    std::fs::write(
        base.join(".env"),
        "APP_NAME=Changed\nDATABASE_URL=postgres://this-host\n",
    )
    .unwrap();

    let row = restore::begin(RunTrigger::Cli, &name).await?;
    let request = restore::Request {
        name: name.clone(),
        password: PASSWORD.into(),
        with_env: true,
    };
    let outcome = restore::restore(request, row).await?;
    let restore::Outcome::Restored {
        snapshot: Some(snapshot),
        ..
    } = outcome
    else {
        panic!("expected a restore, got {outcome:?}");
    };
    assert!(snapshot.starts_with("pre-restore/"));
    assert!(app::backups::catalog::root().join(&snapshot).is_file());
    assert_eq!(
        std::fs::read_to_string(base.join("storage/app/notes/hello.txt")).unwrap(),
        "hello"
    );
    assert!(!base.join("storage/app/new.txt").exists());
    let env = std::fs::read_to_string(base.join(".env")).unwrap();
    assert!(env.contains("APP_NAME=Anaya"));
    assert!(env.contains("DATABASE_URL=postgres://this-host"));
    processes.assert_ran_where(|invocation| invocation.command().contains("DROP SCHEMA public CASCADE"));
    processes.assert_ran_where(|invocation| invocation.command().contains("migrate --force"));
    assert!(!restore::restoring());
    let latest = BackupRun::query()
        .order_by(BackupRun::id.desc())
        .first()
        .await?
        .unwrap();
    assert_eq!(latest.status, RunStatus::Ok);
    Ok(())
}

#[laravel::test(app = armed)]
async fn a_wrong_passphrase_touches_nothing(_app: Application) -> laravel::Result<()> {
    use app::backups::restore;
    let processes = fake_tools();
    let name = one_backup().await?;
    assert_eq!(
        restore::check(&name, "wrong").await?,
        Err("Wrong passphrase: the archive did not decrypt.".to_owned())
    );
    let row = restore::begin(RunTrigger::Cli, &name).await?;
    let request = restore::Request {
        name,
        password: "wrong".into(),
        with_env: false,
    };
    let outcome = restore::restore(request, row).await?;
    assert!(matches!(outcome, restore::Outcome::Refused(_)));
    processes.assert_not_ran("psql *");
    assert_eq!(
        app::backups::catalog::scan_local(&app::backups::catalog::root()).len(),
        1
    );
    Ok(())
}

#[laravel::test(app = armed)]
async fn the_app_holds_requests_while_restoring(app: Application) -> laravel::Result<()> {
    let gate = app::backups::restore::gate_path();
    std::fs::create_dir_all(gate.parent().unwrap()).unwrap();
    std::fs::write(&gate, "now").unwrap();
    app.get("/login")
        .await
        .assert_status(503)
        .assert_see("restoring a backup");
    std::fs::remove_file(&gate).unwrap();
    // This test's app directory has no views, so the page itself errors; it just isn't held.
    let status = app.get("/login").await.status();
    assert_ne!(status, 503);
    Ok(())
}

#[laravel::test]
async fn the_backups_screen_lists_archives_and_runs(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    app.get("/backups")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Backups/Index")
        .equals("armed", false)
        .equals("drive.status", "unconfigured")
        .equals("badges.backups", 0);
    Ok(())
}

#[laravel::test(app = armed)]
async fn a_restore_with_the_wrong_passphrase_fails_on_the_form(app: Application) -> laravel::Result<()> {
    let _processes = fake_tools();
    let name = one_backup().await?;
    let user = enrolled_operator().await?;
    app.post("/backups/restore")
        .acting_as(&user)
        .with_session(passed_session())
        .header("referer", "/backups")
        .form([("name", name.as_str()), ("password", "wrong")])
        .await
        .assert_redirect_back_with_errors(&["password"]);
    assert_eq!(BackupRun::query().count().await?, 1);
    Ok(())
}
