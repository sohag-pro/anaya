//! The Google Drive copy. Anaya asks only for the `drive.file` scope, so it sees nothing but the
//! files it created itself.

use crate::models::BackupDrive;

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    /// No OAuth client in the environment.
    Unconfigured,
    /// A client, but no Google account linked.
    Unlinked,
    /// Linked, but Google refused the last attempt.
    Offline(String),
    Online,
}

impl Status {
    pub fn key(&self) -> &'static str {
        match self {
            Self::Unconfigured => "unconfigured",
            Self::Unlinked => "unlinked",
            Self::Offline(_) => "offline",
            Self::Online => "online",
        }
    }

    /// Linked at all, so a missing Drive copy counts against the run.
    pub fn linked(&self) -> bool {
        matches!(self, Self::Offline(_) | Self::Online)
    }
}

pub async fn link() -> laravel::Result<Option<BackupDrive>> {
    BackupDrive::query().first().await
}

pub async fn status() -> laravel::Result<Status> {
    if !super::config().drive_configured() {
        return Ok(Status::Unconfigured);
    }
    Ok(match link().await? {
        None => Status::Unlinked,
        Some(link) => match link.offline_reason {
            Some(reason) => Status::Offline(reason),
            None => Status::Online,
        },
    })
}

use std::path::Path;

use laravel::http::client;
use laravel::model::{create, update};
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

use super::catalog::Found;
use crate::models::BackupRun;

pub const SCOPE: &str = "https://www.googleapis.com/auth/drive.file";
const AUTH: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN: &str = "https://oauth2.googleapis.com/token";
const FILES: &str = "https://www.googleapis.com/drive/v3/files";
const UPLOAD: &str = "https://www.googleapis.com/upload/drive/v3/files";
const FOLDER: &str = "application/vnd.google-apps.folder";

pub fn redirect_uri() -> String {
    format!(
        "{}/backups/drive/callback",
        laravel::config().app.url.trim_end_matches('/')
    )
}

/// The consent screen URL. `state` ties the callback to this browser's request.
pub fn auth_url(state: &str) -> String {
    let config = super::config();
    let mut url = url::Url::parse(AUTH).expect("static URL");
    url.query_pairs_mut()
        .append_pair("client_id", config.drive_client_id.as_deref().unwrap_or_default())
        .append_pair("redirect_uri", &redirect_uri())
        .append_pair("response_type", "code")
        .append_pair("scope", SCOPE)
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent")
        .append_pair("include_granted_scopes", "true")
        .append_pair("state", state);
    url.into()
}

/// Trades the callback's code for a refresh token and stores it encrypted.
pub async fn exchange(code: &str) -> laravel::Result<Result<(), String>> {
    let config = super::config();
    let response = client::post(TOKEN)
        .form([
            ("code", code),
            ("client_id", config.drive_client_id.as_deref().unwrap_or_default()),
            (
                "client_secret",
                config.drive_client_secret.as_deref().unwrap_or_default(),
            ),
            ("redirect_uri", redirect_uri().as_str()),
            ("grant_type", "authorization_code"),
        ])
        .timeout(15.seconds())
        .await?;
    if response.failed() {
        return Ok(Err("Google Drive link failed. Try again.".into()));
    }
    let body: Value = response.json().unwrap_or_default();
    let Some(refresh) = body["refresh_token"].as_str().filter(|token| !token.is_empty()) else {
        return Ok(Err(
            "Google returned no refresh token. Remove Anaya from your Google account's \
                       third-party access, then link again."
                .into(),
        ));
    };
    let token = laravel::crypt::encrypt_string(refresh)?;
    BackupDrive::query().delete().await?;
    create!(BackupDrive {
        refresh_token: token,
        linked_at: Timestamp::now()
    })
    .await?;
    Ok(Ok(()))
}

pub async fn unlink() -> laravel::Result<()> {
    BackupDrive::query().delete().await?;
    Ok(())
}

async fn mark_offline(reason: &str) -> laravel::Result<()> {
    if let Some(mut link) = link().await? {
        update!(link {
            offline_reason: Some(reason.to_owned())
        })
        .await?;
    }
    Ok(())
}

