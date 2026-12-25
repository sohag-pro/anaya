//! One repair route for a broken build: a single read-only Claude call per attempt, on a
//! throwaway snapshot of the checkout's tracked files, that answers with a new Dockerfile or
//! compose file, or gives up. The new recipe is validated like any other, stored with source
//! `repaired` and built again. At most [`MAX_ATTEMPTS`] attempts per arming.
//!
//! The model sees the failing stage, the clipped output or container logs, the recipe, the
//! detected toolchain and only the key names of `.env.example`. Repairs never run commands in a
//! container; Campaigns may add that later under their own command policy.

use std::path::{Path, PathBuf};
use std::time::Duration;

use laravel::db::Json;
use laravel::model::update;
use laravel::process::Process;
use serde::Deserialize;
use serde_json::json;

use super::environments::{self, Failure};
use super::recipe::Recipe;
use super::{generator, validator};
use crate::claude::{self, Mode, PlannerRun, Purpose};
use crate::models::{EnvState, RecipeSource, RunnerEnvironment};

pub const MAX_ATTEMPTS: i32 = 3;
pub const BUDGET_USD: f64 = 1.50;
/// Seconds one repair call may take.
pub const TIMEOUT: u64 = 540;
pub const MAX_DIAGNOSIS: usize = 4000;
/// Bytes a new Dockerfile and compose file may hold together.
pub const MAX_RECIPE_BYTES: usize = 64 * 1024;

const PROMPT: &str = include_str!("../../resources/runner/repair.md");

/// What the model answered.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Plan {
    #[serde(default)]
    pub diagnosis: String,
    pub dockerfile: Option<String>,
    pub compose: Option<String>,
    pub give_up: Option<String>,
}

/// Reads the model's reply: one JSON object, code fences or stray prose around it tolerated.
pub fn parse(reply: &str) -> Result<Plan, String> {
    let start = reply.find('{').ok_or("The repair answered without a JSON object.")?;
    let end = reply.rfind('}').ok_or("The repair answered without a JSON object.")?;
    if end < start {
        return Err("The repair answered without a JSON object.".into());
    }
    let mut plan: Plan = serde_json::from_str(&reply[start..=end])
        .map_err(|error| format!("The repair's answer isn't valid: {error}"))?;
    plan.diagnosis = plan.diagnosis.trim().to_owned();
    if plan.diagnosis.is_empty() {
        return Err("The repair gave no diagnosis.".into());
    }
    plan.diagnosis = super::ssh::clip(&plan.diagnosis, MAX_DIAGNOSIS);
    let blank = |text: &Option<String>| text.as_deref().is_none_or(|text| text.trim().is_empty());
    if blank(&plan.dockerfile) {
        plan.dockerfile = None;
    }
    if blank(&plan.compose) {
        plan.compose = None;
    }
    if blank(&plan.give_up) {
        plan.give_up = None;
    }
    let size = plan.dockerfile.as_ref().map_or(0, String::len) + plan.compose.as_ref().map_or(0, String::len);
    if size > MAX_RECIPE_BYTES {
        return Err("The repaired recipe is larger than 64 KB.".into());
    }
    if plan.give_up.is_none() && plan.dockerfile.is_none() && plan.compose.is_none() {
        return Err("The repair changed nothing.".into());
    }
    Ok(plan)
}

/// The recipe with the plan's files swapped in.
pub fn apply(recipe: &Recipe, plan: &Plan) -> Recipe {
    let dockerfile = plan.dockerfile.as_deref().unwrap_or(&recipe.dockerfile);
    let compose = plan.compose.as_deref().unwrap_or(&recipe.compose);
    let mut repaired = Recipe::from_text(dockerfile, compose, "", RecipeSource::Repaired);
    repaired.readme = generator::readme(&repaired.toolchain, &repaired.services, RecipeSource::Repaired);
    repaired
}

/// The key names of `.env.example`, never its values.
pub fn env_keys(checkout: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(checkout.join(".env.example")) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| {
            let line = line.trim().trim_start_matches("export ").trim();
            if line.starts_with('#') {
                return None;
            }
            let (key, _) = line.split_once('=')?;
            let key = key.trim();
            (!key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).then(|| key.to_owned())
        })
        .collect()
}

pub fn context(env: &RunnerEnvironment, recipe: &Recipe, failure: &Failure, keys: &[String]) -> String {
    json!({
        "stage": failure.stage,
        "message": failure.message,
        "output": failure.output,
        "recipe": { "dockerfile": recipe.dockerfile, "compose": recipe.compose, "source": recipe.source },
        "toolchain": recipe.toolchain,
        "env_example_keys": keys,
        "attempts_so_far": env.repair_attempts,
        "last_diagnosis": env.last_error,
    })
    .to_string()
}

/// A snapshot of the checkout's tracked files in a temporary folder, removed when dropped.
struct Snapshot(PathBuf);

