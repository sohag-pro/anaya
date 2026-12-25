//! The two Claude logins and their outages. `agents` is the subscription token that CLI calls fall
//! back to; `limits` is the probe's own login. One auth-shaped failure on the agents token only
//! queues a tiny check call: the owner hears about an outage once that check confirms it, and
//! about the recovery at most once every ten minutes.

use laravel::cache;
use laravel::queue::{Queueable, job};
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::state;
use crate::config::claude::Claude;

const RESTORED_COOLDOWN_MINUTES: i64 = 10;
const CHECK_DEDUPE_SECONDS: i64 = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Login {
    Agents,
    Limits,
}

impl Login {
    pub const ALL: [Login; 2] = [Login::Agents, Login::Limits];

    pub fn key(self) -> &'static str {
        match self {
            Self::Agents => "agents",
            Self::Limits => "limits",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|login| login.key() == key)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Agents => "Subscription token",
            Self::Limits => "Plan limits login",
        }
    }

    pub fn impact(self) -> &'static str {
        match self {
            Self::Agents => "Claude calls on the subscription fail until the token is renewed.",
            Self::Limits => "The plan limits stay on their last good reading.",
        }
    }
}

/// A login that is down, since when, and what said so.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Outage {
    pub since: Timestamp,
    pub detail: String,
}

fn now() -> Timestamp {
    laravel::now().timestamp()
}

pub async fn outage(login: Login) -> laravel::Result<Option<Outage>> {
    state::get(&state::login_key(login.key())).await
}