/// A fresh access token. `Err` carries the reason Drive is unusable right now.
async fn access_token() -> laravel::Result<Result<String, String>> {
    let config = super::config();
    let Some(link) = link().await? else {
        return Ok(Err("No Google account linked.".into()));
    };
    let Ok(refresh) = laravel::crypt::decrypt_string(&link.refresh_token) else {
        return Ok(Err(
            "The stored Drive link doesn't decrypt. Was APP_KEY changed? Link Drive again.".into(),
        ));
    };
    let response = client::post(TOKEN)
        .form([
            ("refresh_token", refresh.as_str()),
            ("client_id", config.drive_client_id.as_deref().unwrap_or_default()),
            (
                "client_secret",
                config.drive_client_secret.as_deref().unwrap_or_default(),
            ),
            ("grant_type", "refresh_token"),
        ])
        .timeout(15.seconds())
        .await;
    let response = match response {
        Ok(response) => response,
        Err(error) => return Ok(Err(format!("Google didn't answer: {error}"))),
    };
    let body: Value = response.json().unwrap_or_default();
    if response.failed() {
        let error = body["error"].as_str().unwrap_or("unknown").to_owned();
        if error == "invalid_grant" {
            mark_offline("Google revoked the link (invalid_grant). Link Drive again.").await?;
        }
        return Ok(Err(format!("Google Drive refused the stored link ({error}).")));
    }
    if link.offline_reason.is_some() {
        let mut link = link;
        update!(link {
            offline_reason: None::<String>
        })
        .await?;
    }
    Ok(body["access_token"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "Google sent no access token.".into()))
}

/// Drive's own error message, or the status.
fn failure(response: &client::Response) -> String {
    let body: Value = response.json().unwrap_or_default();
    body["error"]["message"]
        .as_str()
        .map_or_else(|| format!("Drive answered {}", response.status()), str::to_owned)
}

fn quote(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\'', "\\'")
}

async fn find_folder(token: &str, name: &str, parent: &str) -> laravel::Result<Result<Option<String>, String>> {
    let q = format!(
        "name = '{}' and mimeType = '{FOLDER}' and trashed = false and '{}' in parents",
        quote(name),
        quote(parent)
    );
    let response = client::get(FILES)
        .token(token)
        .query([("q", q.as_str()), ("fields", "files(id,name)"), ("spaces", "drive")])
        .timeout(20.seconds())
        .await?;
    if response.failed() {
        return Ok(Err(failure(&response)));
    }
    let body: Value = response.json().unwrap_or_default();
    Ok(Ok(body["files"][0]["id"].as_str().map(str::to_owned)))
}

async fn ensure_folder(token: &str, name: &str, parent: &str) -> laravel::Result<Result<String, String>> {
    match find_folder(token, name, parent).await? {
        Err(error) => return Ok(Err(error)),
        Ok(Some(id)) => return Ok(Ok(id)),
        Ok(None) => {}
    }
    let response = client::post(FILES)
        .token(token)
        .query([("fields", "id")])
        .json(json!({ "name": name, "mimeType": FOLDER, "parents": [parent] }))
        .timeout(20.seconds())
        .await?;
    if response.failed() {
        return Ok(Err(failure(&response)));
    }
    let body: Value = response.json().unwrap_or_default();
    Ok(body["id"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "Drive made no folder.".into()))
}

/// The access token and the folder for a catalog name ("x.zip" or "pre-restore/x.zip").
async fn folder_for(name: &str) -> laravel::Result<Result<(String, String), String>> {
    let token = match access_token().await? {
        Ok(token) => token,
        Err(error) => return Ok(Err(error)),
    };
    let root = match ensure_folder(&token, &super::config().drive_folder, "root").await? {
        Ok(root) => root,
        Err(error) => return Ok(Err(error)),
    };
    if name.starts_with("pre-restore/") {
        return Ok(ensure_folder(&token, super::catalog::PRE_RESTORE, &root)
            .await?
            .map(|id| (token, id)));
    }
    Ok(Ok((token, root)))
}

