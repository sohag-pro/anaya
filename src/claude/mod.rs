//! Claude: one gateway for every agentic call. Each call runs the `claude` CLI in a pinned,
//! locked-down mode, goes to the Console API key first and to the subscription when the key has
//! no credit, is rejected or keeps failing, and leaves one usage row per spawn. Around it sit the
//! billing state, the login watch and the plan-limits probe and guard.
//!
//! ```ignore
//! if claude::limits::allow(Purpose::Review).await?.allowed() {
//!     let reply = claude::call(Purpose::Review)
//!         .model(Model::Sonnet)
//!         .prompt("Review this diff.")
//!         .context(diff)
//!         .reference("review:12")
//!         .send()
//!         .await?;
//! }
//! ```

pub mod billing;
pub mod cli;
pub mod limits;
pub mod login;
pub mod output;
pub mod state;

use std::path::PathBuf;
use std::time::Duration;

use laravel::db;
use laravel::time::ToSpan;
use serde_json::json;

pub use cli::Route;
use cli::{Cli, CliCall, CliRun};
use output::{Failure, Parsed, Usage};

use crate::config::claude::Claude;

/// Why a call is made. Background purposes wait on the limit levels; interactive ones only wait
/// once a window is used up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Reviews: a pull request review.
    Review,
    /// Campaigns: a planned or dispatched campaign step.
    Campaign,
    /// Assistant: a reply in a conversation with the owner.
    Assistant,
    /// The login watch's own tiny check call.
    LoginCheck,
    /// Runner: a repair of a build environment's recipe after its build or health check failed.
    EnvRepair,
}

impl Purpose {
    pub fn key(self) -> &'static str {
        match self {
            Self::Review => "review",
            Self::Campaign => "campaign",
            Self::Assistant => "assistant",
            Self::LoginCheck => "login_check",
            Self::EnvRepair => "env_repair",
        }
    }

    /// Whether the work runs unattended, so it should leave room in the plan for the owner.
    pub fn background(self) -> bool {
        matches!(self, Self::Review | Self::Campaign | Self::EnvRepair)
    }
}

/// Which model answers. The family names read their ids from config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Model {
    Opus,
    Sonnet,
    Haiku,
    Id(String),
}

impl Model {
    fn id(&self, config: &Claude) -> String {
        match self {
            Self::Opus => config.model_opus.clone(),
            Self::Sonnet => config.model_sonnet.clone(),
            Self::Haiku => config.model_haiku.clone(),
            Self::Id(id) => id.clone(),
        }
    }
}

/// A read-only planning run: it may read inside `add_dirs` and nothing on the deny list, and
/// stops at the budget.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannerRun {
    /// Where the CLI runs. Usually the repository being planned.
    pub cwd: PathBuf,
    /// More folders it may read. Each must be absolute and differ from `cwd`.
    pub add_dirs: Vec<PathBuf>,
    /// Absolute paths, or patterns such as `.env*` that also apply under each added folder.
    pub deny: Vec<String>,
    pub budget_usd: f64,
}

impl PlannerRun {
    pub fn validate(&self) -> Result<(), String> {
        if !self.cwd.is_absolute() {
            return Err("The planner's folder must be an absolute path.".into());
        }
        for dir in &self.add_dirs {
            if !dir.is_absolute() {
                return Err("Every added folder must be an absolute path.".into());
            }
            if dir == &self.cwd {
                return Err("An added folder can't be the planner's own folder.".into());
            }
        }
        if !(self.budget_usd.is_finite() && self.budget_usd > 0.0) {
            return Err("The planner needs a budget above zero.".into());
        }
        Ok(())
    }

    /// The `--settings` JSON: deny rules for every listed path, under each added folder too, and
    /// always `/proc`, because process environments hold secrets.
    pub fn settings(&self) -> String {
        let mut deny = Vec::new();
        for entry in &self.deny {
            if let Some(stripped) = entry.strip_prefix('/') {
                deny.push(format!("Read(//{}/**)", stripped.trim_end_matches('/')));
            } else {
                deny.push(format!("Read({entry})"));
                for dir in &self.add_dirs {
                    let dir = dir.to_string_lossy();
                    deny.push(format!(
                        "Read(//{}/{entry})",
                        dir.trim_start_matches('/').trim_end_matches('/')
                    ));
                }
            }
        }
        deny.push("Read(//proc/**)".into());
        json!({ "permissions": { "deny": deny } }).to_string()
    }
}

