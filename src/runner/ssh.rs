//! Rootful Podman (with podman-compose 1.0.3) on the runner host, driven over SSH.
//!
//! Every call is an argv array: `ssh -n -i KEY -o BatchMode=yes … user@host sudo -n podman …`.
//! ssh joins the remote words with spaces and hands them to the runner's login shell, so fixed
//! words go bare and every value is single-quoted with [`quote`]. File contents never travel inside
//! a command string: they go up by rsync, which runs as root on the runner through
//! `--rsync-path=sudo -n rsync`.

use std::collections::HashMap;
use std::io;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use laravel::container::singleton;
use laravel::process::{Process, ProcessTimedOut};
use laravel::time::Timestamp;
use regex::Regex;
use serde_json::Value;

use super::engine::*;
use crate::config::runner::Runner;

/// Always kept out of workspace syncs. `/vendor/` is anchored to the transfer root so a tracked
/// nested `vendor/` folder still syncs; `node_modules/` matches at any depth. `/.git` has no
/// trailing slash: in a worktree `.git` is a file.
pub const SYNC_EXCLUDES: &[&str] = &["/.git", "/vendor/", "node_modules/", "/.env", "/.env.*", "/.anaya-deps"];
/// Listed before the excludes: rsync's first match wins, so the tracked env templates still sync.
pub const SYNC_INCLUDES: &[&str] = &["/.env.example", "/.env.testing"];
/// Syncs run rsync as root on the runner: the slot is bind-mounted into root containers.
pub const RSYNC_PATH: &str = "--rsync-path=sudo -n rsync";
/// Extra seconds the local ssh waits past an exec's in-container `timeout`, so the remote kill lands first.
pub const EXEC_SLACK: u64 = 30;
pub const SHORT_TIMEOUT: u64 = 60;
/// The runner's firewall helper.
pub const FIREWALL: &str = "/usr/local/sbin/anaya-runner-firewall";
/// Wraps every container command: Node resolves registry hosts IPv6-first and the runner's
/// container networks have no IPv6 route, so Node 16.4 and later are told to try IPv4 first.
pub const IPV4_FIRST: &str = r#"v=$(node -v 2>/dev/null); case "$v" in ""|v[0-9].*|v1[0-5].*|v16.[0-3].*) ;; *) NODE_OPTIONS="${NODE_OPTIONS:+$NODE_OPTIONS }--dns-result-order=ipv4first"; export NODE_OPTIONS ;; esac; exec "$@""#;
const KEEPALIVE: [&str; 4] = ["-o", "ServerAliveInterval=15", "-o", "ServerAliveCountMax=4"];
const MARK: &str = "@@ANAYA@@";

/// ssh's own failure lines. Exit 255 is also any remote command's 255, and app output such as
/// `Connection refused` from a database must not read as the runner being down.
static SSH_FAILURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?m)^(ssh: |Connection (closed|reset) by \S+( port \d+)?\s*$|client_loop: send disconnect|Timeout, server \S+ not responding|kex_exchange_identification:|\S+@\S+: Permission denied \(|Host key verification failed)",
    )
    .unwrap()
});

#[singleton(as = dyn Engine)]
async fn engine() -> laravel::Result<PodmanOverSsh> {
    Ok(PodmanOverSsh::from_config(laravel::config().section::<Runner>()))
}

/// Single-quotes a value for the runner's shell.
pub fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', r"'\''"))
}

/// Remote folders also appear in rsync targets, so they keep to a plain charset under `/`.
pub fn check_remote_path(path: &str) -> EngineResult<()> {
    let plain = path.starts_with('/')
        && path.len() > 1
        && path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '/' | '-'));
    if !plain || path.split('/').any(|part| part == "..") {
        return Err(EngineError::Refused(format!("unsafe runner path {path}")));
    }
    Ok(())
}

/// Workspace and recipe folders are the only ones a purge may empty.
pub fn is_purgeable(dir: &str) -> bool {
    static WORK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^/srv/runner/work/[cr]\d+/[a-z0-9][a-z0-9_-]*$").unwrap());
    static ENV: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^/srv/runner/env/anaya-[cr]\d+-[a-z0-9][a-z0-9_-]*$").unwrap());
    WORK.is_match(dir) || ENV.is_match(dir)
}

pub struct PodmanOverSsh {
    host: String,
    user: String,
    key: String,
}

impl PodmanOverSsh {
    pub fn new(host: impl Into<String>, user: impl Into<String>, key: impl Into<String>) -> Self {
        Self {
            host: host.into(),
            user: user.into(),
            key: key.into(),
        }
    }

    pub fn from_config(config: &Runner) -> Self {
        Self::new(
            config.host().unwrap_or_default(),
            config.user.clone(),
            config.key().unwrap_or_default(),
        )
    }

