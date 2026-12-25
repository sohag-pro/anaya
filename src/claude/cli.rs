//! The `claude` CLI and the plan-limits probe behind a small trait. [`Spawn`] runs the real
//! programs with `laravel::process`; [`FakeCli`] answers from a script for tests.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use laravel::container::singleton;
use laravel::process::Process;

use crate::config::claude::Claude;

/// Who pays for a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// The Console API key.
    Api,
    /// The subscription token.
    Subscription,
}

impl Route {
    pub fn key(self) -> &'static str {
        match self {
            Self::Api => "api",
            Self::Subscription => "subscription",
        }
    }
}

/// One spawn of the CLI, fully built: arguments, the credential, stdin and where it runs.
#[derive(Debug, Clone, PartialEq)]
pub struct CliCall {
    pub route: Route,
    /// Arguments after the binary.
    pub args: Vec<String>,
    /// Extra environment on top of the scrubbed base.
    pub env: Vec<(String, String)>,
    pub input: Option<String>,
    /// The working directory, or the app's base path.
    pub cwd: Option<PathBuf>,
    pub timeout: Duration,
}

/// What a spawn printed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CliRun {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
    pub duration_ms: i64,
}

impl CliRun {
    pub fn ok(stdout: impl Into<String>) -> Self {
        Self {
            stdout: stdout.into(),
            exit_code: Some(0),
            ..Self::default()
        }
    }

    pub fn failed(stdout: impl Into<String>, stderr: impl Into<String>) -> Self {
        Self {
            stdout: stdout.into(),
            stderr: stderr.into(),
            exit_code: Some(1),
            ..Self::default()
        }
    }

    pub fn successful(&self) -> bool {
        self.exit_code == Some(0)
    }
}

/// A spawn that never finished: a timeout or a missing binary. Rerunning would repeat it.
pub type SpawnResult<T> = Result<T, String>;

#[async_trait]
pub trait Cli: Send + Sync {
    /// Runs `claude` with the call's arguments.
    async fn run(&self, call: &CliCall) -> SpawnResult<CliRun>;
    /// Runs the plan-limits probe and returns what it printed.
    async fn probe_limits(&self, config: &Claude) -> SpawnResult<String>;
    /// Runs `claude auth status` on the probe's login and returns what it printed.
    async fn auth_status(&self, config: &Claude) -> SpawnResult<String>;
}

#[singleton(as = dyn Cli)]
async fn cli() -> laravel::Result<Spawn> {
    Ok(Spawn {
        binary: laravel::config().section::<Claude>().binary.clone(),
    })
}

/// The real programs.
pub struct Spawn {
    binary: String,
}

/// The variables a CLI run inherits. Everything else in the worker's environment stays behind,
/// so an app secret or the other route's credential can't leak in.
const PASSED: [&str; 5] = ["HOME", "USER", "PATH", "LANG", "SHELL"];

fn base_env() -> Vec<(String, String)> {
    PASSED
        .iter()
        .filter_map(|name| std::env::var(name).ok().map(|value| ((*name).to_owned(), value)))
        .collect()
}

/// The probe's environment: its own login folder, and neither agent credential, since the
/// setup token can't read plan limits and an API key would read nothing at all.
pub fn probe_env(config: &Claude) -> Vec<(String, String)> {
    let mut env = base_env();
    if let Some(dir) = config.limits_config_dir() {
        env.push(("CLAUDE_CONFIG_DIR".into(), dir.to_owned()));
    }
    env.push(("CLAUDE_BINARY_PATH".into(), config.binary.clone()));
    env
}

fn elapsed(started: Instant) -> i64 {
    started.elapsed().as_millis().min(i64::MAX as u128) as i64
}