/// How locked down a call runs.
#[derive(Debug, Clone, PartialEq)]
pub enum Mode {
    /// No tools at all: a prompt in, text out.
    OneShot,
    /// No tools, safe mode, and a neutral empty folder, for text that must not see the app.
    Isolated,
    /// Read, Grep and Glob only, inside the given folders, with a spend cap.
    Planner(PlannerRun),
}

impl Mode {
    pub fn key(&self) -> &'static str {
        match self {
            Self::OneShot => "one_shot",
            Self::Isolated => "isolated",
            Self::Planner(_) => "planner",
        }
    }
}

/// Tools a tool-less call may never use, named so a CLI default can't bring one back.
const DISALLOWED: &str = "Bash,Edit,Write,WebFetch,WebSearch,NotebookEdit,Task";

/// A failed call, in words safe to show and store.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ClaudeError {
    /// The subscription's plan limit is reached.
    #[error("Claude's plan limit is reached. It frees up when the window resets.")]
    LimitHit,
    /// The subscription login is gone. Carries what the CLI said.
    #[error("Claude's subscription login has expired. Renew it from Settings, Claude.")]
    LoggedOut(String),
    /// The call itself is malformed, such as a planner without a budget.
    #[error("{0}")]
    Invalid(String),
    /// The CLI could not run or timed out.
    #[error("Claude couldn't run: {0}")]
    Spawn(String),
    /// Claude answered with an error.
    #[error("Claude failed: {0}")]
    Failed(String),
}

pub type ClaudeResult<T> = Result<T, ClaudeError>;

/// A finished call.
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    pub text: String,
    pub route: Route,
    pub model: String,
    pub usage: Usage,
    pub cost_usd: f64,
    pub session_id: Option<String>,
    pub duration_ms: i64,
}

/// One call, built up before `send`.
#[derive(Debug, Clone)]
pub struct Request {
    purpose: Purpose,
    prompt: String,
    context: Option<String>,
    system: Option<String>,
    model: Model,
    mode: Mode,
    effort: Option<&'static str>,
    cacheable: bool,
    reference: Option<String>,
    route: Option<Route>,
    timeout: Option<u64>,
}

pub fn call(purpose: Purpose) -> Request {
    Request {
        purpose,
        prompt: String::new(),
        context: None,
        system: None,
        model: Model::Sonnet,
        mode: Mode::OneShot,
        effort: None,
        cacheable: false,
        reference: None,
        route: None,
        timeout: None,
    }
}

pub fn config() -> Claude {
    laravel::config().section::<Claude>().clone()
}

impl Request {
    pub fn prompt(mut self, text: impl Into<String>) -> Self {
        self.prompt = text.into();
        self
    }

    /// Text sent on stdin, such as a diff or a document.
    pub fn context(mut self, text: impl Into<String>) -> Self {
        self.context = Some(text.into());
        self
    }

    /// Text added to the CLI's system prompt.
    pub fn system(mut self, text: impl Into<String>) -> Self {
        self.system = Some(text.into());
        self
    }

    pub fn model(mut self, model: Model) -> Self {
        self.model = model;
        self
    }

    pub fn mode(mut self, mode: Mode) -> Self {
        self.mode = mode;
        self
    }

    pub fn planner(self, run: PlannerRun) -> Self {
        self.mode(Mode::Planner(run))
    }

    pub fn isolated(self) -> Self {
        self.mode(Mode::Isolated)
    }

    /// `low`, `medium` or `high`.
    pub fn effort(mut self, effort: &'static str) -> Self {
        self.effort = Some(effort);
        self
    }

    /// Keeps prompt caching on, for a prefix that later calls share.
    pub fn cacheable(mut self) -> Self {
        self.cacheable = true;
        self
    }

    /// What the call is about, such as `review:12`, kept on its usage rows.
    pub fn reference(mut self, reference: impl Into<String>) -> Self {
        self.reference = Some(reference.into());
        self
    }

