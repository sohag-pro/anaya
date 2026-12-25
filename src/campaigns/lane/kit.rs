//! The engineer agent kit: what the runner needs for engineer sessions, shipped from
//! `deploy/runner/` in this repository.
//!
//! - `claude-<version>/` under [`AGENT_ROOT`](crate::runner::AGENT_ROOT): the pinned Claude Code
//!   CLI (a standalone Linux build the owner downloads once and names in `ENGINEER_CLI_SOURCE`),
//!   the session wrapper `anaya-session.sh` and `kit.version`, a sha256 over all of it. Before
//!   every session the lane copies this folder into the environment's `app` container, fresh,
//!   so nothing an earlier session changed there carries over.
//! - `credproxy/`: the credential proxy, built into `localhost/anaya-credproxy:1` and run as
//!   `anaya-credproxy` on the host network with a read-only root and a tmpfs for its state.
//! - `anaya-runner-firewall` is installed by hand once (see the file): it lets containers reach
//!   the credential proxy's port and nothing else on the runner.
//!
//! `missions:engineer-kit` installs or updates the kit. A lane refuses to start while the kit in
//! the container doesn't match the one this build of Anaya ships.

use std::path::Path;

use sha2::{Digest, Sha256};

use crate::config::engineer::{Engineer, valid_version};
use crate::runner::engine::Engine;
use crate::runner::orphans::{CREDPROXY_CONTAINER, CREDPROXY_ROLE};
use crate::runner::{AGENT_ROOT, agent_dir};

pub const WRAPPER: &str = include_str!("../../../deploy/runner/anaya-session.sh");
pub const CREDPROXY_PY: &str = include_str!("../../../deploy/runner/credproxy/credproxy.py");
pub const CREDPROXY_CONTAINERFILE: &str = include_str!("../../../deploy/runner/credproxy/Containerfile");
pub const CREDPROXY_IMAGE: &str = "localhost/anaya-credproxy:1";
/// The proxy's tmpfs: credentials and session keys, gone with the container, never on disk.
pub const CREDPROXY_TMPFS: &str = "/run/anaya-cred:mode=0700,size=1m";
pub const STAMP: &str = "kit.version";
const SMOKE_IMAGE: &str = "docker.io/library/debian:12-slim";

/// The kit's version stamp: the pinned CLI version and every kit file this build ships. The CLI
/// build itself is checked by the installer's smoke run.
pub fn stamp(version: &str) -> String {
    let mut digest = Sha256::new();
    for (name, body) in [
        ("cli_version", version),
        ("anaya-session.sh", WRAPPER),
        ("credproxy.py", CREDPROXY_PY),
        ("Containerfile", CREDPROXY_CONTAINERFILE),
    ] {
        digest.update(name.as_bytes());
        digest.update([0]);
        digest.update(body.len().to_string().as_bytes());
        digest.update([0]);
        digest.update(body.as_bytes());
        digest.update([0]);
    }
    hex::encode(digest.finalize())
}

/// The kit stamp this build expects. None without a valid CLI version.
pub fn expected(config: &Engineer) -> Option<String> {
    config.cli_version().filter(|version| valid_version(version)).map(stamp)
}

/// One install step, for the dry run's list and the progress lines.
pub fn steps(version: &str) -> Vec<String> {
    let kit = agent_dir(version);
    vec![
        format!("copy the CLI, the session wrapper and {STAMP} to {kit}"),
        format!("copy the credential proxy to {AGENT_ROOT}/credproxy"),
        format!("build {CREDPROXY_IMAGE}"),
        format!("(re)start {CREDPROXY_CONTAINER} on the host network, read-only, with its tmpfs"),
        format!("check that {kit}/claude --version prints {version}"),
    ]
}

/// The `podman run` arguments of the credential proxy.
pub fn credproxy_run(port: u16) -> Vec<String> {
    [
        "run",
        "-d",
        "--name",
        CREDPROXY_CONTAINER,
        "--network",
        "host",
        "--restart",
        "always",
        "--read-only",
        "--tmpfs",
        CREDPROXY_TMPFS,
        "--cap-drop",
        "ALL",
        "--security-opt",
        "no-new-privileges",
        "--label",
    ]
    .iter()
    .map(|word| (*word).to_owned())
    .chain([
        format!("anaya.role={CREDPROXY_ROLE}"),
        "-e".into(),
        format!("CREDPROXY_LISTEN=0.0.0.0:{port}"),
        CREDPROXY_IMAGE.into(),
    ])
    .collect()
}

fn write(path: &Path, body: &[u8], mode: u32) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("can't make {}: {error}", parent.display()))?;
    }
    std::fs::write(path, body).map_err(|error| format!("can't write {}: {error}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
            .map_err(|error| format!("can't set the mode of {}: {error}", path.display()))?;
    }
    Ok(())
}

