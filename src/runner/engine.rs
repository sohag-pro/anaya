//! The container engine on the runner host, behind a trait. [`PodmanOverSsh`](super::ssh::PodmanOverSsh)
//! drives rootful Podman over SSH; [`FakeEngine`](super::fake::FakeEngine) keeps containers in memory
//! for tests. Everything above this trait (environments, the executor, the reaper) works on either.

use std::collections::{BTreeMap, HashMap};

use async_trait::async_trait;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// What a command in a container, or a compose call, gave back. A non-zero exit is a normal result.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecResult {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: i64,
}

impl ExecResult {
    pub fn ok(stdout: impl Into<String>) -> Self {
        Self {
            stdout: stdout.into(),
            ..Self::default()
        }
    }

    pub fn failed(exit_code: i32, stderr: impl Into<String>) -> Self {
        Self {
            exit_code,
            stderr: stderr.into(),
            ..Self::default()
        }
    }

    pub fn successful(&self) -> bool {
        self.exit_code == 0
    }

    /// Both streams, stdout first.
    pub fn output(&self) -> String {
        format!("{}{}", self.stdout, self.stderr)
    }
}

/// Why a call to the runner failed. The command's own exit code is never one of these.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EngineError {
    /// SSH could not reach the host, or rsync lost the link.
    #[error("The runner can't be reached: {0}")]
    Unreachable(String),
    /// The call ran past its time limit.
    #[error("The runner timed out: {0}")]
    TimedOut(String),
    /// The host answered and the step failed.
    #[error("{0}")]
    Failed(String),
    /// Anaya refused to send it, such as a path outside the runner's trees.
    #[error("Refused: {0}")]
    Refused(String),
}

impl EngineError {
    /// The host itself is gone, so the reaper's watch should count it as down.
    pub fn is_offline(&self) -> bool {
        matches!(self, Self::Unreachable(_))
    }
}

pub type EngineResult<T> = Result<T, EngineError>;

/// One container as `podman ps -a` reports it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Container {
    pub id: String,
    pub name: String,
    pub image: String,
    /// running, exited, created, paused, and so on.
    pub status: String,
    pub labels: BTreeMap<String, String>,
    pub started_at: Option<Timestamp>,
    /// Podman's own status line, such as `Up 7 seconds ago (healthy)`.
    pub status_text: String,
    pub created_at: Option<Timestamp>,
    pub image_id: String,
}

impl Container {
    pub fn label(&self, key: &str) -> Option<&str> {
        self.labels
            .get(key)
            .map(String::as_str)
            .filter(|value| !value.is_empty())
    }

    pub fn running(&self) -> bool {
        self.status == "running"
    }

    /// healthy, unhealthy or starting, from the end of the status line. None without a healthcheck.
    pub fn health(&self) -> Option<&'static str> {
        let text = self.status_text.trim_end();
        ["healthy", "unhealthy", "starting"]
            .into_iter()
            .find(|state| text.ends_with(&format!("({state})")))
    }

    /// The compose project it belongs to.
    pub fn project(&self) -> Option<&str> {
        self.label("io.podman.compose.project")
    }

    /// The compose service, else Anaya's role label.
    pub fn service(&self) -> Option<&str> {
        self.label("com.docker.compose.service")
            .or_else(|| self.label("anaya.role"))
    }

    /// When it started, else when it was made.
    pub fn born(&self) -> Option<Timestamp> {
        self.started_at.or(self.created_at)
    }
}

/// CPU and memory of a running container.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    pub cpu: f64,
    pub mem: u64,
}

/// One image as `podman images` reports it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Image {
    pub id: String,
    pub tags: Vec<String>,
    pub created_at: Option<Timestamp>,
    pub containers: u64,
    pub size: u64,
}

