//! The engineer lane: one AI engineer writes the code for one mission task, in the mission's
//! build environment on the runner.
//!
//! # How the engineer runs
//!
//! The engineer is the Claude Code CLI, run headless (`-p`, `stream-json`) by the kit's session
//! wrapper inside the environment's `app` container, in the task's own workspace slot
//! (`lane-<number>`), so it can read the code, edit it and run the tests against the
//! environment's services. It gets the tools in [`policy::TOOLS`] (no web tools, no
//! sub-agents), `--permission-mode dontAsk` with [`policy::AGENT_DENY`] refused, the session's
//! budget (`--max-budget-usd`) and wall clock (`timeout`), and none of the repository's own
//! `.claude` settings, hooks, MCP servers or commands.
//!
//! One run, in order:
//!
//! 1. Anaya fetches the feature branch with gh's credentials and puts the task's local
//!    checkout (a git worktree under `storage/app/lanes`) at its head.
//! 2. The environment is acquired; one still building, or on the wrong toolchain, makes the
//!    run [`LaneOutcome::Wait`] without spending a run.
//! 3. The agent kit is copied fresh into the container, its stamp is checked, and the
//!    in-container repair step installs dependencies when the lockfiles changed.
//! 4. The credential proxy issues a key for this session alone, bound to the container's
//!    address and the session's deadline. The session files and the key go into
//!    `.anaya-session/` in the checkout and sync up with it.
//! 5. The session runs. Its event stream comes back on stdout, capped in size.
//! 6. The key is revoked. Every shell command in the stream is checked against
//!    [`policy::blocks`]; a session that ran a denied command is thrown away.
//! 7. Anaya stages the changes in its checkout (`.git` never syncs, so the lane can't commit),
//!    re-runs the engineer's test command itself, commits as `anaya-engineer` and pushes the
//!    task's branch through gh. The QA check, merge and pull request steps then take over.
//!
//! # Credentials
//!
//! The container never holds the owner's GitHub token or Anthropic credential: git runs on
//! Anaya's host, and the CLI's only credential is the proxy key (see [`credproxy`]). Nothing
//! secret goes into the task text, the job payload, the run records or the logs.
//!
//! # Requirements
//!
//! The runner set up and on (`RUNNER_*`), `ENGINEER_ENABLED`, `ENGINEER_CLI_VERSION` and the kit
//! installed with `missions:engineer-kit` (which needs `ENGINEER_CLI_SOURCE`), an API key or
//! subscription token in the Claude settings, a repository with a local checkout, and an
//! environment image with glibc, `sh`, `timeout` and `head`. Until those are set, the lane answers
//! [`LaneOutcome::Unavailable`] and the task waits on a card.

pub mod checkout;
pub mod credproxy;
pub mod kit;
pub mod policy;
pub mod session;
pub mod stream;

use std::path::{Path, PathBuf};

use async_trait::async_trait;
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::engine::{Lane, LaneJob, LaneOutcome};
use crate::claude::{self, Route};
use crate::config::claude::Claude;
use crate::config::engineer::Engineer;
use crate::github::Gh;
use crate::models::{EnvState, LaneResult, Repository, RunnerEnvironment, TaskKind, TestMode, Tests};
use crate::runner::engine::{Engine, container_name};
use crate::runner::{self, AGENT_IN_CONTAINER, APP_SERVICE, Command, RunnerError, agent_dir};

/// What the lane says while engineer lanes aren't set up.
pub const NOT_SET_UP: &str =
    "Engineer lanes on the runner aren't set up in this version of Anaya, so tasks can't be built yet.";
/// Seconds the in-container repair step may take to install dependencies.
pub const DEPS_TIMEOUT: u64 = 1500;
/// Seconds left between the CLI's own deadline and the lane job's.
const WALL_MARGIN: u64 = 180;
const KIT_MARK: &str = "@@KIT@@";
const DEPS_MARK: &str = "@@DEPS@@";
/// The marker in the slot that holds the lockfiles' fingerprint. Never synced.
const DEPS_MARKER: &str = ".anaya-deps";

pub fn config() -> Engineer {
    laravel::config().section::<Engineer>().clone()
}

