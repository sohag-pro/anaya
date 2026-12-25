//! The Repositories screen: the shared list Reviews and Campaigns work on, a sync with GitHub,
//! adding one by name, and each repository's checkout, behaviour and lessons.

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::{InvalidInput, Sometimes, ValidRequest};
use serde_json::{Value, json};

use crate::github::{self, Gh};
use crate::models::{CliTrust, IssueComments, RepoLesson, Repository};
use crate::repositories::{self, SyncRepositories, lessons};

fn repository_json(repo: &Repository) -> Value {
    json!({
        "id": repo.id,
        "owner": repo.owner,
        "name": repo.name,
        "fullName": repo.full_name(),
        "description": repo.description,
        "defaultBranch": repo.default_branch,
        "visibility": repo.visibility,
        "archived": repo.archived,
        "disabled": repo.disabled,
        "canPush": repo.can_push,
        "enabled": repo.enabled,
        "autoReview": repo.auto_review,
        "localPath": repo.local_path,
        "issueComments": repo.issue_comments,
        "cliTrust": repo.cli_trust,
        "effectiveIssueComments": repo.issue_comment_mode(),
        "effectiveCliTrust": repo.command_trust(),
        "source": repo.source,
        "url": format!("https://github.com/{}", repo.full_name()),
        "pushedAt": repo.pushed_at,
        "syncedAt": repo.synced_at,
    })
}

fn lesson_json(lesson: &RepoLesson) -> Value {
    json!({
        "id": lesson.id,
        "text": lesson.text,
        "source": lesson.source,
        "hits": lesson.hits,
        "updatedAt": lesson.updated_at,
    })
}

/// What the screens say about `gh`, from the last probe only.
async fn github_json() -> laravel::Result<Value> {
    github::refresh_if_stale().await?;
    Ok(match github::status().await {
        Some(status) => json!({
            "checked": true,
            "login": status.login,
            "error": status.error,
            "missingScopes": status.missing_scopes,
        }),
        None => json!({ "checked": false, "login": null, "error": null, "missingScopes": [] }),
    })
}

/// `GET /repositories`.
pub async fn index() -> laravel::Result<Page> {
    let mut repos = Repository::query().get().await?;
    repos.sort_by_key(|repo| (repo.full_name().to_lowercase(), repo.id));
    Ok(inertia::render(
        "Repositories/Index",
        props! {
            repositories => repos.iter().map(repository_json).collect::<Vec<_>>(),
            lastSync => repositories::last_sync().await,
            github => github_json().await?,
        },
    ))
}

async fn found(id: u64) -> laravel::Result<Repository> {
    match Repository::find(id).await? {
        Some(repo) => Ok(repo),
        None => laravel::abort!(404),
    }
}

/// `GET /repositories/{id}`.
pub async fn show(Params(id): Params<u64>) -> laravel::Result<Page> {
    let repo = found(id).await?;
    let lessons = lessons::list(repo.id).await?;
    let roots: Vec<String> = repositories::roots()
        .iter()
        .map(|root| root.to_string_lossy().into_owned())
        .collect();
    Ok(inertia::render(
        "Repositories/Show",
        props! {
            repository => repository_json(&repo),
            lessons => lessons.iter().map(lesson_json).collect::<Vec<_>>(),
            roots => roots,
            github => github_json().await?,
            runner => super::runner::panel(&repo).await?,
        },
    ))
}

/// `POST /repositories/sync`: queues a sync with GitHub.
pub async fn sync() -> laravel::Result<Redirect> {
    let message = match SyncRepositories.dispatch().await? {
        Some(_) => "Syncing with GitHub. New repositories show up here in a moment.",
        None => "A sync is already running.",
    };
    Ok(Redirect::back().with("status", message))
}

#[laravel::input]
#[validate(authenticated)]
pub struct AddForm {
    #[validate(required.message("Enter the repository as owner/name."), max_length(300))]
    repo: String,
}