    fn ready(&self) -> EngineResult<()> {
        if self.host.is_empty() || self.key.is_empty() {
            return Err(EngineError::Refused(
                "the runner is not set up. Set RUNNER_HOST and RUNNER_KEY on the server.".into(),
            ));
        }
        Ok(())
    }

    /// The local `ssh` argv for remote words already safe for the runner's shell.
    pub fn ssh_argv(&self, remote: &[String]) -> Vec<String> {
        let mut argv: Vec<String> = [
            "ssh",
            "-n",
            "-i",
            &self.key,
            "-o",
            "BatchMode=yes",
            "-o",
            "ConnectTimeout=10",
        ]
        .iter()
        .map(|word| (*word).to_owned())
        .collect();
        argv.extend(KEEPALIVE.iter().map(|word| (*word).to_owned()));
        argv.push(format!("{}@{}", self.user, self.host));
        argv.extend(remote.iter().cloned());
        argv
    }

    /// The local `rsync` argv: filters first, then the ssh transport, then from and to.
    pub fn rsync_argv(&self, filters: &[String], from: &str, to: &str) -> Vec<String> {
        let shell = format!(
            "ssh -i {} -o BatchMode=yes -o ConnectTimeout=10 {}",
            quote(&self.key),
            KEEPALIVE.join(" ")
        );
        let mut argv = vec!["rsync".to_owned(), "-az".to_owned()];
        argv.extend(filters.iter().cloned());
        argv.extend(["-e".to_owned(), shell, from.to_owned(), to.to_owned()]);
        argv
    }

    async fn ssh(&self, remote: Vec<String>, timeout: u64) -> EngineResult<ExecResult> {
        self.ready()?;
        self.process(self.ssh_argv(&remote), timeout, false, None).await
    }

    /// Like [`Self::ssh`], with `input` on the remote command's stdin: the argv drops `-n`.
    async fn ssh_input(&self, remote: Vec<String>, input: &str, timeout: u64) -> EngineResult<ExecResult> {
        self.ready()?;
        let argv: Vec<String> = self.ssh_argv(&remote).into_iter().filter(|word| word != "-n").collect();
        self.process(argv, timeout, false, Some(input)).await
    }

    async fn sh(&self, script: &str, timeout: u64) -> EngineResult<ExecResult> {
        self.ssh(vec!["sh".into(), "-c".into(), quote(script)], timeout).await
    }

    async fn rsync(&self, filters: Vec<String>, from: &str, to: &str, what: &str) -> EngineResult<()> {
        self.ready()?;
        let result = self
            .process(self.rsync_argv(&filters, from, to), 900, true, None)
            .await?;
        must(&result, what)
    }

    async fn process(
        &self,
        argv: Vec<String>,
        timeout: u64,
        rsync: bool,
        input: Option<&str>,
    ) -> EngineResult<ExecResult> {
        let started = Instant::now();
        let transport = if rsync { "rsync" } else { "ssh" };
        let mut process = Process::new(argv).timeout(Duration::from_secs(timeout.max(1)));
        if let Some(input) = input {
            process = process.input(input.as_bytes().to_vec());
        }
        let result = process.run().await;
        let result = match result {
            Ok(result) => result,
            Err(error) if error.downcast_ref::<ProcessTimedOut>().is_some() => {
                return Err(EngineError::TimedOut(format!(
                    "{transport} took longer than {timeout}s"
                )));
            }
            Err(error) => {
                return Err(match error.downcast_ref::<io::Error>() {
                    Some(io) if io.kind() == io::ErrorKind::NotFound => {
                        EngineError::Failed(format!("{transport} isn't installed on this machine"))
                    }
                    _ => EngineError::Failed(format!("{transport} couldn't start: {error}")),
                });
            }
        };
        let exit_code = result.exit_code().unwrap_or(-1);
        let stderr = result.error_output().into_owned();
        let lost = if rsync {
            matches!(exit_code, 12 | 255)
        } else {
            exit_code == 255 && SSH_FAILURE.is_match(&stderr)
        };
        if lost {
            return Err(EngineError::Unreachable(clip(stderr.trim(), 300)));
        }
        Ok(ExecResult {
            exit_code,
            stdout: result.output().into_owned(),
            stderr,
            duration_ms: started.elapsed().as_millis() as i64,
        })
    }

    fn target(&self, remote: &str) -> String {
        format!("{}@{}:{}", self.user, self.host, remote.trim_end_matches('/'))
    }

    async fn mkdir(&self, dir: &str) -> EngineResult<()> {
        let result = self
            .ssh(vec!["mkdir".into(), "-p".into(), quote(dir)], SHORT_TIMEOUT)
            .await?;
        must(&result, &format!("mkdir {dir}"))
    }
}

