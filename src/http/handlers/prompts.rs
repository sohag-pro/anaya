//! The Prompts screen, under Reviews: every agent with its switch, its model and its prompt
//! versions, and the owner's edits to them.

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use laravel::validation::{InvalidInput, Sometimes, ValidRequest};
use serde_json::{Value, json};

use crate::models::{AgentKind, PromptVersion, ReviewRun, Specialist};
use crate::reviews::prompts;

fn agent_json(agent: &Specialist, runs: &[ReviewRun]) -> Value {
    let mine: Vec<&ReviewRun> = runs.iter().filter(|run| run.specialist == agent.key).collect();
    json!({
        "key": agent.key,
        "name": agent.name,
        "description": agent.description,
        "kind": agent.kind,
        "defaultModel": agent.default_model,
        "modelOverride": agent.model_override,
        "model": agent.model_key(),
        "wholePr": agent.whole_pr,
        "alwaysRun": agent.always_run,
        "enabled": agent.enabled,
        "runs": mine.len(),
        "failed": mine.iter().filter(|run| matches!(run.status, crate::models::ReviewRunStatus::Failed)).count(),
        "findings": mine.iter().map(|run| i64::from(run.finding_count)).sum::<i64>(),
        "costUsd": mine.iter().map(|run| run.cost_usd).sum::<f64>(),
    })
}

fn version_json(version: &PromptVersion) -> Value {
    json!({
        "id": version.id,
        "version": version.version,
        "body": version.body,
        "active": version.active,
        "source": version.source,
        "notes": version.notes,
        "activatedAt": version.activated_at,
        "createdAt": version.created_at,
    })
}

async fn agent(key: &str) -> laravel::Result<Specialist> {
    match prompts::find(key).await? {
        Some(agent) => Ok(agent),
        None => laravel::abort!(404),
    }
}

async fn render(selected: Option<String>) -> laravel::Result<Page> {
    let agents = prompts::all().await?;
    let since = Timestamp::now() - (30 * 24).hours();
    let runs = ReviewRun::query().filter(ReviewRun::created_at.ge(since)).get().await?;
    let current = selected
        .and_then(|key| agents.iter().find(|agent| agent.key == key).cloned())
        .or_else(|| agents.iter().find(|agent| agent.kind == AgentKind::Triage).cloned())
        .or_else(|| agents.first().cloned());
    let (versions, events) = match &current {
        Some(agent) => (prompts::versions(agent.id).await?, prompts::events(agent.id, 20).await?),
        None => (Vec::new(), Vec::new()),
    };
    Ok(inertia::render(
        "Reviews/Prompts",
        props! {
            agents => agents.iter().map(|agent| agent_json(agent, &runs)).collect::<Vec<_>>(),
            selected => current.as_ref().map(|agent| agent.key.clone()),
            versions => versions.iter().map(version_json).collect::<Vec<_>>(),
            events => events.iter().map(|event| json!({
                "id": event.id,
                "event": event.event,
                "detail": event.detail,
                "at": event.created_at,
            })).collect::<Vec<_>>(),
            models => prompts::MODELS,
        },
    ))
}

/// `GET /reviews/prompts`.
pub async fn index() -> laravel::Result<Page> {
    render(None).await
}

/// `GET /reviews/prompts/{key}`.
pub async fn show(Params(key): Params<String>) -> laravel::Result<Page> {
    agent(&key).await?;
    render(Some(key)).await
}

#[laravel::input]
#[validate(authenticated)]
pub struct AgentForm {
    enabled: Sometimes<bool>,
    /// opus, sonnet or haiku, or blank for the default.
    model: Sometimes<Option<String>>,
}

/// `PUT /reviews/prompts/{key}`: turns the agent on or off, or sets its model.
pub async fn update(Params(key): Params<String>, form: ValidRequest<AgentForm>) -> laravel::Result<Redirect> {
    let mut agent = agent(&key).await?;
    if let Some(model) = form.model.present() {
        let model = model
            .as_deref()
            .map(str::trim)
            .filter(|model| !model.is_empty() && *model != "default");
        if let Some(model) = model
            && !prompts::MODELS.contains(&model)
        {
            let mut errors = InvalidInput::new();
            errors.add("model", "Choose opus, sonnet, haiku or the default.");
            return Err(errors.into());
        }
        prompts::set_model(&mut agent, model).await?;
    }
    if let Some(enabled) = form.enabled.present() {
        if !enabled && agent.always_run {
            return Ok(Redirect::back().with(
                "error",
                format!("{} always runs, so it can't be turned off.", agent.name),
            ));
        }
        prompts::set_enabled(&mut agent, *enabled).await?;
    }
    Ok(Redirect::back().with("status", "Saved."))
}

#[laravel::input]
#[validate(authenticated)]
pub struct VersionForm {
    #[validate(required.message("Write the prompt."), max_length(40000))]
    body: String,
    #[validate(max_length(500))]
    notes: Option<String>,
    /// Make it the active version straight away.
    activate: Option<bool>,
}

/// `POST /reviews/prompts/{key}/versions`: saves a new version.
pub async fn store_version(Params(key): Params<String>, form: ValidRequest<VersionForm>) -> laravel::Result<Redirect> {
    let agent = agent(&key).await?;
    if form.body.trim().len() < 20 {
        let mut errors = InvalidInput::new();
        errors.add("body", "A prompt needs at least a sentence or two.");
        return Err(errors.into());
    }
    let notes = form
        .notes
        .clone()
        .map(|notes| notes.trim().to_owned())
        .filter(|notes| !notes.is_empty());
    let version = prompts::add_version(&agent, &form.body, notes).await?;
    if form.activate.unwrap_or(false) {
        prompts::activate(&agent, &version).await?;
        return Ok(Redirect::back().with("status", format!("Version {} saved and active.", version.version)));
    }
    Ok(Redirect::back().with("status", format!("Version {} saved.", version.version)))
}

/// `POST /reviews/prompts/{key}/versions/{id}/activate`.
pub async fn activate(Params((key, id)): Params<(String, u64)>) -> laravel::Result<Redirect> {
    let agent = agent(&key).await?;
    let Some(version) = PromptVersion::query()
        .filter(PromptVersion::id.eq(id))
        .filter(PromptVersion::specialist_id.eq(agent.id))
        .first()
        .await?
    else {
        laravel::abort!(404)
    };
    prompts::activate(&agent, &version).await?;
    Ok(Redirect::back().with("status", format!("Version {} is active.", version.version)))
}