/// `POST /repositories`: adds one repository by name, with its facts from GitHub.
pub async fn store(gh: Inject<dyn Gh>, form: ValidRequest<AddForm>) -> laravel::Result<Redirect> {
    let mut errors = InvalidInput::new();
    let Some(full_name) = github::parse_repo_name(&form.repo) else {
        errors.add(
            "repo",
            "Enter it as owner/name, such as example-org/example-app, or paste its GitHub link.",
        );
        return Err(errors.into());
    };
    match repositories::add(&*gh, &full_name).await? {
        Ok(repo) => {
            Ok(Redirect::to(format!("/repositories/{}", repo.id))
                .with("status", format!("Added {}.", repo.full_name())))
        }
        Err(message) => {
            errors.add("repo", message);
            Err(errors.into())
        }
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateForm {
    enabled: Sometimes<bool>,
    auto_review: Sometimes<bool>,
    #[validate(max_length(1024))]
    local_path: Sometimes<Option<String>>,
    /// milestones, minimal, off, or blank to follow the visibility.
    issue_comments: Sometimes<Option<String>>,
    /// auto, approval, off, or blank to follow the visibility.
    cli_trust: Sometimes<Option<String>>,
}

fn issue_comments(value: &str) -> Option<IssueComments> {
    match value {
        "milestones" => Some(IssueComments::Milestones),
        "minimal" => Some(IssueComments::Minimal),
        "off" => Some(IssueComments::Off),
        _ => None,
    }
}

fn cli_trust(value: &str) -> Option<CliTrust> {
    match value {
        "auto" => Some(CliTrust::Auto),
        "approval" => Some(CliTrust::Approval),
        "off" => Some(CliTrust::Off),
        _ => None,
    }
}

/// `PUT /repositories/{id}`: saves only the fields sent.
pub async fn update(Params(id): Params<u64>, form: ValidRequest<UpdateForm>) -> laravel::Result<Redirect> {
    let mut repo = found(id).await?;
    let mut errors = InvalidInput::new();

    let local_path = match form.local_path.present() {
        Some(Some(path)) => match repositories::check_path(path).await? {
            Ok(path) => Some(Some(path)),
            Err(message) => {
                errors.add("local_path", message);
                None
            }
        },
        Some(None) => Some(None),
        None => None,
    };
    let comments = match form.issue_comments.present() {
        Some(Some(value)) if value != "auto" => match issue_comments(value) {
            Some(mode) => Some(Some(mode)),
            None => {
                errors.add("issue_comments", "Choose milestones, minimal, off or automatic.");
                None
            }
        },
        Some(_) => Some(None),
        None => None,
    };
    let trust = match form.cli_trust.present() {
        Some(Some(value)) if value != "default" => match cli_trust(value) {
            Some(trust) => Some(Some(trust)),
            None => {
                errors.add("cli_trust", "Choose automatic, ask first, off or the default.");
                None
            }
        },
        Some(_) => Some(None),
        None => None,
    };
    if !errors.is_empty() {
        return Err(errors.into());
    }

    let mut changes = repo.update();
    if let Some(enabled) = form.enabled.present() {
        changes = changes.enabled(*enabled);
    }
    if let Some(auto_review) = form.auto_review.present() {
        changes = changes.auto_review(*auto_review);
    }
    if let Some(path) = local_path {
        changes = changes.local_path(path);
    }
    if let Some(mode) = comments {
        changes = changes.issue_comments(mode);
    }
    if let Some(trust) = trust {
        changes = changes.cli_trust(trust);
    }
    changes.await?;
    Ok(Redirect::back().with("status", "Saved."))
}

/// `DELETE /repositories/{id}`: takes it off the list with its lessons. A later sync adds it
/// back if the account can still push to it.
pub async fn destroy(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let repo = found(id).await?;
    Repository::query().filter(Repository::id.eq(repo.id)).delete().await?;
    Ok(Redirect::to("/repositories").with("status", format!("Removed {}.", repo.full_name())))
}

/// `DELETE /repositories/{id}/lessons/{lesson}`.
pub async fn destroy_lesson(Params((id, lesson_id)): Params<(u64, u64)>) -> laravel::Result<Redirect> {
    let repo = found(id).await?;
    let deleted = RepoLesson::query()
        .filter(RepoLesson::id.eq(lesson_id))
        .filter(RepoLesson::repository_id.eq(repo.id))
        .delete()
        .await?;
    if deleted == 0 {
        laravel::abort!(404)
    }
    Ok(Redirect::back().with("status", "Lesson removed."))
}
