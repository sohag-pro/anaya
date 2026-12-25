//! The lane's checkout on Anaya's host: a git worktree of the repository's local clone at the
//! feature branch's head, one per task. It is what syncs into the task's slot on the runner and
//! what comes back; Anaya commits and pushes from here, so git and its credentials never enter
//! the lane.
//!
//! Every git call turns hooks and fsmonitor off: what came back from the lane is untrusted, and
//! a hook path or fsmonitor command must never run on Anaya's host.

use std::path::{Path, PathBuf};
use std::time::Duration;

use laravel::process::Process;

use super::session;

pub const IDENTITY_NAME: &str = "anaya-engineer";
pub const IDENTITY_EMAIL: &str = "anaya-engineer@users.noreply.invalid";

/// Where a task's checkout lives on this host.
pub fn dir(base: Option<&str>, campaign_id: u64, number: i32) -> PathBuf {
    let base = match base {
        Some(base) => PathBuf::from(base),
        None => laravel::config().app.storage_path("app/lanes"),
    };
    base.join(format!("c{campaign_id}")).join(format!("t{number}"))
}

async fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut argv: Vec<String> = vec![
        "git".into(),
        "-C".into(),
        dir.to_string_lossy().into_owned(),
        "-c".into(),
        "core.hooksPath=/dev/null".into(),
        "-c".into(),
        "core.fsmonitor=false".into(),
        "-c".into(),
        "protocol.file.allow=never".into(),
    ];
    argv.extend(args.iter().map(|arg| (*arg).to_owned()));
    let result = Process::new(argv)
        .timeout(Duration::from_secs(300))
        .env("GIT_TERMINAL_PROMPT", "0")
        .run()
        .await
        .map_err(|error| format!("git couldn't run: {error}"))?;
    if result.successful() {
        return Ok(result.output().into_owned());
    }
    let said = result.error_output();
    Err(format!(
        "git {} failed: {}",
        args.first().copied().unwrap_or_default(),
        crate::campaigns::clip(said.trim(), 300)
    ))
}

/// Puts the task's checkout at `sha`, made fresh or reset hard, with every untracked file gone.
pub async fn prepare(clone: &Path, dir: &Path, sha: &str) -> Result<(), String> {
    if dir.join(".git").exists() {
        git(dir, &["checkout", "--quiet", "--force", "--detach", sha]).await?;
        git(dir, &["reset", "--quiet", "--hard", sha]).await?;
        git(dir, &["clean", "-q", "-fdx"]).await?;
        return Ok(());
    }
    if let Some(parent) = dir.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("can't make the lane folder: {error}"))?;
    }
    if dir.exists() {
        std::fs::remove_dir_all(dir).map_err(|error| format!("can't clear the lane folder: {error}"))?;
    }
    git(clone, &["worktree", "prune"]).await?;
    git(
        clone,
        &[
            "worktree",
            "add",
            "--quiet",
            "--force",
            "--detach",
            &dir.to_string_lossy(),
            sha,
        ],
    )
    .await?;
    Ok(())
}

/// The commit the checkout sits on.
pub async fn head(dir: &Path) -> Result<String, String> {
    Ok(git(dir, &["rev-parse", "HEAD"]).await?.trim().to_owned())
}

/// Stages every change but the session folder and lists the changed paths. A path with a `.git`
/// part is refused: a nested repository brings its own config.
pub async fn stage(dir: &Path) -> Result<Vec<String>, String> {
    let exclude = format!(":(exclude){}", session::DIR);
    git(dir, &["add", "--all", "--", ".", &exclude]).await?;
    let names = git(dir, &["diff", "--cached", "--name-only", "--no-renames", "-z"]).await?;
    let files: Vec<String> = names
        .split('\0')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect();
    if let Some(bad) = files.iter().find(|name| name.split('/').any(|part| part == ".git")) {
        return Err(format!(
            "The lane brought back {bad}, inside a .git folder, which is never committed."
        ));
    }
    Ok(files)
}

/// Commits what [`stage`] staged as the engineer and returns the new head.
pub async fn commit(dir: &Path, message: &str) -> Result<String, String> {
    git(
        dir,
        &[
            "-c",
            &format!("user.name={IDENTITY_NAME}"),
            "-c",
            &format!("user.email={IDENTITY_EMAIL}"),
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "--no-verify",
            "--allow-empty-message",
            "-m",
            message,
        ],
    )
    .await?;
    head(dir).await
}

/// Throws away every change in the checkout, for a refused session.
pub async fn discard(dir: &Path) {
    let _ = git(dir, &["reset", "--quiet", "--hard"]).await;
    let _ = git(dir, &["clean", "-q", "-fdx"]).await;
}

/// The commit message for a task's change.
pub fn message(number: i32, title: &str, summary: &str) -> String {
    let subject = crate::campaigns::clip(&format!("Mission task {number}: {}", title.replace('\n', " ")), 72);
    let body = crate::campaigns::clip(summary, 3000);
    if body.is_empty() {
        subject
    } else {
        format!("{subject}\n\n{body}")
    }
}
