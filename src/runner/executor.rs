//! Runs one command in an environment's `app` container: sync the local folder up into its slot,
//! run the argv in `/work/{slot}`, then sync the slot back down only when the environment stayed
//! ready at the same state version, so a rebuild or repair mid-command never overwrites the
//! local folder with a half-made workspace. One command per slot at a time.

use laravel::cache::{self, LockTimeout};
use laravel::db::Json;
use laravel::model::{create, update};
use laravel::time::ToSpan;

use super::engine::ExecResult;
use super::ssh::clip;
use super::{APP_SERVICE, RunnerError, engine, ensure_enabled, slot_dir, valid_slot};
use crate::models::{EnvState, RunOutcome, RunnerEnvironment, RunnerRun};

/// Seconds a command may run unless it sets its own.
pub const DEFAULT_TIMEOUT: u64 = 900;
/// Seconds a command waits for its slot.
pub const SLOT_WAIT: i64 = 120;
/// Characters of output kept on the run.
pub const TAIL_CHARS: usize = 4000;

/// One command to run.
#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    /// The workspace slot, a folder name such as `main` or `lane-2`.
    pub slot: String,
    /// The local folder synced into the slot and back.
    pub local: String,
    pub argv: Vec<String>,
    pub timeout: u64,
    /// Who asked, such as `manual` or `campaign:12`.
    pub purpose: String,
    /// Extra environment for the command.
    pub env: Vec<(String, String)>,
    /// Whether the slot is synced back down afterwards.
    pub sync_back: bool,
}

impl Command {
    pub fn new<I, S>(slot: impl Into<String>, local: impl Into<String>, argv: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            slot: slot.into(),
            local: local.into(),
            argv: argv.into_iter().map(Into::into).collect(),
            timeout: DEFAULT_TIMEOUT,
            purpose: "manual".into(),
            env: Vec::new(),
            sync_back: true,
        }
    }

    pub fn timeout(mut self, seconds: u64) -> Self {
        self.timeout = seconds.max(1);
        self
    }

    pub fn purpose(mut self, purpose: impl Into<String>) -> Self {
        self.purpose = purpose.into();
        self
    }

    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }

    /// Leaves the local folder as it is, for read-only commands such as a test run.
    pub fn read_only(mut self) -> Self {
        self.sync_back = false;
        self
    }
}

/// Runs `command` in `env` and records it. A failing command is `Ok` with its outcome; an `Err`
/// means the runner refused or failed, and the run is recorded as an error when it started.
pub async fn run(env: &RunnerEnvironment, command: &Command) -> laravel::Result<Result<RunnerRun, RunnerError>> {
    Ok(run_output(env, command).await?.map(|(run, _)| run))
}

/// Like [`run`], and also hands back the command's whole output, for a caller that reads it
/// (such as an engineer session's event stream). Only a tail is ever stored.
pub async fn run_output(
    env: &RunnerEnvironment,
    command: &Command,
) -> laravel::Result<Result<(RunnerRun, ExecResult), RunnerError>> {
    if let Err(error) = ensure_enabled() {
        return Ok(Err(error));
    }
    if !valid_slot(&command.slot) {
        return Ok(Err(RunnerError::Fault(format!("{} is not a slot name.", command.slot))));
    }
    if command.argv.is_empty() {
        return Ok(Err(RunnerError::Fault("The command is empty.".into())));
    }
    let lock = cache::lock(
        &format!("runner:env:{}:slot:{}", env.id, command.slot),
        (command.timeout as i64 + 600).seconds(),
    )?;
    match lock
        .block(SLOT_WAIT.seconds())
        .get(async || run_locked(env.id, command).await)
        .await
    {
        Ok(result) => Ok(result),
        Err(error) if error.is::<LockTimeout>() => Ok(Err(RunnerError::Busy)),
        Err(error) => Err(error),
    }
}