    /// Runs on this route only, with no rerouting. For the login check.
    pub fn route(mut self, route: Route) -> Self {
        self.route = Some(route);
        self
    }

    /// Seconds the call may run, instead of the configured CLI timeout.
    pub fn timeout(mut self, seconds: u64) -> Self {
        self.timeout = Some(seconds);
        self
    }

    /// The arguments after the binary.
    pub fn args(&self, config: &Claude) -> Vec<String> {
        let mut args: Vec<String> = vec![
            "-p".into(),
            self.prompt.clone(),
            "--output-format".into(),
            "json".into(),
            "--model".into(),
            self.model.id(config),
        ];
        let push = |args: &mut Vec<String>, items: &[&str]| args.extend(items.iter().map(|item| (*item).to_owned()));
        match &self.mode {
            Mode::OneShot | Mode::Isolated => {
                push(
                    &mut args,
                    &["--tools", "", "--strict-mcp-config", "--disallowed-tools", DISALLOWED],
                );
                if self.mode == Mode::Isolated {
                    push(&mut args, &["--safe-mode"]);
                }
            }
            Mode::Planner(run) => {
                push(
                    &mut args,
                    &[
                        "--restricted",
                        "--safe-mode",
                        "--tools",
                        "Read,Grep,Glob",
                        "--strict-mcp-config",
                    ],
                );
                args.push("--settings".into());
                args.push(run.settings());
                args.push("--max-budget-usd".into());
                args.push(format!("{:.2}", run.budget_usd));
                for dir in &run.add_dirs {
                    args.push("--add-dir".into());
                    args.push(dir.to_string_lossy().into_owned());
                }
            }
        }
        if let Some(system) = &self.system {
            args.push("--append-system-prompt".into());
            args.push(system.clone());
        }
        if let Some(effort) = self.effort {
            args.push("--effort".into());
            args.push(effort.into());
        }
        args
    }

    fn cwd(&self) -> Option<PathBuf> {
        match &self.mode {
            Mode::Planner(run) => Some(run.cwd.clone()),
            Mode::Isolated => Some(neutral_dir()),
            Mode::OneShot => None,
        }
    }

    /// The spawn for a route: the route's credential and nothing of the other's.
    pub fn build(&self, route: Route, config: &Claude) -> CliCall {
        let mut env = Vec::new();
        match route {
            Route::Api => {
                if let Some(key) = config.api_key() {
                    env.push(("ANTHROPIC_API_KEY".to_owned(), key.to_owned()));
                }
            }
            Route::Subscription => {
                if let Some(token) = config.oauth_token() {
                    env.push(("CLAUDE_CODE_OAUTH_TOKEN".to_owned(), token.to_owned()));
                }
            }
        }
        if !self.cacheable {
            env.push(("DISABLE_PROMPT_CACHING".to_owned(), "1".to_owned()));
        }
        CliCall {
            route,
            args: self.args(config),
            env,
            input: self.context.clone(),
            cwd: self.cwd(),
            timeout: Duration::from_secs(self.timeout.unwrap_or(config.cli_timeout_seconds).max(1)),
        }
    }