fn base_name(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

/// One resumable upload of a local archive.
pub async fn upload(name: &str) -> laravel::Result<Result<(), String>> {
    let path = super::catalog::root().join(name);
    let (token, folder) = match folder_for(name).await? {
        Ok(found) => found,
        Err(error) => return Ok(Err(error)),
    };
    let size = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
    let start = client::post(UPLOAD)
        .token(&token)
        .query([("uploadType", "resumable")])
        .header("x-upload-content-type", "application/zip")
        .header("x-upload-content-length", size.to_string())
        .json(json!({ "name": base_name(name), "parents": [folder] }))
        .timeout(30.seconds())
        .await?;
    if start.failed() {
        return Ok(Err(failure(&start)));
    }
    let Some(session) = start.header("location").map(str::to_owned) else {
        return Ok(Err("Drive gave no upload session.".into()));
    };
    let sent = client::put(&session)
        .body_file(path, "application/zip")
        .timeout(30.minutes())
        .await;
    match sent {
        Ok(response) if response.successful() => Ok(Ok(())),
        Ok(response) => Ok(Err(failure(&response))),
        Err(error) => Ok(Err(error.to_string())),
    }
}

/// Uploads with the retry ladder, noting each attempt in the run's log.
pub async fn upload_with_retries(
    run: &mut BackupRun,
    name: &str,
    delays: &[u64],
) -> laravel::Result<Result<(), String>> {
    let mut last = match upload(name).await? {
        Ok(()) => return Ok(Ok(())),
        Err(error) => error,
    };
    for (attempt, delay) in delays.iter().enumerate() {
        super::run::note(run, &format!("drive upload failed: {last}; retrying in {delay} s")).await?;
        tokio::time::sleep(std::time::Duration::from_secs(*delay)).await;
        super::run::step(run, &format!("drive retry {}", attempt + 1)).await?;
        match upload(name).await? {
            Ok(()) => return Ok(Ok(())),
            Err(error) => last = error,
        }
    }
    Ok(Err(last))
}

async fn list_folder(token: &str, folder: &str, prefix: &str) -> laravel::Result<Result<Vec<(Found, String)>, String>> {
    let q = format!(
        "'{}' in parents and trashed = false and mimeType != '{FOLDER}'",
        quote(folder)
    );
    let response = client::get(FILES)
        .token(token)
        .query([
            ("q", q.as_str()),
            ("fields", "files(id,name,size,modifiedTime)"),
            ("pageSize", "1000"),
        ])
        .timeout(20.seconds())
        .await?;
    if response.failed() {
        return Ok(Err(failure(&response)));
    }
    let body: Value = response.json().unwrap_or_default();
    let files = body["files"].as_array().cloned().unwrap_or_default();
    Ok(Ok(files
        .iter()
        .filter_map(|file| {
            let name = format!("{prefix}{}", file["name"].as_str()?);
            super::catalog::valid_name(&name).then(|| {
                let found = Found {
                    name,
                    size: file["size"].as_str().and_then(|size| size.parse().ok()).unwrap_or(0),
                    modified: file["modifiedTime"].as_str().and_then(|at| at.parse().ok()),
                };
                (found, file["id"].as_str().unwrap_or_default().to_owned())
            })
        })
        .collect()))
}

/// Every archive on Drive with its file id. A missing folder is an empty list.
pub async fn list() -> laravel::Result<Result<Vec<(Found, String)>, String>> {
    let token = match access_token().await? {
        Ok(token) => token,
        Err(error) => return Ok(Err(error)),
    };
    let config = super::config();
    let root = match find_folder(&token, &config.drive_folder, "root").await? {
        Ok(Some(root)) => root,
        Ok(None) => return Ok(Ok(Vec::new())),
        Err(error) => return Ok(Err(error)),
    };
    let mut files = match list_folder(&token, &root, "").await? {
        Ok(files) => files,
        Err(error) => return Ok(Err(error)),
    };
    if let Ok(Some(pre)) = find_folder(&token, super::catalog::PRE_RESTORE, &root).await?
        && let Ok(more) = list_folder(&token, &pre, "pre-restore/").await?
    {
        files.extend(more);
    }
    Ok(Ok(files))
}

pub async fn delete(id: &str) -> laravel::Result<Result<(), String>> {
    let token = match access_token().await? {
        Ok(token) => token,
        Err(error) => return Ok(Err(error)),
    };
    let response = client::delete(format!("{FILES}/{id}"))
        .token(&token)
        .timeout(20.seconds())
        .await?;
    Ok(if response.successful() || response.status() == 404 {
        Ok(())
    } else {
        Err(failure(&response))
    })
}

/// Downloads a Drive archive to `dest`, streaming it to disk.
pub async fn download(id: &str, dest: &Path) -> laravel::Result<Result<(), String>> {
    use laravel::stream::TryStreamExt;
    use tokio::io::AsyncWriteExt;

    let token = match access_token().await? {
        Ok(token) => token,
        Err(error) => return Ok(Err(error)),
    };
    let response = client::get(format!("{FILES}/{id}"))
        .token(&token)
        .query([("alt", "media")])
        .timeout(5.minutes())
        .stream()
        .await?;
    if response.failed() {
        return Ok(Err(format!("Drive answered {}", response.status())));
    }
    let mut file = tokio::fs::File::create(dest).await?;
    let mut chunks = response.chunks();
    while let Some(chunk) = chunks.try_next().await? {
        file.write_all(&chunk).await?;
    }
    file.flush().await?;
    Ok(Ok(()))
}