/// The include-then-exclude filter list for a workspace sync.
pub fn filters(extra: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = SYNC_INCLUDES.iter().map(|path| format!("--include={path}")).collect();
    let mut seen = Vec::new();
    for path in SYNC_EXCLUDES.iter().chain(extra) {
        if !seen.contains(path) {
            seen.push(*path);
            out.push(format!("--exclude={path}"));
        }
    }
    out
}

fn must(result: &ExecResult, what: &str) -> EngineResult<()> {
    if result.successful() {
        return Ok(());
    }
    let said = if result.stderr.trim().is_empty() {
        result.stdout.trim()
    } else {
        result.stderr.trim()
    };
    Err(EngineError::Failed(format!(
        "runner {what} failed (exit {}): {}",
        result.exit_code,
        clip(said, 500)
    )))
}

pub fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut kept: String = text.chars().take(max).collect();
    kept.push('…');
    kept
}

#[async_trait]
impl Engine for PodmanOverSsh {
    async fn exec(
        &self,
        project: &str,
        service: &str,
        workdir: &str,
        argv: &[String],
        timeout: u64,
        env: &[(String, String)],
    ) -> EngineResult<ExecResult> {
        let mut remote: Vec<String> = vec!["sudo".into(), "-n".into(), "podman".into(), "exec".into()];
        remote.extend(["-w".into(), quote(workdir)]);
        for (key, value) in env {
            if !is_env_name(key) {
                return Err(EngineError::Refused(format!("invalid env name {key}")));
            }
            remote.extend(["-e".into(), quote(&format!("{key}={value}"))]);
        }
        remote.push(quote(&container_name(project, service)));
        // `timeout -k` inside the container: killing the local ssh would leave the exec running.
        remote.extend(["timeout", "-k", "10"].iter().map(|word| (*word).to_owned()).chain([
            timeout.max(1).to_string(),
            "sh".into(),
            "-c".into(),
            quote(IPV4_FIRST),
            "anaya-exec".into(),
        ]));
        remote.extend(argv.iter().map(|arg| quote(arg)));
        self.ssh(remote, timeout + EXEC_SLACK).await
    }

    async fn compose(&self, project: &str, recipe_dir: &str, args: &[&str], timeout: u64) -> EngineResult<ExecResult> {
        check_remote_path(recipe_dir)?;
        let mut words = vec![
            "cd".to_owned(),
            quote(recipe_dir),
            "&&".into(),
            "sudo".into(),
            "-n".into(),
            "podman-compose".into(),
            "-p".into(),
            quote(project),
            "-f".into(),
            "compose.yml".into(),
            "-f".into(),
            "anaya.override.yml".into(),
        ];
        words.extend(args.iter().map(|arg| quote(arg)));
        self.sh(&words.join(" "), timeout).await
    }

    async fn image_exists(&self, tag: &str) -> EngineResult<bool> {
        let result = self
            .ssh(
                vec![
                    "sudo".into(),
                    "-n".into(),
                    "podman".into(),
                    "image".into(),
                    "exists".into(),
                    quote(tag),
                ],
                SHORT_TIMEOUT,
            )
            .await?;
        match result.exit_code {
            0 => Ok(true),
            1 => Ok(false),
            _ => must(&result, &format!("image exists {tag}")).map(|_| false),
        }
    }

    async fn ensure_network(&self, name: &str) -> EngineResult<()> {
        // Podman 4.3 has no `network create --ignore`...
        let n = quote(name);
        let script = format!("sudo -n podman network exists {n} || sudo -n podman network create {n}");
        must(
            &self.sh(&script, SHORT_TIMEOUT).await?,
            &format!("network create {name}"),
        )
    }

    async fn firewall(&self) -> EngineResult<()> {
        let result = self
            .ssh(vec!["sudo".into(), "-n".into(), FIREWALL.into()], SHORT_TIMEOUT)
            .await?;
        must(&result, "firewall")
    }

    async fn sync_up(&self, local: &str, remote: &str, excludes: &[&str]) -> EngineResult<()> {
        check_remote_path(remote)?;
        self.mkdir(remote).await?;
        let mut flags = filters(excludes);
        flags.extend(["--delete".to_owned(), RSYNC_PATH.to_owned()]);
        self.rsync(
            flags,
            &format!("{}/", local.trim_end_matches('/')),
            &format!("{}/", self.target(remote)),
            "sync up",
        )
        .await
    }

