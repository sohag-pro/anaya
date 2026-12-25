//! The toolchain guard: when a checkout's manifests need another PHP minor or Node major than the
//! environment was built with (composer.json moved to `^8.3` on an 8.1 environment, say), the
//! recipe is moved to that toolchain without Claude, validated and built again. The old recipe is
//! kept as `previous_recipe`. Callers see [`RunnerError::Busy`] until the rebuild is done.

use std::path::Path;

use laravel::db::Json;
use laravel::model::update;

use super::environments;
use super::recipe::Toolchain;
use super::{RunnerError, generator, validator};
use crate::models::{EnvState, RunnerEnvironment};

/// What to do about a checkout's toolchain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The environment already fits.
    Fits,
    /// The recipe was moved to the new toolchain and a rebuild is queued.
    Rebuilding(Toolchain),
}

/// Checks `checkout` against the environment's built toolchain and queues a rebuild when it no
/// longer fits.
pub async fn guard(env: &RunnerEnvironment, checkout: &Path) -> laravel::Result<Result<Verdict, RunnerError>> {
    let Some(env) = RunnerEnvironment::find(env.id).await? else {
        return Ok(Err(RunnerError::Fault("The environment is gone.".into())));
    };
    if !matches!(env.state, EnvState::Ready | EnvState::Stopped) {
        return Ok(Ok(Verdict::Fits));
    }
    let Some(recipe) = env.built_recipe() else {
        return Ok(Ok(Verdict::Fits));
    };
    let change = generator::toolchain_change(checkout, &recipe.toolchain);
    if change.php.is_none() && change.node.is_none() {
        return Ok(Ok(Verdict::Fits));
    }
    let Some(moved) = generator::with_toolchain(&recipe, &change) else {
        return Ok(Err(RunnerError::InvalidRecipe(format!(
            "the checkout needs {} and the recipe has no base image line to change. Update .anaya/Dockerfile.",
            needs(&change)
        ))));
    };
    if let Err(error) = validator::check_recipe(&moved) {
        return Ok(Err(RunnerError::InvalidRecipe(error)));
    }
    let from = env.state;
    let mut env = env;
    update!(env {
        previous_recipe: env.recipe.clone(),
        recipe: Some(Json(moved)),
        repair_attempts: 0,
    })
    .await?;
    if !environments::requeue(&env, from).await? {
        return Ok(Err(RunnerError::Busy));
    }
    Ok(Ok(Verdict::Rebuilding(change)))
}

fn needs(change: &Toolchain) -> String {
    let mut parts = Vec::new();
    if let Some(php) = &change.php {
        parts.push(format!("PHP {php}"));
    }
    if let Some(node) = &change.node {
        parts.push(format!("Node {node}"));
    }
    parts.join(" and ")
}