/// What is still missing before a lane can run, runner first.
pub fn missing() -> Vec<&'static str> {
    let mut missing = runner::config().missing();
    missing.extend(config().missing());
    missing
}

pub fn configured() -> bool {
    missing().is_empty()
}

/// The lane the app binds: the runner's engineer once configured.
pub struct RunnerLane;

#[async_trait]
impl Lane for RunnerLane {
    async fn work(&self, job: &LaneJob) -> LaneOutcome {
        if !configured() {
            return LaneOutcome::Unavailable { why: NOT_SET_UP.into() };
        }
        match run(job).await {
            Ok(outcome) => outcome,
            Err(error) => {
                tracing::warn!(task = job.task_id, %error, "the engineer lane failed");
                LaneOutcome::EnvBroken {
                    why: "The lane failed inside Anaya before the engineer finished.".into(),
                    cost_usd: 0.0,
                }
            }
        }
    }
}

fn cannot(why: impl Into<String>, cost_usd: f64) -> LaneOutcome {
    LaneOutcome::CannotDo {
        why: why.into(),
        cost_usd,
    }
}

fn broken(why: impl Into<String>, cost_usd: f64) -> LaneOutcome {
    LaneOutcome::EnvBroken {
        why: why.into(),
        cost_usd,
    }
}

fn unavailable(why: impl Into<String>) -> LaneOutcome {
    LaneOutcome::Unavailable { why: why.into() }
}

/// A runner failure as the task's outcome.
fn runner_outcome(error: RunnerError) -> LaneOutcome {
    match error {
        RunnerError::Busy => LaneOutcome::Wait {
            why: "The environment is busy with another step.".into(),
        },
        RunnerError::Disabled => unavailable(error.to_string()),
        RunnerError::InvalidRecipe(_) => unavailable(error.to_string()),
        error => broken(error.to_string(), 0.0),
    }
}

/// The session id: plain, unique per run of a task.
pub fn session_id(job: &LaneJob) -> String {
    format!("c{}-t{}-a{}", job.campaign_id, job.number, job.attempt)
}

/// The task's workspace slot on the runner.
pub fn slot(job: &LaneJob) -> String {
    format!("lane-{}", job.number)
}

/// The container's address and its network's gateway, from `podman inspect`'s networks JSON.
pub fn addresses(networks: &str, network: &str) -> Option<(String, String)> {
    let value: Value = serde_json::from_str(networks.trim()).ok()?;
    let map = value.as_object()?;
    let entry = map.get(network).or_else(|| map.values().next())?;
    let ip = entry["IPAddress"].as_str()?.to_owned();
    let gateway = entry["Gateway"].as_str()?.to_owned();
    (credproxy::valid_ip(&ip) && credproxy::valid_ip(&gateway)).then_some((ip, gateway))
}

/// The lockfiles' fingerprint, so dependencies install again only when they change.
pub fn deps_fingerprint(checkout: &Path) -> String {
    let mut digest = Sha256::new();
    for file in policy::DEPS_FILES {
        if let Ok(body) = std::fs::read(checkout.join(file)) {
            digest.update(file.as_bytes());
            digest.update([0]);
            digest.update(&body);
            digest.update([0]);
        }
    }
    hex::encode(digest.finalize())
}

/// The in-container step before a session: print the kit's stamp, then install dependencies
/// unless the marker already holds this fingerprint. Each install command passed the policy.
pub fn prepare_script(commands: &[Vec<String>], fingerprint: &str) -> String {
    let mut script = format!(
        "k=$(cat {AGENT_IN_CONTAINER}/{} 2>/dev/null); printf '{KIT_MARK} %s\\n' \"$k\"; \
         m=$(cat {DEPS_MARKER} 2>/dev/null); \
         if [ \"$m\" = '{fingerprint}' ]; then echo '{DEPS_MARK} fresh'; exit 0; fi; ",
        kit::STAMP
    );
    for argv in commands {
        let words: Vec<String> = argv.iter().map(|word| runner::ssh::quote(word)).collect();
        script.push_str(&format!("{} || exit $?; ", words.join(" ")));
    }
    script.push_str(&format!(
        "printf '%s' '{fingerprint}' > {DEPS_MARKER}; echo '{DEPS_MARK} installed'"
    ));
    script
}