    async fn sync_down(&self, remote: &str, local: &str, excludes: &[&str]) -> EngineResult<()> {
        check_remote_path(remote)?;
        // A --delete mirror of a missing or emptied slot would delete the worktree's files...
        let d = quote(remote);
        let guard = self
            .sh(
                &format!(r#"d={d}; [ -d "$d" ] && [ -n "$(ls -A "$d")" ]"#),
                SHORT_TIMEOUT,
            )
            .await?;
        if guard.exit_code == 1 {
            return Err(EngineError::Refused(format!(
                "sync down from {remote}: the folder is missing or empty"
            )));
        }
        must(&guard, &format!("sync down guard {remote}"))?;
        std::fs::create_dir_all(local).map_err(|error| EngineError::Failed(format!("can't make {local}: {error}")))?;
        let mut flags = filters(excludes);
        flags.extend(["--delete".to_owned(), "--safe-links".to_owned(), RSYNC_PATH.to_owned()]);
        self.rsync(
            flags,
            &format!("{}/", self.target(remote)),
            &format!("{}/", local.trim_end_matches('/')),
            "sync down",
        )
        .await
    }

    async fn write_files(&self, remote_dir: &str, files: &[(String, String)]) -> EngineResult<()> {
        check_remote_path(remote_dir)?;
        let staging = laravel::config()
            .app
            .storage_path(format!("app/runner-write/{}", laravel::str::random(16).to_lowercase()));
        let result = async {
            for (relative, contents) in files {
                if relative.is_empty() || relative.starts_with('/') || relative.split('/').any(|part| part == "..") {
                    return Err(EngineError::Refused(format!("unsafe file path {relative}")));
                }
                let path = staging.join(relative);
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).map_err(|error| EngineError::Failed(error.to_string()))?;
                }
                std::fs::write(&path, contents).map_err(|error| EngineError::Failed(error.to_string()))?;
            }
            self.mkdir(remote_dir).await?;
            // No --delete: other files in the folder stay...
            self.rsync(
                vec![],
                &format!("{}/", staging.to_string_lossy()),
                &format!("{}/", self.target(remote_dir)),
                "write files",
            )
            .await
        }
        .await;
        let _ = std::fs::remove_dir_all(&staging);
        result
    }

    async fn list(&self) -> EngineResult<Vec<Container>> {
        let result = self
            .ssh(
                ["sudo", "-n", "podman", "ps", "-a", "--format", "json"]
                    .iter()
                    .map(|word| (*word).to_owned())
                    .collect(),
                SHORT_TIMEOUT,
            )
            .await?;
        must(&result, "ps")?;
        Ok(parse_ps(&result.stdout))
    }

    async fn stats(&self) -> EngineResult<HashMap<String, Stats>> {
        let script = format!(
            "sudo -n podman ps -a --format json && echo {MARK} && (sudo -n podman stats --no-stream --format json 2>/dev/null || echo '[]')"
        );
        let result = self.sh(&script, SHORT_TIMEOUT).await?;
        must(&result, "stats")?;
        let (ps, stats) = result.stdout.split_once(MARK).unwrap_or((&result.stdout, ""));
        Ok(full_id_stats(parse_stats(stats), &parse_ps(ps)))
    }

    async fn logs(&self, id: &str, tail: u64) -> EngineResult<String> {
        let result = self
            .ssh(
                vec![
                    "sudo".into(),
                    "-n".into(),
                    "podman".into(),
                    "logs".into(),
                    "--tail".into(),
                    tail.max(1).to_string(),
                    quote(id),
                ],
                SHORT_TIMEOUT,
            )
            .await?;
        must(&result, &format!("logs {id}"))?;
        Ok(result.output())
    }

    async fn inspect(&self, id: &str) -> EngineResult<String> {
        let format = r#"{"State":{{json .State}},"Healthcheck":{{json .Config.Healthcheck}}}"#;
        let result = self
            .ssh(
                vec![
                    "sudo".into(),
                    "-n".into(),
                    "podman".into(),
                    "inspect".into(),
                    "--format".into(),
                    quote(format),
                    quote(id),
                ],
                SHORT_TIMEOUT,
            )
            .await?;
        must(&result, &format!("inspect {id}"))?;
        Ok(result.stdout.trim().to_owned())
    }

    async fn stop(&self, id: &str) -> EngineResult<()> {
        let result = self
            .ssh(
                vec!["sudo".into(), "-n".into(), "podman".into(), "stop".into(), quote(id)],
                SHORT_TIMEOUT,
            )
            .await?;
        must(&result, &format!("stop {id}"))
    }

    async fn remove(&self, id: &str) -> EngineResult<()> {
        let result = self
            .ssh(
                vec![
                    "sudo".into(),
                    "-n".into(),
                    "podman".into(),
                    "rm".into(),
                    "-f".into(),
                    "-v".into(),
                    quote(id),
                ],
                SHORT_TIMEOUT,
            )
            .await?;
        must(&result, &format!("rm {id}"))
    }

    async fn remove_project(&self, project: &str) -> EngineResult<()> {
        let p = quote(project);
        let label = quote(&format!("label=io.podman.compose.project={project}"));
        let pod = quote(&format!("pod_{project}"));
        let default = quote(&format!("{project}_default"));
        let script = [
            format!("sudo -n podman ps -aq --filter {label} | xargs -r sudo -n podman rm -f -v"),
            format!("sudo -n podman pod rm -f --ignore {pod}"),
            format!("sudo -n podman volume ls -q --filter {label} | xargs -r sudo -n podman volume rm -f"),
            format!(
                r#"for n in {p} {default}; do sudo -n podman network exists "$n" && sudo -n podman network rm -f "$n"; done"#
            ),
            "sudo -n podman volume prune -f >/dev/null".to_owned(),
            "sudo -n podman image prune -f >/dev/null".to_owned(),
        ]
        .join("; ");
        must(&self.sh(&script, 300).await?, &format!("remove project {project}"))
    }

    async fn purge_dir(&self, dir: &str) -> EngineResult<()> {
        check_remote_path(dir)?;
        if !is_purgeable(dir) {
            return Err(EngineError::Refused(format!(
                "won't purge {dir}: it is outside the runner's work and env trees"
            )));
        }
        let mut steps = vec![
            format!("t={}", quote(dir)),
            r#"[ -d "$t" ] || exit 0"#.to_owned(),
            "e=$(mktemp -d) || exit 1".to_owned(),
            r#"timeout 280 sudo -n rsync -a --delete "$e"/ "$t"/"#.to_owned(),
            "rc=$?".to_owned(),
            r#"rmdir "$e""#.to_owned(),
            r#"[ "$rc" -eq 0 ] || exit "$rc""#.to_owned(),
            r#"rmdir "$t" || exit 1"#.to_owned(),
        ];
        if dir.starts_with("/srv/runner/work/") {
            steps.push(r#"rmdir "$(dirname "$t")" 2>/dev/null"#.to_owned());
        }
        steps.push("exit 0".to_owned());
        must(&self.sh(&steps.join("; "), 300).await?, &format!("purge {dir}"))
    }

    async fn health(&self) -> Health {
        let script = [
            "sudo -n podman version --format json",
            "free -b",
            "df -B1 /srv/runner",
            "nproc",
            "head -1 /proc/stat; sleep 1; head -1 /proc/stat",
            "sudo -n podman ps -q | wc -l",
        ]
        .join(&format!("; echo {MARK}; "));
        match self.sh(&script, 30).await {
            Ok(result) => parse_health(&result.stdout),
            Err(error) => Health::unreachable(error.to_string()),
        }
    }

    async fn images(&self, timeout: u64) -> EngineResult<Vec<Image>> {
        let result = self
            .ssh(
                ["sudo", "-n", "podman", "images", "--format", "json"]
                    .iter()
                    .map(|word| (*word).to_owned())
                    .collect(),
                timeout,
            )
            .await?;
        must(&result, "images")?;
        Ok(parse_images(&result.stdout))
    }

    async fn remove_image(&self, reference: &str, timeout: u64) -> EngineResult<()> {
        let result = self
            .ssh(
                vec![
                    "sudo".into(),
                    "-n".into(),
                    "podman".into(),
                    "rmi".into(),
                    quote(reference),
                ],
                timeout,
            )
            .await?;
        must(&result, &format!("rmi {reference}"))
    }

    async fn prune_volumes(&self, timeout: u64) -> EngineResult<()> {
        self.prune("volume", timeout).await
    }

    async fn prune_networks(&self, timeout: u64) -> EngineResult<()> {
        self.prune("network", timeout).await
    }

    async fn prune_images(&self, timeout: u64) -> EngineResult<()> {
        self.prune("image", timeout).await
    }

    async fn disk_usage(&self) -> EngineResult<Disk> {
        let result = self
            .ssh(vec!["df".into(), "-P".into(), "/srv/runner".into()], SHORT_TIMEOUT)
            .await?;
        must(&result, "df")?;
        parse_df(&result.stdout).ok_or_else(|| EngineError::Failed("runner df gave no usable line".into()))
    }

    async fn podman(&self, args: &[String], input: Option<&str>, timeout: u64) -> EngineResult<ExecResult> {
        let mut remote: Vec<String> = vec!["sudo".into(), "-n".into(), "podman".into()];
        remote.extend(args.iter().map(|arg| quote(arg)));
        match input {
            Some(input) => self.ssh_input(remote, input, timeout).await,
            None => self.ssh(remote, timeout).await,
        }
    }
}

