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