fn mark<'a>(output: &'a str, mark: &str) -> Option<&'a str> {
    output
        .lines()
        .find_map(|line| line.trim().strip_prefix(mark))
        .map(str::trim)
}

fn write_session(dir: &Path, files: &[(String, String)], key: &str) -> Result<(), String> {
    let folder = dir.join(session::DIR);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).map_err(|error| format!("can't make the session folder: {error}"))?;
    for (name, body) in files {
        std::fs::write(folder.join(name), body).map_err(|error| format!("can't write {name}: {error}"))?;
    }
    let key_path = folder.join("session.key");
    std::fs::write(&key_path, key).map_err(|error| format!("can't write the session key: {error}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn clear_session(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir.join(session::DIR));
}

async fn run(job: &LaneJob) -> laravel::Result<LaneOutcome> {
    let config = config();
    let Some(repository) = Repository::find(job.repository_id).await? else {
        return Ok(unavailable("The mission's repository is gone."));
    };
    let Some(clone) = repository.local_path.clone().filter(|path| !path.trim().is_empty()) else {
        return Ok(unavailable(
            "The repository has no local checkout on this host. Set its folder on the repository screen.",
        ));
    };
    let clone = PathBuf::from(clone);

    // The environment first: a build in flight costs nothing.
    let env = runner::environment_for(Some(job.campaign_id), &repository).await?;
    let env = match runner::acquire(&env).await? {
        Ok(env) => env,
        Err(RunnerError::NotReady(EnvState::Failed)) => {
            return Ok(unavailable(format!(
                "The mission's build environment failed: {}",
                env.last_error.clone().unwrap_or_else(|| "no reason was kept".into())
            )));
        }
        Err(RunnerError::NotReady(_)) => {
            return Ok(match runner::arm(&env, None).await? {
                Ok(_) => LaneOutcome::Wait {
                    why: "The mission's build environment is being made.".into(),
                },
                Err(error) => runner_outcome(error),
            });
        }
        Err(error) => return Ok(runner_outcome(error)),
    };

    let gh = laravel::resolve::<dyn Gh>().await?;
    let seed = match gh.fetch_branch(&job.repo, &clone, &job.feature_branch).await {
        Ok(sha) => sha,
        Err(error) => return Ok(cannot(format!("The feature branch couldn't be fetched: {error}"), 0.0)),
    };
    let dir = checkout::dir(config.lanes_dir(), job.campaign_id, job.number);
    if let Err(why) = checkout::prepare(&clone, &dir, &seed).await {
        return Ok(cannot(format!("The task's checkout couldn't be made: {why}"), 0.0));
    }
    match runner::toolchain::guard(&env, &dir).await? {
        Ok(runner::toolchain::Verdict::Fits) => {}
        Ok(runner::toolchain::Verdict::Rebuilding(_)) => {
            return Ok(LaneOutcome::Wait {
                why: "The environment is moving to the toolchain the feature branch needs.".into(),
            });
        }
        Err(error) => return Ok(runner_outcome(error)),
    }

    let engine = runner::engine().await?;
    let container = container_name(&env.project, APP_SERVICE);
    if let Err(why) = install_kit(&*engine, &config, &container).await {
        return Ok(unavailable(why));
    }
    let slot = slot(job);
    let purpose = format!("campaign:{}", job.campaign_id);

    // The in-container repair step, and the kit stamp.
    let deps: Vec<Vec<String>> = policy::deps_commands(&dir)
        .into_iter()
        .filter(|argv| policy::blocks(&argv.join(" "), "/work").is_none())
        .collect();
    let script = prepare_script(&deps, &deps_fingerprint(&dir));
    let prepared = Command::new(
        slot.clone(),
        dir.to_string_lossy(),
        ["sh".to_owned(), "-c".to_owned(), script],
    )
    .timeout(DEPS_TIMEOUT)
    .purpose(purpose.clone())
    .read_only();
    let (_, output) = match runner::run_output(&env, &prepared).await? {
        Ok(done) => done,
        Err(error) => return Ok(runner_outcome(error)),
    };
    let expected = kit::expected(&config).unwrap_or_default();
    if mark(&output.stdout, KIT_MARK) != Some(expected.as_str()) {
        return Ok(unavailable(
            "The engineer kit on the runner doesn't match this version of Anaya. Run `missions:engineer-kit`.",
        ));
    }
    if !output.successful() || mark(&output.stdout, DEPS_MARK).is_none() {
        return Ok(broken(
            format!(
                "Installing the dependencies failed (exit {}): {}",
                output.exit_code,
                crate::campaigns::clip(&runner::executor::tail(&output.output()), 1500)
            ),
            0.0,
        ));
    }

    // The session's credential: a proxy key for this run alone.
    let inspected = engine
        .podman(
            &[
                "inspect".into(),
                "--format".into(),
                "{{json .NetworkSettings.Networks}}".into(),
                container.clone(),
            ],
            None,
            60,
        )
        .await;
    let Some((ip, gateway)) = inspected
        .ok()
        .filter(|result| result.successful())
        .and_then(|result| addresses(&result.stdout, &env.project))
    else {
        return Ok(broken("The lane couldn't read the app container's address.", 0.0));
    };
    let claude_config = laravel::config().section::<Claude>().clone();
    let (route, _) = claude::billing::route(&claude_config).await?;
    let (route, credential) = match (route, claude_config.api_key(), claude_config.oauth_token()) {
        (Route::Api, Some(key), _) => (credproxy::Route::Api, key.to_owned()),
        (_, _, Some(token)) => (credproxy::Route::Subscription, token.to_owned()),
        (_, Some(key), None) => (credproxy::Route::Api, key.to_owned()),
        _ => return Ok(unavailable("Claude has no API key or subscription token set.")),
    };
    let wall = (u64::from(job.minutes) * 60).saturating_sub(WALL_MARGIN).max(300);
    let id = session_id(job);
    let expires = laravel::now().timestamp().as_second() + wall as i64 + 300;
    let key = match credproxy::issue(&*engine, route, &credential, &ip, expires, &id).await {
        Ok(key) => key,
        Err(why) => return Ok(unavailable(why)),
    };
    let model = config
        .model()
        .map(str::to_owned)
        .unwrap_or_else(|| claude_config.model_sonnet.clone());
    let plan = session::Session {
        id: id.clone(),
        model,
        effort: config.effort().to_owned(),
        budget_usd: job.budget_usd,
        wall_seconds: wall,
        route: route.key().into(),
        credproxy: format!("{gateway}:{}", config.credproxy_port),
        max_stream: config.max_log_mb.max(1) * 1024 * 1024,
    };
    let files = match session::files(job, &plan) {
        Ok(files) => files,
        Err(why) => {
            credproxy::revoke(&*engine, &id).await;
            return Ok(unavailable(why));
        }
    };
    if let Err(why) = write_session(&dir, &files, &key) {
        credproxy::revoke(&*engine, &id).await;
        clear_session(&dir);
        return Ok(broken(why, 0.0));
    }

    let command = Command::new(
        slot.clone(),
        dir.to_string_lossy(),
        ["sh".to_owned(), format!("{AGENT_IN_CONTAINER}/anaya-session.sh")],
    )
    .timeout(wall + 120)
    .purpose(purpose.clone());
    let ran = runner::run_output(&env, &command).await;
    credproxy::revoke(&*engine, &id).await;
    clear_session(&dir);
    let (_, output) = match ran? {
        Ok(done) => done,
        Err(error) => return Ok(runner_outcome(error)),
    };
    finish(
        job,
        &env,
        &dir,
        &slot,
        &purpose,
        &config,
        &*gh,
        &output.stdout,
        &output.stderr,
    )
    .await
}

/// Copies the kit into the container, fresh: whatever an earlier session left there is gone.
async fn install_kit(engine: &dyn Engine, config: &Engineer, container: &str) -> Result<(), String> {
    let version = config.cli_version().unwrap_or_default();
    let remove = engine
        .podman(
            &[
                "exec".into(),
                container.to_owned(),
                "rm".into(),
                "-rf".into(),
                AGENT_IN_CONTAINER.into(),
            ],
            None,
            60,
        )
        .await;
    let copy = engine
        .podman(
            &[
                "cp".into(),
                format!("{}/.", agent_dir(version)),
                format!("{container}:{AGENT_IN_CONTAINER}"),
            ],
            None,
            300,
        )
        .await;
    match (remove, copy) {
        (Ok(_), Ok(result)) if result.successful() => Ok(()),
        _ => Err("The engineer kit couldn't be copied into the environment. Run `missions:engineer-kit`.".into()),
    }
}

/// Reads the session back and turns it into the task's outcome: checked, committed and pushed.
#[allow(clippy::too_many_arguments)]
async fn finish(
    job: &LaneJob,
    env: &RunnerEnvironment,
    dir: &Path,
    slot: &str,
    purpose: &str,
    config: &Engineer,
    gh: &dyn Gh,
    stdout: &str,
    stderr: &str,
) -> laravel::Result<LaneOutcome> {
    let parsed = stream::parse(stdout);
    let cost = parsed.cost_usd;
    let root = format!("/work/{slot}");
    let violations = stream::violations(&parsed, &root);
    if let Some((command, reason)) = violations.first() {
        checkout::discard(dir).await;
        return Ok(cannot(
            format!(
                "The engineer ran a command the policy forbids, so its work was thrown away: `{}` ({reason}).",
                crate::campaigns::clip(command, 200)
            ),
            cost,
        ));
    }
    if let Some(reason) = parsed.fail.clone() {
        return Ok(broken(format!("The session couldn't start: {reason}."), cost));
    }
    let Some(exit) = parsed.exit else {
        checkout::discard(dir).await;
        return Ok(cannot(
            "The session's output was cut before it ended, so it couldn't be checked against the command policy.",
            cost,
        ));
    };
    if parsed.error.is_some() {
        match stream::stop(&parsed, stderr) {
            stream::Stop::Budget => return Ok(LaneOutcome::Budget { cost_usd: cost }),
            stream::Stop::Limit => return Ok(LaneOutcome::Limit { until: None }),
            stream::Stop::Credential => {
                return Ok(unavailable(
                    "Claude refused the session's credential. Check Settings, Claude.",
                ));
            }
            stream::Stop::Other => {}
        }
    }
    if matches!(exit, 124 | 137) {
        return Ok(cannot(
            format!("The session ran out of its {} minutes.", job.minutes),
            cost,
        ));
    }
    let Some(answer) = parsed.answer.clone() else {
        let why = parsed
            .error
            .map(|(_, text)| text)
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| format!("The session ended (exit {exit}) without its result object."));
        return Ok(cannot(why, cost));
    };
    match answer.status.as_str() {
        "question" if !answer.question.is_empty() => {
            return Ok(LaneOutcome::Question {
                text: answer.question,
                cost_usd: cost,
            });
        }
        "cannot_do" => {
            return Ok(cannot(
                nonempty(&answer.reason, "The engineer couldn't do the task."),
                cost,
            ));
        }
        "env_broken" => {
            return Ok(broken(
                nonempty(&answer.reason, "The engineer found the environment broken."),
                cost,
            ));
        }
        "done" => {}
        _ => return Ok(cannot("The engineer asked a question but left it blank.", cost)),
    }

    let summary = crate::campaigns::clip(&answer.summary, 6000);
    if job.kind == TaskKind::Investigation {
        checkout::discard(dir).await;
        let head = checkout::head(dir).await.unwrap_or_default();
        return Ok(LaneOutcome::Done {
            head_sha: head,
            result: LaneResult {
                files: Vec::new(),
                tests: Tests::default(),
                summary,
            },
            cost_usd: cost,
        });
    }
    let files = match checkout::stage(dir).await {
        Ok(files) => files,
        Err(why) => {
            checkout::discard(dir).await;
            return Ok(cannot(why, cost));
        }
    };
    if files.is_empty() {
        return Ok(cannot("The engineer said it was done but changed nothing.", cost));
    }
    let (tests, note) = retest(env, dir, slot, purpose, config, &answer).await?;
    let head = match checkout::commit(dir, &checkout::message(job.number, &job.title, &summary)).await {
        Ok(head) => head,
        Err(why) => return Ok(cannot(format!("Anaya couldn't commit the change: {why}"), cost)),
    };
    if let Err(error) = gh.push_branch(&job.repo, dir, &head, &job.branch).await {
        return Ok(cannot(format!("Anaya couldn't push the task's branch: {error}"), cost));
    }
    let summary = match note {
        Some(note) => format!("{summary}\n\n{note}"),
        None => summary,
    };
    Ok(LaneOutcome::Done {
        head_sha: head,
        result: LaneResult { files, tests, summary },
        cost_usd: cost,
    })
}