impl Drop for Snapshot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn snapshot(checkout: &str, id: u64) -> std::io::Result<Snapshot> {
    let root = laravel::config()
        .app
        .storage_path(format!("app/runner-repair/{id}-{}", laravel::str::random(12)));
    std::fs::create_dir_all(&root)?;
    let snapshot = Snapshot(root.clone());
    let tar = root.with_extension("tar");
    let archive = Process::new([
        "git".to_owned(),
        "-C".to_owned(),
        checkout.to_owned(),
        "archive".to_owned(),
        "--format=tar".to_owned(),
        "-o".to_owned(),
        tar.to_string_lossy().into_owned(),
        "HEAD".to_owned(),
    ])
    .timeout(Duration::from_secs(60))
    .run()
    .await;
    if archive.is_ok_and(|result| result.successful()) && tar.is_file() {
        let _ = Process::new([
            "tar".to_owned(),
            "-xf".to_owned(),
            tar.to_string_lossy().into_owned(),
            "-C".to_owned(),
            root.to_string_lossy().into_owned(),
        ])
        .timeout(Duration::from_secs(60))
        .run()
        .await;
    }
    let _ = std::fs::remove_file(&tar);
    Ok(snapshot)
}

/// Runs one repair attempt on an environment in `repairing`. Called by the repair job.
pub async fn repair(id: u64, failure: &Failure) -> laravel::Result<()> {
    let Some(env) = RunnerEnvironment::find(id).await? else {
        return Ok(());
    };
    if env.state != EnvState::Repairing {
        return Ok(());
    }
    match attempt(&env, failure).await? {
        Ok(recipe) => {
            let mut env = env;
            update!(env {
                previous_recipe: env.recipe.clone(),
                recipe: Some(Json(recipe)),
                repair_attempts += 1,
            })
            .await?;
            if !environments::requeue(&env, EnvState::Repairing).await? {
                tracing::warn!(
                    environment = id,
                    "repaired environment changed state before its rebuild"
                );
            }
            Ok(())
        }
        Err(why) => {
            let mut env = env;
            update!(env {
                repair_attempts += 1,
            })
            .await?;
            let message = format!("{} The repair stopped: {why}", failure.message);
            environments::mark_failed(&env, &message).await?;
            environments::admit_next().await
        }
    }
}

async fn attempt(env: &RunnerEnvironment, failure: &Failure) -> laravel::Result<Result<Recipe, String>> {
    let Some(recipe) = env.built_recipe() else {
        return Ok(Err("there is no recipe to repair".into()));
    };
    let Some(checkout) = env.checkout.clone() else {
        return Ok(Err("there is no checkout to read".into()));
    };
    let snapshot = match snapshot(&checkout, env.id).await {
        Ok(snapshot) => snapshot,
        Err(error) => return Ok(Err(format!("the checkout couldn't be copied: {error}"))),
    };
    let keys = env_keys(Path::new(&checkout));
    let reply = claude::call(Purpose::EnvRepair)
        .system(PROMPT)
        .prompt("Repair this environment. Reply with the JSON object only.")
        .context(context(env, &recipe, failure, &keys))
        .mode(Mode::Planner(PlannerRun {
            cwd: snapshot.0.clone(),
            add_dirs: Vec::new(),
            deny: vec![".env".into(), ".env.*".into()],
            budget_usd: BUDGET_USD,
        }))
        .reference(format!("runner:env:{}", env.id))
        .timeout(TIMEOUT)
        .send()
        .await;
    drop(snapshot);
    let reply = match reply {
        Ok(reply) => reply,
        Err(error) => return Ok(Err(error.to_string())),
    };
    let plan = match parse(&reply.text) {
        Ok(plan) => plan,
        Err(error) => return Ok(Err(error)),
    };
    if let Some(reason) = plan.give_up {
        return Ok(Err(format!("{} {}", plan.diagnosis, reason.trim())));
    }
    let repaired = apply(&recipe, &plan);
    if repaired.hash() == recipe.hash() {
        return Ok(Err("the repair proposed the same recipe".into()));
    }
    if let Err(error) = validator::check_recipe(&repaired) {
        return Ok(Err(format!("its recipe was refused: {error}")));
    }
    Ok(Ok(repaired))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fenced_json() {
        let plan = parse("```json\n{\"diagnosis\": \"no zip\", \"dockerfile\": \"FROM x\"}\n```").unwrap();
        assert_eq!(plan.diagnosis, "no zip");
        assert_eq!(plan.dockerfile.as_deref(), Some("FROM x"));
        assert_eq!(plan.compose, None);
    }

    #[test]
    fn refuses_empty_or_oversized_plans() {
        assert!(parse("no json here").is_err());
        assert!(parse("{\"dockerfile\": \"FROM x\"}").is_err());
        assert!(parse("{\"diagnosis\": \"fine\"}").is_err());
        let huge = format!(
            "{{\"diagnosis\": \"d\", \"compose\": \"{}\"}}",
            "a".repeat(MAX_RECIPE_BYTES + 1)
        );
        assert!(parse(&huge).is_err());
        let gave_up = parse("{\"diagnosis\": \"a test fails\", \"give_up\": \"not the environment\"}").unwrap();
        assert_eq!(gave_up.give_up.as_deref(), Some("not the environment"));
    }

    #[test]
    fn reads_only_env_key_names() {
        let dir = std::env::temp_dir().join(format!("anaya-env-keys-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(".env.example"),
            "# app\nAPP_KEY=secret\nexport DB_HOST=127.0.0.1\nbad line\n",
        )
        .unwrap();
        assert_eq!(env_keys(&dir), vec!["APP_KEY", "DB_HOST"]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