    /// Runs the call down the billing route. See the module docs for the rules.
    pub async fn send(self) -> ClaudeResult<Reply> {
        if self.prompt.trim().is_empty() {
            return Err(ClaudeError::Invalid("The call has no prompt.".into()));
        }
        if let Mode::Planner(run) = &self.mode {
            run.validate().map_err(ClaudeError::Invalid)?;
        }
        if self.mode == Mode::Isolated {
            let _ = std::fs::create_dir_all(neutral_dir());
        }
        let config = config();
        let cli = laravel::resolve::<dyn Cli>()
            .await
            .map_err(|error| ClaudeError::Spawn(error.to_string()))?;
        let (mut route, probing) = match self.route {
            Some(route) => (route, false),
            None => billing::route(&config).await.unwrap_or((Route::Subscription, false)),
        };
        let mut retries = 0;
        loop {
            let call = self.build(route, &config);
            let run = match cli.run(&call).await {
                Ok(run) => run,
                Err(error) => {
                    self.record(&config, route, None, &CliRun::default(), Some(&error))
                        .await;
                    return Err(ClaudeError::Spawn(error.chars().take(200).collect()));
                }
            };
            let parsed = output::parse(&run.stdout);
            let good = run.successful() && parsed.as_ref().is_some_and(|p| !p.is_error);
            if good {
                let parsed = parsed.unwrap_or_default();
                self.record(&config, route, Some(&parsed), &run, None).await;
                if self.route.is_none() && route == Route::Api {
                    let _ = billing::api_worked(probing).await;
                }
                if route == Route::Subscription && self.purpose != Purpose::LoginCheck {
                    let _ = login::logged_in(login::Login::Agents).await;
                }
                return Ok(self.reply(&config, route, parsed, &run));
            }
            let text = output::error_text(parsed.as_ref(), &run.stdout, &run.stderr);
            let text = if text.is_empty() {
                "The CLI gave no answer.".to_owned()
            } else {
                text
            };
            self.record(&config, route, parsed.as_ref(), &run, Some(&text)).await;
            let failure = output::classify(&text);
            if route == Route::Api && self.route.is_none() {
                match failure {
                    Failure::CreditExhausted => {
                        let _ = billing::mark_exhausted(&config, &text).await;
                    }
                    Failure::Auth | Failure::LoggedOut => {
                        let _ = billing::mark_auth_fault(&text).await;
                    }
                    Failure::Transient if retries < config.api_retries => {
                        let wait = config.api_retry_seconds.saturating_mul(1 << retries);
                        retries += 1;
                        if wait > 0 {
                            laravel::task::sleep((wait as i64).seconds()).await;
                        }
                        continue;
                    }
                    Failure::TooLarge | Failure::Transient => {}
                    Failure::LimitHit | Failure::Other => {
                        tracing::warn!(purpose = self.purpose.key(), error = %text, "unclassified Claude API failure");
                        return Err(ClaudeError::Failed(clip(&text)));
                    }
                }
                route = Route::Subscription;
                continue;
            }
            return Err(match failure {
                Failure::LimitHit => ClaudeError::LimitHit,
                Failure::LoggedOut | Failure::Auth if route == Route::Subscription => {
                    if self.purpose != Purpose::LoginCheck {
                        let _ = login::suspect_agents().await;
                    }
                    ClaudeError::LoggedOut(clip(&text))
                }
                _ => ClaudeError::Failed(clip(&text)),
            });
        }
    }

    fn reply(&self, config: &Claude, route: Route, parsed: Parsed, run: &CliRun) -> Reply {
        Reply {
            text: parsed.text,
            route,
            model: parsed.model.unwrap_or_else(|| self.model.id(config)),
            usage: parsed.usage,
            cost_usd: parsed.cost_usd,
            session_id: parsed.session_id,
            duration_ms: parsed.duration_ms.unwrap_or(run.duration_ms),
        }
    }

    /// One usage row per spawn. Logging never fails a call.
    async fn record(&self, config: &Claude, route: Route, parsed: Option<&Parsed>, run: &CliRun, error: Option<&str>) {
        let purpose = self.purpose.key();
        let reference = self.reference.as_deref();
        let billing = route.key();
        let mode = self.mode.key();
        let model = parsed
            .and_then(|p| p.model.clone())
            .unwrap_or_else(|| self.model.id(config));
        let usage = parsed.map(|p| p.usage).unwrap_or_default();
        let (input, output, cache_read, cache_creation) =
            (usage.input, usage.output, usage.cache_read, usage.cache_creation);
        let cost = parsed.map(|p| p.cost_usd).unwrap_or(0.0);
        let session = parsed.and_then(|p| p.session_id.clone());
        let ms = parsed
            .and_then(|p| p.duration_ms)
            .unwrap_or(run.duration_ms)
            .min(i32::MAX as i64) as i32;
        let success = error.is_none();
        let error = error.map(|text| text.chars().take(500).collect::<String>());
        let now = laravel::now().timestamp();
        let result = db::query!(
            "INSERT INTO claude_usage_events (purpose, reference, billing, mode, model, input_tokens, output_tokens,
               cache_read_tokens, cache_creation_tokens, cost_usd, session_id, duration_ms, success, error, created_at)
             VALUES ({purpose}, {reference}, {billing}, {mode}, {model}, {input}, {output}, {cache_read},
               {cache_creation}, {cost}, {session}, {ms}, {success}, {error}, {now})"
        )
        .insert()
        .await;
        if let Err(error) = result {
            tracing::warn!(%error, "couldn't log Claude usage");
        }
    }
}