/// Installs the kit on the runner. Each step either works or stops the install with a message
/// safe to show; `say` hears each step as it starts.
pub async fn install(engine: &dyn Engine, config: &Engineer, mut say: impl FnMut(&str)) -> Result<String, String> {
    crate::runner::ensure_enabled().map_err(|error| error.to_string())?;
    let version = config
        .cli_version()
        .filter(|version| valid_version(version))
        .ok_or("Set ENGINEER_CLI_VERSION to the pinned CLI version, such as 2.1.358.")?;
    let source = config
        .cli_source()
        .ok_or("Set ENGINEER_CLI_SOURCE to the CLI's standalone Linux build on this host.")?;
    let cli = std::fs::read(source).map_err(|error| format!("can't read ENGINEER_CLI_SOURCE: {error}"))?;
    let stamp = stamp(version);
    let staging = laravel::config()
        .app
        .storage_path(format!("app/engineer-kit/{}", laravel::str::random(12).to_lowercase()));
    let result = async {
        let names = steps(version);
        let kit = staging.join("kit");
        write(&kit.join("claude"), &cli, 0o755)?;
        write(&kit.join("anaya-session.sh"), WRAPPER.as_bytes(), 0o755)?;
        write(&kit.join(STAMP), format!("{stamp}\n").as_bytes(), 0o644)?;
        let proxy = staging.join("credproxy");
        write(&proxy.join("credproxy.py"), CREDPROXY_PY.as_bytes(), 0o644)?;
        write(&proxy.join("Containerfile"), CREDPROXY_CONTAINERFILE.as_bytes(), 0o644)?;

        say(&names[0]);
        engine
            .sync_up(&kit.to_string_lossy(), &agent_dir(version), &[])
            .await
            .map_err(|error| error.to_string())?;
        say(&names[1]);
        let proxy_dir = format!("{AGENT_ROOT}/credproxy");
        engine
            .sync_up(&proxy.to_string_lossy(), &proxy_dir, &[])
            .await
            .map_err(|error| error.to_string())?;
        say(&names[2]);
        let built = engine
            .podman(
                &["build".into(), "-t".into(), CREDPROXY_IMAGE.into(), proxy_dir.clone()],
                None,
                900,
            )
            .await
            .map_err(|error| error.to_string())?;
        if !built.successful() {
            return Err(format!(
                "podman build failed: {}",
                crate::campaigns::clip(&built.output(), 500)
            ));
        }
        say(&names[3]);
        // A restart empties the tmpfs: live session keys are gone and their lanes get 403.
        let _ = engine
            .podman(&["rm".into(), "-f".into(), CREDPROXY_CONTAINER.into()], None, 60)
            .await;
        let started = engine
            .podman(&credproxy_run(config.credproxy_port), None, 120)
            .await
            .map_err(|error| error.to_string())?;
        if !started.successful() {
            return Err(format!(
                "podman run failed: {}",
                crate::campaigns::clip(&started.output(), 500)
            ));
        }
        say(&names[4]);
        let smoke = engine
            .podman(
                &[
                    "run".into(),
                    "--rm".into(),
                    "--network".into(),
                    "none".into(),
                    "-v".into(),
                    format!("{}:/kit:ro", agent_dir(version)),
                    SMOKE_IMAGE.into(),
                    "/kit/claude".into(),
                    "--version".into(),
                ],
                None,
                300,
            )
            .await
            .map_err(|error| error.to_string())?;
        if !smoke.successful() || !smoke.stdout.contains(version) {
            return Err(format!(
                "The CLI printed {} (exit {}); expected {version}.",
                crate::campaigns::clip(smoke.output().trim(), 200),
                smoke.exit_code
            ));
        }
        Ok(stamp.clone())
    }
    .await;
    let _ = std::fs::remove_dir_all(&staging);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stamp_covers_the_version_and_every_file() {
        let one = stamp("2.1.358");
        assert_eq!(one.len(), 64);
        assert_ne!(one, stamp("2.1.359"));
        assert!(WRAPPER.contains("@@ANAYA_EXIT@@") && WRAPPER.contains("--permission-mode dontAsk"));
        assert!(CREDPROXY_PY.contains("/v1/messages"));
    }

    #[test]
    fn the_proxy_runs_locked_down() {
        let argv = credproxy_run(3130).join(" ");
        assert!(argv.contains("--read-only --tmpfs /run/anaya-cred:mode=0700,size=1m"));
        assert!(argv.contains("--cap-drop ALL"));
        assert!(argv.contains("anaya.role=credproxy"));
        assert!(argv.ends_with("CREDPROXY_LISTEN=0.0.0.0:3130 localhost/anaya-credproxy:1"));
    }
}