impl PodmanOverSsh {
    async fn prune(&self, what: &str, timeout: u64) -> EngineResult<()> {
        let result = self
            .ssh(
                vec![
                    "sudo".into(),
                    "-n".into(),
                    "podman".into(),
                    what.into(),
                    "prune".into(),
                    "-f".into(),
                ],
                timeout,
            )
            .await?;
        must(&result, &format!("{what} prune"))
    }
}

pub fn is_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn rows(json: &str) -> Vec<Value> {
    let json = json.trim();
    if json.is_empty() {
        return Vec::new();
    }
    match serde_json::from_str::<Value>(json) {
        Ok(Value::Array(rows)) => rows,
        _ => Vec::new(),
    }
}

fn time(value: &Value) -> Option<Timestamp> {
    value
        .as_i64()
        .filter(|seconds| *seconds > 0)
        .and_then(|seconds| Timestamp::from_second(seconds).ok())
}

/// `podman ps -a --format json`.
pub fn parse_ps(json: &str) -> Vec<Container> {
    rows(json)
        .into_iter()
        .filter_map(|row| {
            let id = row["Id"].as_str().filter(|id| !id.is_empty())?.to_owned();
            let name = match &row["Names"] {
                Value::Array(names) => names.first().and_then(Value::as_str).unwrap_or_default().to_owned(),
                Value::String(name) => name.clone(),
                _ => String::new(),
            };
            let labels = row["Labels"]
                .as_object()
                .map(|labels| {
                    labels
                        .iter()
                        .map(|(key, value)| (key.clone(), value.as_str().unwrap_or_default().to_owned()))
                        .collect()
                })
                .unwrap_or_default();
            Some(Container {
                id,
                name,
                image: row["Image"].as_str().unwrap_or_default().to_owned(),
                status: row["State"].as_str().unwrap_or("unknown").to_lowercase(),
                labels,
                started_at: time(&row["StartedAt"]),
                status_text: row["Status"].as_str().unwrap_or_default().to_owned(),
                created_at: time(&row["Created"]),
                image_id: row["ImageID"].as_str().unwrap_or_default().to_owned(),
            })
        })
        .collect()
}

