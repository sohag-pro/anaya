//! Settings → GitHub: who `gh` is signed in as, the token's scopes and the rate limit.

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::config::github::Github;
use crate::github;

/// Settings → GitHub: who `gh` is signed in as, the token's scopes and the rate limit, from the
/// last probe. Never waits on `gh`; a stale probe is refreshed in the background.
pub async fn settings() -> laravel::Result<Page> {
    let status = github::status().await;
    github::refresh_if_stale().await?;
    let config = laravel::config();
    let config = config.section::<Github>();
    Ok(inertia::render(
        "Settings/Github",
        props! {
            probe => status,
            required => github::REQUIRED_SCOPES,
            cliPath => config.cli_path.clone(),
            tokenSet => config.token().is_some(),
        },
    ))
}

/// `POST /settings/github/check`: probes `gh` again.
pub async fn check() -> laravel::Result<Redirect> {
    let message = match github::ProbeGithub.dispatch().await? {
        Some(_) => "Checking gh. This page updates in a moment.",
        None => "A check is already running.",
    };
    Ok(Redirect::back().with("status", message))
}