#[async_trait]
impl Cli for Spawn {
    async fn run(&self, call: &CliCall) -> SpawnResult<CliRun> {
        let mut command = vec![self.binary.clone()];
        command.extend(call.args.iter().cloned());
        let mut process = Process::new(command)
            .without_inheriting_env()
            .envs(base_env())
            .envs(call.env.clone())
            .timeout(call.timeout);
        if let Some(cwd) = &call.cwd {
            process = process.path(cwd);
        }
        if let Some(input) = &call.input {
            process = process.input(input.clone());
        }
        let started = Instant::now();
        let result = process.run().await.map_err(|error| error.to_string())?;
        Ok(CliRun {
            stdout: result.output().into_owned(),
            stderr: result.error_output().into_owned(),
            exit_code: result.exit_code(),
            duration_ms: elapsed(started),
        })
    }

    async fn probe_limits(&self, config: &Claude) -> SpawnResult<String> {
        let script = laravel::config().app.base_path.join("scripts/claude-limits.mjs");
        let timeout = config.limits_timeout_seconds.max(1);
        let result = Process::new([config.limits_node.clone(), script.to_string_lossy().into_owned()])
            .without_inheriting_env()
            .envs(probe_env(config))
            .env(
                "CLAUDE_LIMITS_TIMEOUT_MS",
                ((timeout.saturating_sub(5)).max(1) * 1000).to_string(),
            )
            .timeout(Duration::from_secs(timeout))
            .run()
            .await
            .map_err(|error| error.to_string())?;
        Ok(result.output().into_owned())
    }

    async fn auth_status(&self, config: &Claude) -> SpawnResult<String> {
        let result = Process::new([self.binary.clone(), "auth".into(), "status".into()])
            .without_inheriting_env()
            .envs(probe_env(config))
            .timeout(Duration::from_secs(config.limits_auth_timeout_seconds.max(1)))
            .run()
            .await
            .map_err(|error| error.to_string())?;
        Ok(format!("{}\n{}", result.output(), result.error_output()))
    }
}

/// A scripted CLI for tests. Each `run` takes the next queued answer, or a plain `OK` result.
#[derive(Default)]
pub struct FakeCli {
    runs: Mutex<VecDeque<SpawnResult<CliRun>>>,
    probes: Mutex<VecDeque<SpawnResult<String>>>,
    statuses: Mutex<VecDeque<SpawnResult<String>>>,
    calls: Mutex<Vec<CliCall>>,
}

/// A successful result object as the CLI prints it.
pub fn result_json(text: &str, cost_usd: f64) -> String {
    serde_json::json!({
        "type": "result",
        "subtype": "success",
        "is_error": false,
        "duration_ms": 1200,
        "result": text,
        "session_id": "fake-session",
        "total_cost_usd": cost_usd,
        "usage": { "input_tokens": 10, "output_tokens": 4, "cache_read_input_tokens": 0, "cache_creation_input_tokens": 0 },
    })
    .to_string()
}

/// A failed result object as the CLI prints it.
pub fn error_json(text: &str) -> String {
    serde_json::json!({ "type": "result", "subtype": "success", "is_error": true, "result": text }).to_string()
}

impl FakeCli {
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues the next `run` answer.
    pub fn then(&self, run: SpawnResult<CliRun>) -> &Self {
        self.runs.lock().unwrap().push_back(run);
        self
    }

    /// Queues the next probe output.
    pub fn then_probe(&self, output: SpawnResult<String>) -> &Self {
        self.probes.lock().unwrap().push_back(output);
        self
    }

    /// Queues the next `auth status` output.
    pub fn then_status(&self, output: SpawnResult<String>) -> &Self {
        self.statuses.lock().unwrap().push_back(output);
        self
    }

    /// Every `run` so far, in order.
    pub fn calls(&self) -> Vec<CliCall> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl Cli for FakeCli {
    async fn run(&self, call: &CliCall) -> SpawnResult<CliRun> {
        self.calls.lock().unwrap().push(call.clone());
        self.runs
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| Ok(CliRun::ok(result_json("OK", 0.0))))
    }

    async fn probe_limits(&self, _config: &Claude) -> SpawnResult<String> {
        self.probes
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| Err("no probe queued".into()))
    }

    async fn auth_status(&self, _config: &Claude) -> SpawnResult<String> {
        self.statuses
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| Err("no status queued".into()))
    }
}
