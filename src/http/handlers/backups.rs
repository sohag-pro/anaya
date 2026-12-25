//! The Backups screen and its actions: back up now, the Drive link, downloads and restores.

use laravel::auth::Authenticated;
use laravel::cache;
use laravel::inertia;
use laravel::prelude::*;
use sha2::{Digest, Sha256};

use crate::backups::{self, drive};
use crate::models::User;

/// The OAuth state lives in the cache, not the session, so a page reloading in the background
/// can't save the session over it before Google calls back.
fn state_key(state: &str) -> String {
    format!("backups:oauth:{}", hex::encode(Sha256::digest(state.as_bytes())))
}

/// `GET /backups/drive/connect`: off to Google's consent screen.
pub async fn connect(Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    if !backups::config().drive_configured() {
        return Ok(Redirect::to("/backups")
            .with("error", "The Google Drive client isn't set up.")
            .into_response());
    }
    let state = laravel::str::random(40);
    cache::put(&state_key(&state), user.id, 15.minutes()).await?;
    Ok(inertia::location(drive::auth_url(&state))?.into_response())
}

#[laravel::query]
pub struct Callback {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

/// `GET /backups/drive/callback`: Google sends the browser back here.
pub async fn callback(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<Callback>,
) -> laravel::Result<Redirect> {
    let back = |kind: &str, message: &str| Ok(Redirect::to("/backups").with(kind, message.to_owned()));
    let state = query.state.unwrap_or_default();
    let valid = state.len() == 40 && state.chars().all(|c| c.is_ascii_alphanumeric());
    let owner = if valid {
        cache::pull::<u64>(&state_key(&state)).await?
    } else {
        None
    };
    if owner != Some(user.id) {
        return back(
            "error",
            "The Drive link expired or was started elsewhere. Link Drive again.",
        );
    }
    if query.error.is_some() {
        return back("error", "The Google Drive link was cancelled.");
    }
    let Some(code) = query.code.filter(|code| !code.is_empty()) else {
        return back("error", "Google Drive link failed. Try again.");
    };
    match drive::exchange(&code).await? {
        Ok(()) => back("status", "Google Drive linked. The next backup goes there too."),
        Err(message) => back("error", &message),
    }
}

/// `POST /backups/drive/unlink`.
pub async fn unlink() -> laravel::Result<Redirect> {
    drive::unlink().await?;
    Ok(Redirect::back().with("status", "Google Drive unlinked. Backups stay local only."))
}

#[derive(serde::Serialize)]
struct RunView {
    id: u64,
    kind: crate::models::RunKind,
    trigger: crate::models::RunTrigger,
    status: crate::models::RunStatus,
    /// `abandoned` or `stalled` when the row outlived its process.
    stale: Option<&'static str>,
    step: Option<String>,
    archive: Option<String>,
    #[serde(rename = "sizeBytes")]
    size_bytes: Option<i64>,
    local: Option<bool>,
    drive: Option<bool>,
    log: Vec<String>,
    error: Option<String>,
    #[serde(rename = "startedAt")]
    started_at: Option<laravel::time::Timestamp>,
    #[serde(rename = "finishedAt")]
    finished_at: Option<laravel::time::Timestamp>,
    #[serde(rename = "createdAt")]
    created_at: laravel::time::Timestamp,
}

fn view(run: crate::models::BackupRun, now: laravel::time::Timestamp) -> RunView {
    use crate::models::RunStatus;
    let age = |at: Option<laravel::time::Timestamp>| at.map_or(0, |at| now.as_second() - at.as_second());
    let stale = match run.status {
        RunStatus::Running if age(run.started_at) >= backups::run::MAX_RUN_HOURS * 3600 => Some("abandoned"),
        RunStatus::Queued if age(Some(run.created_at)) >= 15 * 60 => Some("stalled"),
        _ => None,
    };
    let log = run
        .log
        .unwrap_or_default()
        .lines()
        .rev()
        .take(12)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(str::to_owned)
        .collect();
    RunView {
        id: run.id,
        kind: run.kind,
        trigger: run.trigger,
        status: run.status,
        stale,
        step: run.step,
        archive: run.archive,
        size_bytes: run.size_bytes,
        local: run.local,
        drive: run.drive,
        log,
        error: run.error,
        started_at: run.started_at,
        finished_at: run.finished_at,
        created_at: run.created_at,
    }
}

/// `GET /backups`.
pub async fn index() -> laravel::Result<inertia::Page> {
    use crate::models::BackupRun;
    use laravel::inertia::props;
    use laravel::time::Timestamp;
    use serde_json::json;

    let config = backups::config();
    let now = Timestamp::now();
    let tz = crate::settings::timezone().await?;
    let status = drive::status().await?;
    let link = drive::link().await?;
    let local = backups::catalog::scan_local(&backups::catalog::root());
    let (drive_found, drive_error) = match backups::drive_files().await? {
        Ok(files) => (files.into_iter().map(|(found, _)| found).collect::<Vec<_>>(), None),
        Err(error) => (Vec::new(), Some(error)),
    };
    let catalog = backups::catalog::merge(&local, &drive_found, now, &tz);
    let runs: Vec<RunView> = BackupRun::query()
        .order_by(BackupRun::id.desc())
        .limit(8)
        .get()
        .await?
        .into_iter()
        .map(|run| view(run, now))
        .collect();
    let next_run = Timestamp::from_second(now.as_second() - now.as_second().rem_euclid(3600) + 3600).unwrap_or(now);
    let sum = |pick: fn(&backups::catalog::Entry) -> bool| {
        let chosen: Vec<&backups::catalog::Entry> = catalog.iter().filter(|entry| pick(entry)).collect();
        json!({ "count": chosen.len(), "bytes": chosen.iter().map(|entry| entry.size).sum::<u64>() })
    };
    let totals = json!({ "local": sum(|entry| entry.local), "drive": sum(|entry| entry.drive) });
    let (drive_key, drive_reason) = match (&status, &drive_error) {
        (drive::Status::Online, Some(error)) => ("offline", Some(error.clone())),
        (drive::Status::Offline(reason), _) => ("offline", Some(reason.clone())),
        (other, _) => (other.key(), None),
    };
    Ok(inertia::render(
        "Backups/Index",
        props! {
            armed => config.armed(),
            drive => json!({
                "status": drive_key,
                "reason": drive_reason,
                "linkedAt": link.as_ref().map(|link| link.linked_at),
                "folder": config.drive_folder,
            }),
            catalog => catalog,
            runs => runs,
            nextRun => config.armed().then_some(next_run),
            lastOffsite => backups::last_offsite().await?,
            totals => totals,
        },
    ))
}

/// Whether a backup or restore is under way, after closing out dead rows.
async fn busy() -> laravel::Result<bool> {
    use crate::models::{BackupRun, RunStatus};
    backups::expire_stale().await?;
    Ok(BackupRun::query()
        .filter(BackupRun::status.is_in([RunStatus::Running, RunStatus::Queued]))
        .count()
        .await?
        > 0)
}

/// `POST /backups/run`: back up now, in the background.
pub async fn run_now() -> laravel::Result<Redirect> {
    use crate::models::{RunKind, RunStatus, RunTrigger};
    use laravel::model::create;

    if !backups::config().armed() {
        return Ok(Redirect::back().with("error", "Backups are off. Set BACKUP_ARCHIVE_PASSWORD on the server."));
    }
    if busy().await? {
        return Ok(Redirect::back().with("error", "A backup or restore is already running."));
    }
    let row = create!(crate::models::BackupRun {
        kind: RunKind::Backup,
        trigger: RunTrigger::Panel,
        status: RunStatus::Queued,
    })
    .await?;
    laravel::task::background(async move { backups::run::backup(RunTrigger::Panel, Some(row)).await.map(|_| ()) })?;
    Ok(Redirect::back().with("status", "Backup started."))
}

#[laravel::input]
#[validate(authenticated)]
pub struct RestoreForm {
    #[validate(required)]
    name: String,
    #[validate(required)]
    password: String,
    with_env: Option<bool>,
}

/// `POST /backups/restore`. The passphrase is checked here, so a wrong one fails on the form, and
/// it lives only in memory until the restore is done.
pub async fn restore(Valid(form): Valid<RestoreForm>) -> laravel::Result<Response> {
    use crate::models::RunTrigger;
    use backups::restore;

    if !backups::config().armed() {
        return Ok(Redirect::back()
            .with("error", "Backups are off. Set BACKUP_ARCHIVE_PASSWORD on the server.")
            .into_response());
    }
    if busy().await? {
        return Ok(Redirect::back()
            .with("error", "A backup or restore is already running.")
            .into_response());
    }
    if let Err(message) = restore::check(&form.name, &form.password).await? {
        return Err(laravel::validation::InvalidInput::new()
            .with("password", message)
            .into());
    }
    let row = restore::begin(RunTrigger::Panel, &form.name).await?;
    let request = restore::Request {
        name: form.name,
        password: form.password,
        with_env: form.with_env.unwrap_or(false),
    };
    laravel::task::background(async move { restore::restore(request, row).await.map(|_| ()) })?;
    Ok(Redirect::back()
        .with("status", "Restore started. Anaya shows a holding page until it's done.")
        .into_response())
}

#[laravel::query]
pub struct DownloadQuery {
    name: String,
}

/// `GET /backups/download?name=`: the local copy, or the Drive copy when that's the only one.
pub async fn download(Query(query): Query<DownloadQuery>) -> laravel::Result<Response> {
    use laravel::http::File;

    let name = query.name;
    if !backups::catalog::valid_name(&name) {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }
    let base = name.rsplit('/').next().unwrap_or(&name).to_owned();
    let local = backups::catalog::root().join(&name);
    if local.is_file() {
        return Ok(File::download(local).name(base).into_response());
    }
    let Ok(files) = backups::drive_files().await? else {
        return Ok((StatusCode::SERVICE_UNAVAILABLE, "Google Drive is unavailable.").into_response());
    };
    let Some((_, id)) = files.into_iter().find(|(found, _)| found.name == name) else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };
    let temp = laravel::config()
        .app
        .storage_path(format!("app/backup-temp/download-{}.zip", laravel::str::random(12)));
    std::fs::create_dir_all(temp.parent().expect("a folder"))?;
    if let Err(error) = drive::download(&id, &temp).await? {
        return Ok((StatusCode::SERVICE_UNAVAILABLE, error).into_response());
    }
    // The hourly health check removes downloads older than an hour.
    Ok(File::download(temp).name(base).into_response())
}