/// `podman stats --no-stream --format json`, keyed by podman's short ids.
pub fn parse_stats(json: &str) -> HashMap<String, Stats> {
    rows(json)
        .into_iter()
        .filter_map(|row| {
            let id = row["id"].as_str().filter(|id| !id.is_empty())?.to_owned();
            let used = row["mem_usage"]
                .as_str()
                .unwrap_or_default()
                .split('/')
                .next()
                .unwrap_or_default()
                .trim()
                .to_owned();
            let cpu = row["cpu_percent"]
                .as_str()
                .unwrap_or("0")
                .trim()
                .trim_end_matches('%')
                .parse()
                .unwrap_or(0.0);
            Some((id, Stats { cpu, mem: bytes(&used) }))
        })
        .collect()
}

/// Re-keys stats by the full ids `list` gives, so callers never prefix-match.
pub fn full_id_stats(stats: HashMap<String, Stats>, containers: &[Container]) -> HashMap<String, Stats> {
    stats
        .into_iter()
        .map(|(short, row)| {
            let full = containers
                .iter()
                .find(|container| container.id.starts_with(&short))
                .map(|container| container.id.clone())
                .unwrap_or(short);
            (full, row)
        })
        .collect()
}

/// `podman images --format json`. `<none>` tags are dropped.
pub fn parse_images(json: &str) -> Vec<Image> {
    rows(json)
        .into_iter()
        .filter_map(|row| {
            let id = row["Id"].as_str().filter(|id| !id.is_empty())?.to_owned();
            let tags = match (&row["RepoTags"], &row["Names"]) {
                (Value::Array(tags), _) | (_, Value::Array(tags)) => tags
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|tag| !tag.is_empty() && !tag.contains("<none>"))
                    .map(str::to_owned)
                    .collect(),
                _ => Vec::new(),
            };
            Some(Image {
                id,
                tags,
                created_at: time(&row["Created"]),
                containers: row["Containers"].as_u64().unwrap_or(0),
                size: row["Size"].as_u64().unwrap_or(0),
            })
        })
        .collect()
}

/// `df -P` (1024-byte blocks) as bytes and the capacity percentage.
pub fn parse_df(stdout: &str) -> Option<Disk> {
    static LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\S+\s+(\d+)\s+(\d+)\s+(\d+)\s+(\d+)%").unwrap());
    let lines: Vec<&str> = stdout.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    if lines.len() < 2 {
        return None;
    }
    let found = LINE.captures(lines.last()?)?;
    let number = |i: usize| found[i].parse::<u64>().ok();
    Some(Disk {
        total: number(1)? * 1024,
        used: number(2)? * 1024,
        pct: number(4)?,
    })
}