fn nonempty(text: &str, fallback: &str) -> String {
    if text.trim().is_empty() {
        fallback.to_owned()
    } else {
        crate::campaigns::clip(text, 2000)
    }
}

fn mode(word: &str) -> TestMode {
    match word {
        "full" => TestMode::Full,
        "related" => TestMode::Related,
        "compile" => TestMode::Compile,
        _ => TestMode::None,
    }
}

/// The lane's own re-run of the engineer's test command. A full or related claim counts only
/// when the command is a plain test runner and passes here; a failure is blamed on the task.
async fn retest(
    env: &RunnerEnvironment,
    dir: &Path,
    slot: &str,
    purpose: &str,
    config: &Engineer,
    answer: &stream::Answer,
) -> laravel::Result<(Tests, Option<String>)> {
    let claimed = mode(&answer.tests_mode);
    if !matches!(claimed, TestMode::Full | TestMode::Related) {
        return Ok((
            Tests {
                mode: claimed,
                ..Tests::default()
            },
            None,
        ));
    }
    let argv = match policy::test_argv(&answer.tests_command, &format!("/work/{slot}")) {
        Ok(argv) => argv,
        Err(why) => return Ok((Tests::default(), Some(format!("Anaya didn't re-run the tests: {why}")))),
    };
    let command = Command::new(slot.to_owned(), dir.to_string_lossy(), argv)
        .timeout(config.test_timeout.max(60))
        .purpose(purpose.to_owned())
        .read_only();
    Ok(match runner::run(env, &command).await? {
        Ok(run) if run.exit_code == Some(0) => (
            Tests {
                mode: claimed,
                ..Tests::default()
            },
            None,
        ),
        Ok(_) => (
            Tests {
                mode: claimed,
                failed: vec![answer.tests_command.clone()],
                known: Vec::new(),
            },
            None,
        ),
        Err(error) => (
            Tests::default(),
            Some(format!("Anaya couldn't re-run the tests: {error}")),
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_container_address_comes_from_its_network() {
        let json = r#"{"anaya-c3-example-app":{"IPAddress":"10.89.3.7","Gateway":"10.89.3.1"}}"#;
        assert_eq!(
            addresses(json, "anaya-c3-example-app"),
            Some(("10.89.3.7".into(), "10.89.3.1".into()))
        );
        assert_eq!(addresses(r#"{"x":{"IPAddress":"","Gateway":""}}"#, "x"), None);
        assert_eq!(addresses("not json", "x"), None);
    }

    #[test]
    fn the_prepare_step_installs_only_when_the_lockfiles_change() {
        let commands = vec![vec!["composer".to_owned(), "install".to_owned()]];
        let script = prepare_script(&commands, "abc");
        assert!(script.starts_with("k=$(cat /anaya-agent/kit.version"));
        assert!(script.contains(
            "if [ \"$m\" = 'abc' ]; then echo '@@DEPS@@ fresh'; exit 0; fi; 'composer' 'install' || exit $?;"
        ));
        assert!(script.ends_with("echo '@@DEPS@@ installed'"));
        assert_eq!(mark("@@KIT@@ 12ab\n@@DEPS@@ fresh\n", KIT_MARK), Some("12ab"));
    }

    #[test]
    fn runner_refusals_map_to_outcomes() {
        assert!(matches!(runner_outcome(RunnerError::Busy), LaneOutcome::Wait { .. }));
        assert!(matches!(
            runner_outcome(RunnerError::Disabled),
            LaneOutcome::Unavailable { .. }
        ));
        assert!(matches!(
            runner_outcome(RunnerError::Unreachable("x".into())),
            LaneOutcome::EnvBroken { .. }
        ));
    }
}