async fn run_locked(id: u64, command: &Command) -> laravel::Result<Result<(RunnerRun, ExecResult), RunnerError>> {
    let Some(env) = RunnerEnvironment::find(id).await? else {
        return Ok(Err(RunnerError::Fault("The environment is gone.".into())));
    };
    match env.state {
        EnvState::Ready => {}
        EnvState::Queued | EnvState::Provisioning | EnvState::Repairing => return Ok(Err(RunnerError::Busy)),
        state => return Ok(Err(RunnerError::NotReady(state))),
    }
    let mut run = create!(RunnerRun {
        environment_id: env.id,
        repository_id: env.repository_id,
        slot: command.slot.clone(),
        command: shown(&command.argv),
        purpose: command.purpose.clone(),
        outcome: RunOutcome::Running,
    })
    .await?;
    let engine = engine().await?;
    let remote = slot_dir(&env, &command.slot);
    if let Err(error) = engine.sync_up(&command.local, &remote, &[]).await {
        return finish_error(run, error.into()).await;
    }
    let mut env = env;
    if !env.slot_map().contains_key(&command.slot) {
        let mut slots = env.slot_map();
        slots.insert(command.slot.clone(), remote.clone());
        update!(env {
            slots: Some(Json(slots)),
        })
        .await?;
    }
    let workdir = format!("/work/{}", command.slot);
    let result = engine
        .exec(
            &env.project,
            APP_SERVICE,
            &workdir,
            &command.argv,
            command.timeout,
            &command.env,
        )
        .await;
    super::release(&env).await?;
    let result = match result {
        Ok(result) => result,
        Err(error) => return finish_error(run, error.into()).await,
    };
    if command.sync_back {
        let now = RunnerEnvironment::find(env.id).await?;
        let steady = now.is_some_and(|now| now.state == EnvState::Ready && now.state_version == env.state_version);
        if steady && let Err(error) = engine.sync_down(&remote, &command.local, &[]).await {
            return finish_error(run, error.into()).await;
        }
    }
    let outcome = if result.successful() {
        RunOutcome::Passed
    } else {
        RunOutcome::Failed
    };
    update!(run {
        outcome,
        exit_code: Some(result.exit_code),
        duration_ms: Some(result.duration_ms),
        output_tail: Some(tail(&result.output())),
        finished_at: Some(laravel::now()),
    })
    .await?;
    Ok(Ok((run, result)))
}

async fn finish_error<T>(mut run: RunnerRun, error: RunnerError) -> laravel::Result<Result<T, RunnerError>> {
    update!(run {
        outcome: RunOutcome::Error,
        error: Some(error.to_string()),
        finished_at: Some(laravel::now()),
    })
    .await?;
    Ok(Err(error))
}

/// The argv as one line for reading.
pub fn shown(argv: &[String]) -> String {
    let words: Vec<String> = argv
        .iter()
        .map(|word| {
            if !word.is_empty()
                && word
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_./:=@%+,".contains(c))
            {
                word.clone()
            } else {
                super::ssh::quote(word)
            }
        })
        .collect();
    clip(&words.join(" "), 2000)
}

/// The last characters of the output, cut at a line start when one is near.
pub fn tail(output: &str) -> String {
    let trimmed = output.trim_end();
    if trimmed.len() <= TAIL_CHARS {
        return trimmed.to_owned();
    }
    let mut start = trimmed.len() - TAIL_CHARS;
    while !trimmed.is_char_boundary(start) {
        start += 1;
    }
    let cut = &trimmed[start..];
    match cut.find('\n') {
        Some(newline) if newline < 200 => cut[newline + 1..].to_owned(),
        _ => cut.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_read_like_a_shell_line() {
        let argv: Vec<String> = ["php", "artisan", "test", "--filter", "it works"]
            .map(String::from)
            .to_vec();
        assert_eq!(shown(&argv), "php artisan test --filter 'it works'");
    }

    #[test]
    fn the_tail_keeps_the_end() {
        assert_eq!(tail("short\n"), "short");
        let long = format!("{}\nlast line", "x".repeat(TAIL_CHARS));
        let kept = tail(&long);
        assert!(kept.ends_with("last line"));
        assert!(kept.len() <= TAIL_CHARS);
    }

    #[test]
    fn builder_sets_defaults() {
        let command = Command::new("main", "/tmp/app", ["composer", "test"])
            .purpose("campaign:4")
            .read_only();
        assert_eq!(command.timeout, DEFAULT_TIMEOUT);
        assert!(!command.sync_back);
        assert_eq!(command.purpose, "campaign:4");
    }
}