/// The health probe's six parts, split on the marker.
pub fn parse_health(stdout: &str) -> Health {
    static FREE_FULL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?m)^Mem:\s+(\d+)\s+(\d+)\s+\d+\s+\d+\s+\d+\s+(\d+)").unwrap());
    static FREE_SHORT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^Mem:\s+(\d+)\s+(\d+)").unwrap());
    static DF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\S+\s+(\d+)\s+(\d+)").unwrap());
    let parts: Vec<&str> = stdout.split(MARK).map(str::trim).collect();
    let part = |i: usize| parts.get(i).copied().unwrap_or_default();

    let version: Value = serde_json::from_str(part(0)).unwrap_or(Value::Null);
    let podman_version = version["Client"]["Version"]
        .as_str()
        .or_else(|| version["Server"]["Version"].as_str())
        .map(str::to_owned);

    let (mem_total, mem_used) = if let Some(found) = FREE_FULL.captures(part(1)) {
        let total: u64 = found[1].parse().unwrap_or(0);
        let available: u64 = found[3].parse().unwrap_or(0);
        (Some(total), Some(total.saturating_sub(available)))
    } else if let Some(found) = FREE_SHORT.captures(part(1)) {
        (found[1].parse().ok(), found[2].parse().ok())
    } else {
        (None, None)
    };

    let df: Vec<&str> = part(2).lines().filter(|line| !line.trim().is_empty()).collect();
    let (disk_total, disk_used) = match df.last().filter(|_| df.len() >= 2).and_then(|line| DF.captures(line)) {
        Some(found) => (found[1].parse().ok(), found[2].parse().ok()),
        None => (None, None),
    };

    Health {
        reachable: true,
        error: podman_version
            .is_none()
            .then(|| "podman version probe failed".to_owned()),
        podman_version,
        cpu_pct: cpu_pct(part(4)),
        mem_used,
        mem_total,
        disk_used,
        disk_total,
        running: part(5).trim().parse().unwrap_or(0),
    }
}

/// Busy share between two `/proc/stat` cpu lines: busy is total minus idle and iowait.
fn cpu_pct(stat: &str) -> Option<f64> {
    let lines: Vec<Vec<u64>> = stat
        .lines()
        .filter_map(|line| line.strip_prefix("cpu "))
        .map(|rest| rest.split_whitespace().filter_map(|n| n.parse().ok()).collect())
        .collect();
    let (a, b) = (lines.first()?, lines.get(1)?);
    let total = b.iter().sum::<u64>() as f64 - a.iter().sum::<u64>() as f64;
    let idle_of = |row: &Vec<u64>| row.get(3).copied().unwrap_or(0) + row.get(4).copied().unwrap_or(0);
    let idle = idle_of(b) as f64 - idle_of(a) as f64;
    (total > 0.0).then(|| (((total - idle) / total * 100.0).clamp(0.0, 100.0) * 10.0).round() / 10.0)
}