/// Whether any login is down, for the Overview.
pub async fn any_down() -> laravel::Result<bool> {
    for login in Login::ALL {
        if outage(login).await?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn alert(login: Login, title: String, body: String) {
    if !crate::settings::get_bool("claude.alerts").await.unwrap_or(true) {
        return;
    }
    let Ok(Some(owner)) = crate::internet::alerts::owner().await else {
        return;
    };
    let notification = crate::push::Notification::new(title, body, "/settings/claude").tag("claude-login", login.key());
    crate::push::notify(owner.id, &notification).await;
}

/// Marks a login down. Only the first report of an outage tells the owner.
pub async fn logged_out(login: Login, detail: &str) -> laravel::Result<()> {
    let key = state::login_key(login.key());
    if outage(login).await?.is_some() {
        return Ok(());
    }
    let detail: String = detail.trim().chars().take(200).collect();
    state::put(&key, &Outage { since: now(), detail }).await?;
    alert(
        login,
        format!("Claude is signed out: {}", login.label().to_lowercase()),
        format!("{} Open Settings, Claude for the fix.", login.impact()),
    )
    .await;
    Ok(())
}

/// Marks a login working again.
pub async fn logged_in(login: Login) -> laravel::Result<()> {
    if outage(login).await?.is_none() {
        return Ok(());
    }
    state::forget(&state::login_key(login.key())).await?;
    let cooldown = format!("claude.login.{}.restored", login.key());
    if cache::add(&cooldown, true, RESTORED_COOLDOWN_MINUTES.minutes()).await? {
        alert(
            login,
            format!("Claude is signed in again: {}", login.label().to_lowercase()),
            "Claude calls work again.".into(),
        )
        .await;
    }
    Ok(())
}

/// A subscription call failed the way a lost login fails: check before telling anyone.
pub async fn suspect_agents() -> laravel::Result<()> {
    if cache::add("claude.login.agents.check", true, CHECK_DEDUPE_SECONDS.seconds()).await? {
        CheckAgentsLogin {}.dispatch().await?;
    }
    Ok(())
}

/// One tiny tool-less call on the subscription. Only its answer marks the login down or up.
#[derive(Queueable)]
pub struct CheckAgentsLogin {}

#[job(tries = 1, timeout = 150.seconds())]
impl CheckAgentsLogin {
    async fn handle(self) -> laravel::Result<()> {
        check_agents().await
    }
}

pub async fn check_agents() -> laravel::Result<()> {
    let result = super::call(super::Purpose::LoginCheck)
        .model(super::Model::Haiku)
        .prompt("Reply with OK.")
        .route(super::Route::Subscription)
        .timeout(60)
        .send()
        .await;
    match result {
        Ok(_) => logged_in(Login::Agents).await,
        Err(super::ClaudeError::LoggedOut(detail)) => logged_out(Login::Agents, &detail).await,
        Err(_) => Ok(()),
    }
}

/// Checks a login again on request, at most once a minute per login.
pub async fn recheck(login: Login) -> laravel::Result<Result<(), String>> {
    let key = format!("claude.login.{}.recheck", login.key());
    if !cache::add(&key, true, 1.minutes()).await? {
        return Ok(Err("Checked less than a minute ago. Try again shortly.".into()));
    }
    match login {
        Login::Agents => {
            CheckAgentsLogin {}.dispatch().await?;
        }
        Login::Limits => {
            super::limits::RefreshLimits {}.dispatch().await?;
        }
    }
    Ok(Ok(()))
}

fn shell_quote(text: &str) -> String {
    if text
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_./~=:@".contains(c))
    {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

/// The command that renews a login and the steps after it, built from config. With an ssh
/// target set the command runs from the owner's own machine.
pub fn fix(login: Login, config: &Claude) -> (String, Vec<&'static str>) {
    let binary = shell_quote(&config.binary);
    let (inner, steps) = match login {
        Login::Agents => (
            format!("{binary} setup-token"),
            vec![
                "Copy the token it prints.",
                "Put it in CLAUDE_CODE_OAUTH_TOKEN in the server's .env.",
                "Restart the queue worker.",
            ],
        ),
        Login::Limits => {
            let dir = config
                .limits_config_dir()
                .map(|dir| format!("CLAUDE_CONFIG_DIR={} ", shell_quote(dir)))
                .unwrap_or_default();
            (
                format!("{dir}env -u CLAUDE_CODE_OAUTH_TOKEN -u ANTHROPIC_API_KEY {binary}"),
                vec!["Type /login and finish signing in.", "Type /exit."],
            )
        }
    };
    let command = match config.ssh_target() {
        Some(target) => format!("ssh -t {} {}", shell_quote(target), shell_quote(&inner)),
        None => inner,
    };
    (command, steps)
}

/// Both logins for the Claude screen.
pub async fn status(config: &Claude) -> laravel::Result<Vec<Value>> {
    let mut out = Vec::new();
    for login in Login::ALL {
        let outage = outage(login).await?;
        let (command, steps) = fix(login, config);
        let configured = match login {
            Login::Agents => true,
            Login::Limits => config.limits_configured(),
        };
        out.push(json!({
            "id": login.key(),
            "label": login.label(),
            "configured": configured,
            "down": outage.is_some(),
            "since": outage.as_ref().map(|outage| outage.since),
            "detail": outage.as_ref().map(|outage| outage.detail.clone()),
            "impact": login.impact(),
            "command": command,
            "steps": steps,
        }));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(target: Option<&str>, dir: Option<&str>) -> Claude {
        Claude {
            binary: "claude".into(),
            oauth_token: None,
            api_key: None,
            api_probe_minutes: 60,
            api_retries: 2,
            api_retry_seconds: 5,
            cli_timeout_seconds: 600,
            model_opus: String::new(),
            model_sonnet: String::new(),
            model_haiku: String::new(),
            limits_config_dir: dir.map(str::to_owned),
            limits_default_login: false,
            limits_node: "node".into(),
            limits_timeout_seconds: 60,
            limits_auth_timeout_seconds: 15,
            ssh_target: target.map(str::to_owned),
            usage_retention_days: 90,
        }
    }

    #[test]
    fn fix_commands_come_from_config() {
        assert_eq!(fix(Login::Agents, &config(None, None)).0, "claude setup-token");
        assert_eq!(
            fix(Login::Agents, &config(Some("me@server.example"), None)).0,
            "ssh -t me@server.example 'claude setup-token'"
        );
        assert_eq!(
            fix(Login::Limits, &config(None, Some("/srv/claude-limits"))).0,
            "CLAUDE_CONFIG_DIR=/srv/claude-limits env -u CLAUDE_CODE_OAUTH_TOKEN -u ANTHROPIC_API_KEY claude"
        );
        assert_eq!(
            fix(Login::Limits, &config(Some("me@server.example"), None)).0,
            "ssh -t me@server.example 'env -u CLAUDE_CODE_OAUTH_TOKEN -u ANTHROPIC_API_KEY claude'"
        );
    }
}