/// What the host said about itself.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Health {
    pub reachable: bool,
    pub podman_version: Option<String>,
    pub cpu_pct: Option<f64>,
    pub mem_used: Option<u64>,
    pub mem_total: Option<u64>,
    pub disk_used: Option<u64>,
    pub disk_total: Option<u64>,
    pub running: u64,
    pub error: Option<String>,
}

impl Health {
    pub fn unreachable(error: impl Into<String>) -> Self {
        Self {
            error: Some(error.into()),
            ..Self::default()
        }
    }
}

/// `/srv/runner` disk use.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Disk {
    pub used: u64,
    pub total: u64,
    pub pct: u64,
}

/// The runner host. Every method is one round trip; none retries.
#[async_trait]
pub trait Engine: Send + Sync {
    /// Runs `argv` in `{project}_{service}_1` under `timeout -k 10 {timeout}`, in `workdir`.
    async fn exec(
        &self,
        project: &str,
        service: &str,
        workdir: &str,
        argv: &[String],
        timeout: u64,
        env: &[(String, String)],
    ) -> EngineResult<ExecResult>;
    /// `podman-compose -p {project} -f compose.yml -f anaya.override.yml {args}` in `recipe_dir`.
    async fn compose(&self, project: &str, recipe_dir: &str, args: &[&str], timeout: u64) -> EngineResult<ExecResult>;
    async fn image_exists(&self, tag: &str) -> EngineResult<bool>;
    async fn ensure_network(&self, name: &str) -> EngineResult<()>;
    /// Runs the host's firewall helper, which pins every environment network's egress.
    async fn firewall(&self) -> EngineResult<()>;
    /// Mirrors a local folder into a runner folder, as root on the runner.
    async fn sync_up(&self, local: &str, remote: &str, excludes: &[&str]) -> EngineResult<()>;
    /// Mirrors a runner folder back down. Refused when the runner folder is missing or empty.
    async fn sync_down(&self, remote: &str, local: &str, excludes: &[&str]) -> EngineResult<()>;
    /// Writes files into a runner folder by rsync, never inside a command string. Other files stay.
    async fn write_files(&self, remote_dir: &str, files: &[(String, String)]) -> EngineResult<()>;
    async fn list(&self) -> EngineResult<Vec<Container>>;
    /// Stats keyed by the full container id.
    async fn stats(&self) -> EngineResult<HashMap<String, Stats>>;
    async fn logs(&self, id: &str, tail: u64) -> EngineResult<String>;
    async fn inspect(&self, id: &str) -> EngineResult<String>;
    async fn stop(&self, id: &str) -> EngineResult<()>;
    async fn remove(&self, id: &str) -> EngineResult<()>;
    /// Every container, pod, volume and network of a compose project.
    async fn remove_project(&self, project: &str) -> EngineResult<()>;
    /// Empties and removes a workspace or recipe folder under `/srv/runner`.
    async fn purge_dir(&self, dir: &str) -> EngineResult<()>;
    /// Never fails: an unreachable host is a [`Health`] with `reachable` false.
    async fn health(&self) -> Health;
    async fn images(&self, timeout: u64) -> EngineResult<Vec<Image>>;
    async fn remove_image(&self, reference: &str, timeout: u64) -> EngineResult<()>;
    async fn prune_volumes(&self, timeout: u64) -> EngineResult<()>;
    async fn prune_networks(&self, timeout: u64) -> EngineResult<()>;
    async fn prune_images(&self, timeout: u64) -> EngineResult<()>;
    async fn disk_usage(&self) -> EngineResult<Disk>;
    /// `sudo -n podman {args}` with each argument quoted, and `input` on stdin when given, so a
    /// secret reaches a container (such as the credential proxy's tmpfs) without touching an argv.
    async fn podman(&self, args: &[String], input: Option<&str>, timeout: u64) -> EngineResult<ExecResult>;
}

/// podman-compose 1.0.3 names containers `{project}_{service}_1`.
pub fn container_name(project: &str, service: &str) -> String {
    format!("{project}_{service}_1")
}
