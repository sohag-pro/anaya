//! Prompts: each agent's versioned prompt, its on and off switch and its model. [`resolve`] is the
//! one reader every review call goes through, so what the Prompts screen sets is what runs.

use laravel::model::{create, update};
use laravel::time::Timestamp;

use crate::claude::Model;
use crate::models::{PromptEvent, PromptSource, PromptVersion, Specialist};

/// The models an override may pick.
pub const MODELS: &[&str] = &["opus", "sonnet", "haiku"];

/// What a call uses for one agent right now.
#[derive(Clone, Debug)]
pub struct Resolved {
    pub specialist: Specialist,
    pub prompt: String,
    pub version_id: Option<u64>,
    pub model_key: String,
}

impl Resolved {
    pub fn model(&self) -> Model {
        model(&self.model_key)
    }
}

pub fn model(key: &str) -> Model {
    match key {
        "opus" => Model::Opus,
        "haiku" => Model::Haiku,
        _ => Model::Sonnet,
    }
}

pub async fn find(key: &str) -> laravel::Result<Option<Specialist>> {
    Specialist::query()
        .filter(Specialist::key.eq(key.to_owned()))
        .first()
        .await
}

/// Every agent in screen order.
pub async fn all() -> laravel::Result<Vec<Specialist>> {
    let mut agents = Specialist::query().get().await?;
    agents.sort_by_key(|agent| (agent.position, agent.id));
    Ok(agents)
}

pub async fn active_version(specialist_id: u64) -> laravel::Result<Option<PromptVersion>> {
    PromptVersion::query()
        .filter(PromptVersion::specialist_id.eq(specialist_id))
        .filter(PromptVersion::active.eq(true))
        .first()
        .await
}

/// The active prompt and the model for an agent. `None` when the agent is unknown.
pub async fn resolve(key: &str) -> laravel::Result<Option<Resolved>> {
    let Some(specialist) = find(key).await? else {
        return Ok(None);
    };
    let version = active_version(specialist.id).await?;
    let prompt = match &version {
        Some(version) => version.body.clone(),
        None => crate::reviews::roster::ROSTER
            .iter()
            .find(|agent| agent.key == key)
            .map(|agent| agent.prompt.to_owned())
            .unwrap_or_else(|| format!("Review the pull request as the {} specialist.", specialist.name)),
    };
    let model_key = specialist.model_key().to_owned();
    Ok(Some(Resolved {
        specialist,
        prompt,
        version_id: version.map(|version| version.id),
        model_key,
    }))
}

pub async fn versions(specialist_id: u64) -> laravel::Result<Vec<PromptVersion>> {
    let mut versions = PromptVersion::query()
        .filter(PromptVersion::specialist_id.eq(specialist_id))
        .get()
        .await?;
    versions.sort_by_key(|version| std::cmp::Reverse(version.version));
    Ok(versions)
}

pub async fn events(specialist_id: u64, limit: usize) -> laravel::Result<Vec<PromptEvent>> {
    let mut events = PromptEvent::query()
        .filter(PromptEvent::specialist_id.eq(specialist_id))
        .get()
        .await?;
    events.sort_by_key(|event| std::cmp::Reverse((event.created_at, event.id)));
    events.truncate(limit);
    Ok(events)
}

async fn log(specialist_id: u64, version_id: Option<u64>, event: &str, detail: Option<String>) -> laravel::Result<()> {
    create!(PromptEvent {
        specialist_id: specialist_id,
        prompt_version_id: version_id,
        event: event,
        detail: detail,
    })
    .await?;
    Ok(())
}

/// Saves a new version, inactive, numbered after the newest.
pub async fn add_version(specialist: &Specialist, body: &str, notes: Option<String>) -> laravel::Result<PromptVersion> {
    let next = versions(specialist.id)
        .await?
        .first()
        .map(|version| version.version + 1)
        .unwrap_or(1);
    let version = create!(PromptVersion {
        specialist_id: specialist.id,
        version: next,
        body: body.trim().to_owned(),
        active: false,
        source: PromptSource::Manual,
        notes: notes,
    })
    .await?;
    log(
        specialist.id,
        Some(version.id),
        "created",
        Some(format!("Version {next} saved.")),
    )
    .await?;
    Ok(version)
}

/// Makes one version the agent's only active one.
pub async fn activate(specialist: &Specialist, version: &PromptVersion) -> laravel::Result<()> {
    let previous = active_version(specialist.id).await?;
    update!(PromptVersion::query()
        .filter(PromptVersion::specialist_id.eq(specialist.id))
        .filter(PromptVersion::id.ne(version.id)) {
        active: false,
    })
    .await?;
    let mut version = version.clone();
    update!(version {
        active: true,
        activated_at: Some(Timestamp::now()),
    })
    .await?;
    let detail = match previous {
        Some(previous) if previous.id != version.id => {
            format!("Version {} replaces version {}.", version.version, previous.version)
        }
        _ => format!("Version {} is active.", version.version),
    };
    log(specialist.id, Some(version.id), "activated", Some(detail)).await?;
    crate::live::touch(&["reviews"]).await;
    Ok(())
}

pub async fn set_enabled(specialist: &mut Specialist, enabled: bool) -> laravel::Result<()> {
    if specialist.enabled == enabled {
        return Ok(());
    }
    update!(specialist { enabled: enabled }).await?;
    let event = if enabled { "enabled" } else { "disabled" };
    log(specialist.id, None, event, None).await
}

/// Sets the model override; `None` or the default clears it.
pub async fn set_model(specialist: &mut Specialist, model: Option<&str>) -> laravel::Result<()> {
    let chosen = model
        .filter(|model| *model != specialist.default_model)
        .map(str::to_owned);
    if specialist.model_override == chosen {
        return Ok(());
    }
    update!(specialist {
        model_override: chosen.clone()
    })
    .await?;
    let detail = match &chosen {
        Some(model) => format!("Runs on {model}."),
        None => format!("Back to the default, {}.", specialist.default_model),
    };
    log(specialist.id, None, "model", Some(detail)).await
}