fn clip(text: &str) -> String {
    text.chars().take(300).collect()
}

/// An empty folder for isolated calls, so the CLI sees nothing of the app.
fn neutral_dir() -> PathBuf {
    laravel::config().app.base_path.join("storage/app/claude/empty")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> Claude {
        Claude {
            binary: "claude".into(),
            oauth_token: Some("sub-token".into()),
            api_key: Some("api-key".into()),
            api_probe_minutes: 60,
            api_retries: 2,
            api_retry_seconds: 5,
            cli_timeout_seconds: 600,
            model_opus: "opus-id".into(),
            model_sonnet: "sonnet-id".into(),
            model_haiku: "haiku-id".into(),
            limits_config_dir: None,
            limits_default_login: false,
            limits_node: "node".into(),
            limits_timeout_seconds: 60,
            limits_auth_timeout_seconds: 15,
            ssh_target: None,
            usage_retention_days: 90,
        }
    }

    #[test]
    fn a_one_shot_call_has_no_tools() {
        let args = call(Purpose::Review).prompt("Hi").model(Model::Haiku).args(&config());
        assert_eq!(
            args,
            [
                "-p",
                "Hi",
                "--output-format",
                "json",
                "--model",
                "haiku-id",
                "--tools",
                "",
                "--strict-mcp-config",
                "--disallowed-tools",
                DISALLOWED
            ]
        );
        let isolated = call(Purpose::Review).prompt("Hi").isolated().args(&config());
        assert_eq!(isolated.last().map(String::as_str), Some("--safe-mode"));
    }

    #[test]
    fn a_planner_reads_only_and_stops_at_its_budget() {
        let run = PlannerRun {
            cwd: "/srv/repo".into(),
            add_dirs: vec!["/srv/docs".into()],
            deny: vec!["/srv/repo/secrets".into(), ".env*".into()],
            budget_usd: 1.5,
        };
        assert_eq!(run.validate(), Ok(()));
        let args = call(Purpose::Campaign)
            .prompt("Plan")
            .planner(run.clone())
            .args(&config());
        let joined = args.join(" ");
        assert!(joined.contains("--restricted --safe-mode --tools Read,Grep,Glob"));
        assert!(joined.contains("--max-budget-usd 1.50"));
        assert!(joined.contains("--add-dir /srv/docs"));
        let settings: serde_json::Value = serde_json::from_str(&run.settings()).unwrap();
        assert_eq!(
            settings["permissions"]["deny"],
            json!([
                "Read(//srv/repo/secrets/**)",
                "Read(.env*)",
                "Read(//srv/docs/.env*)",
                "Read(//proc/**)"
            ])
        );
        let mut bad = run.clone();
        bad.budget_usd = 0.0;
        assert!(bad.validate().is_err());
        let mut same = run.clone();
        same.add_dirs = vec!["/srv/repo".into()];
        assert!(same.validate().is_err());
        let mut relative = run;
        relative.add_dirs = vec!["docs".into()];
        assert!(relative.validate().is_err());
    }

    #[test]
    fn each_route_carries_only_its_own_credential() {
        let request = call(Purpose::Review).prompt("Hi").context("diff");
        let api = request.build(Route::Api, &config());
        assert_eq!(
            api.env,
            [
                ("ANTHROPIC_API_KEY".to_owned(), "api-key".to_owned()),
                ("DISABLE_PROMPT_CACHING".to_owned(), "1".to_owned())
            ]
        );
        assert_eq!(api.input.as_deref(), Some("diff"));
        let sub = request.clone().cacheable().build(Route::Subscription, &config());
        assert_eq!(
            sub.env,
            [("CLAUDE_CODE_OAUTH_TOKEN".to_owned(), "sub-token".to_owned())]
        );
        assert_eq!(sub.timeout, Duration::from_secs(600));
    }
}