/// A go-units size such as `123.4MB`, `1.5GiB` or `0B`, as bytes.
pub fn bytes(size: &str) -> u64 {
    static SIZE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([\d.]+)\s*([kKMGT]?i?B)?$").unwrap());
    let Some(found) = SIZE.captures(size.trim()) else {
        return 0;
    };
    let number: f64 = found[1].parse().unwrap_or(0.0);
    let unit = found
        .get(2)
        .map(|unit| unit.as_str().to_uppercase())
        .unwrap_or_else(|| "B".into());
    let base: f64 = if unit.contains('I') { 1024.0 } else { 1000.0 };
    let power = match unit.chars().next() {
        Some('K') => 1,
        Some('M') => 2,
        Some('G') => 3,
        Some('T') => 4,
        _ => 0,
    };
    (number * base.powi(power)).round() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_single_quoted_for_the_remote_shell() {
        assert_eq!(quote("plain"), "'plain'");
        assert_eq!(quote("it's"), r"'it'\''s'");
        assert_eq!(quote("$(rm -rf /)"), "'$(rm -rf /)'");
    }

    #[test]
    fn remote_paths_keep_to_a_plain_charset() {
        assert!(check_remote_path("/srv/runner/work/r7/example-app/base").is_ok());
        assert!(check_remote_path("/srv/runner/../etc").is_err());
        assert!(check_remote_path("relative/path").is_err());
        assert!(check_remote_path("/srv/runner/work dir").is_err());
        assert!(check_remote_path("/srv/runner/x;rm").is_err());
    }

    #[test]
    fn only_work_and_env_trees_can_be_purged() {
        assert!(is_purgeable("/srv/runner/work/c22/main"));
        assert!(is_purgeable("/srv/runner/work/r7/example-app"));
        assert!(is_purgeable("/srv/runner/env/anaya-r7-example-app"));
        assert!(!is_purgeable("/srv/runner/work"));
        assert!(!is_purgeable("/srv/runner/work/c22"));
        assert!(!is_purgeable("/srv/runner/env/other"));
        assert!(!is_purgeable("/etc"));
    }

    #[test]
    fn sync_filters_list_includes_before_excludes() {
        let flags = filters(&["/storage/logs/", "/vendor/"]);
        assert_eq!(flags[0], "--include=/.env.example");
        assert_eq!(flags[1], "--include=/.env.testing");
        assert_eq!(flags[2], "--exclude=/.git");
        assert_eq!(flags.iter().filter(|flag| *flag == "--exclude=/vendor/").count(), 1);
        assert_eq!(flags.last().unwrap(), "--exclude=/storage/logs/");
    }

    #[test]
    fn sizes_read_in_decimal_and_binary_units() {
        assert_eq!(bytes("0B"), 0);
        assert_eq!(bytes("512kB"), 512_000);
        assert_eq!(bytes("123.4MB"), 123_400_000);
        assert_eq!(bytes("1.5GiB"), 1_610_612_736);
        assert_eq!(bytes("garbage"), 0);
    }

    #[test]
    fn ps_rows_become_containers() {
        let json = r#"[{"Id":"abc123full","Names":["anaya-r7-example-app_app_1"],"Image":"localhost/anaya-env:0123456789abcdef","State":"running","Status":"Up 2 minutes (healthy)","Labels":{"io.podman.compose.project":"anaya-r7-example-app","anaya.role":"app"},"StartedAt":1767225600,"Created":1767225500,"ImageID":"img1"},{"Names":["no-id"]}]"#;
        let containers = parse_ps(json);
        assert_eq!(containers.len(), 1);
        let app = &containers[0];
        assert_eq!(app.name, "anaya-r7-example-app_app_1");
        assert!(app.running());
        assert_eq!(app.health(), Some("healthy"));
        assert_eq!(app.project(), Some("anaya-r7-example-app"));
        assert_eq!(app.service(), Some("app"));
        assert_eq!(app.started_at.unwrap().as_second(), 1_767_225_600);
        assert!(parse_ps("not json").is_empty());
    }

    #[test]
    fn stats_are_keyed_by_the_full_id() {
        let containers = parse_ps(r#"[{"Id":"abcdef1234567890","Names":["x"],"State":"running"}]"#);
        let stats = parse_stats(r#"[{"id":"abcdef123456","cpu_percent":"12.5%","mem_usage":"64MB / 2GB"}]"#);
        let full = full_id_stats(stats, &containers);
        let row = full["abcdef1234567890"];
        assert_eq!(row.cpu, 12.5);
        assert_eq!(row.mem, 64_000_000);
    }

    #[test]
    fn df_and_health_parse_the_probe() {
        let df = "Filesystem 1024-blocks Used Available Capacity Mounted on\npool/runner 100000000 82000000 18000000 82% /srv/runner\n";
        assert_eq!(
            parse_df(df),
            Some(Disk {
                used: 82_000_000 * 1024,
                total: 100_000_000 * 1024,
                pct: 82
            })
        );
        assert_eq!(parse_df("nothing"), None);

        let probe = [
            r#"{"Client":{"Version":"4.3.1"}}"#,
            "              total        used        free      shared  buff/cache   available\nMem:     8000000000  3000000000  1000000000  0  4000000000  6000000000",
            "Filesystem 1B-blocks Used Available Use% Mounted on\npool/runner 1000 400 600 40% /srv/runner",
            "4",
            "cpu  100 0 100 800 0 0 0 0 0 0\ncpu  150 0 150 900 0 0 0 0 0 0",
            "3",
        ]
        .join(&format!("\n{MARK}\n"));
        let health = parse_health(&probe);
        assert!(health.reachable);
        assert_eq!(health.podman_version.as_deref(), Some("4.3.1"));
        assert_eq!(health.mem_total, Some(8_000_000_000));
        assert_eq!(health.mem_used, Some(2_000_000_000));
        assert_eq!(health.disk_used, Some(400));
        assert_eq!(health.cpu_pct, Some(50.0));
        assert_eq!(health.running, 3);
        assert_eq!(health.error, None);
    }

    #[test]
    fn the_ssh_argv_keeps_the_contract_shape() {
        let engine = PodmanOverSsh::new("runner.example.test", "runner", "/keys/runner");
        let argv = engine.ssh_argv(&["sudo".into(), "-n".into(), "podman".into()]);
        assert_eq!(
            argv,
            [
                "ssh",
                "-n",
                "-i",
                "/keys/runner",
                "-o",
                "BatchMode=yes",
                "-o",
                "ConnectTimeout=10",
                "-o",
                "ServerAliveInterval=15",
                "-o",
                "ServerAliveCountMax=4",
                "runner@runner.example.test",
                "sudo",
                "-n",
                "podman"
            ]
        );
    }
}
