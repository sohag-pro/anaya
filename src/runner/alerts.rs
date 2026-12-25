//! Push alerts for the Runner, mirrored to WhatsApp by [`push::notify`]. The `runner.alerts`
//! setting turns them off.

use crate::models::{Repository, RunnerEnvironment};
use crate::push::{self, Notification};

pub const SCREEN: &str = "/settings/runner";

async fn send(notification: Notification) -> bool {
    if !crate::settings::get_bool("runner.alerts").await.unwrap_or(true) {
        return false;
    }
    let Ok(Some(owner)) = crate::internet::alerts::owner().await else {
        return false;
    };
    push::notify(owner.id, &notification).await > 0
}

async fn repository_name(env: &RunnerEnvironment) -> String {
    match Repository::find(env.repository_id).await {
        Ok(Some(repository)) => repository.full_name(),
        _ => env.repo_key.clone(),
    }
}

pub async fn environment_failed(env: &RunnerEnvironment, message: &str) -> bool {
    let name = repository_name(env).await;
    send(
        Notification::new(
            "Build environment failed",
            format!("{name}: {}", super::ssh::clip(message, 300)),
            format!("/repositories/{}", env.repository_id),
        )
        .tag("runner-env", env.id),
    )
    .await
}

pub async fn runner_down(minutes: i64) -> bool {
    send(
        Notification::new(
            "Runner is down",
            format!(
                "The runner host hasn't answered for {minutes} minutes. Builds and commands wait until it is back."
            ),
            SCREEN,
        )
        .tag("runner", "down")
        .urgent(),
    )
    .await
}

pub async fn runner_back() -> bool {
    send(Notification::new("Runner is back online", "The runner host answers again.", SCREEN).tag("runner", "down"))
        .await
}

pub async fn disk_full(pct: u64) -> bool {
    send(
        Notification::new(
            "Runner disk is filling up",
            format!("The runner's workspace disk is {pct}% full."),
            SCREEN,
        )
        .tag("runner", "disk"),
    )
    .await
}
