//! Repositories: the shared list of GitHub repositories Reviews and Campaigns work on. A sync
//! with GitHub adds repositories the account can push to and refreshes their facts; it never
//! touches what the owner chose (enabled, auto review, the local checkout and behaviour).

pub mod lessons;

use std::path::{Path, PathBuf};

use laravel::cache;
use laravel::model::{create, update};
use laravel::process::Process;
use laravel::queue::{Queueable, job};
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};

use crate::config::github::Repositories;
use crate::github::{Gh, Repo};
use crate::models::{RepoSource, Repository, Visibility};

const LAST_SYNC_KEY: &str = "repositories.last_sync";

/// What the last sync did, for the Repositories screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastSync {
    pub at: Timestamp,
    pub added: usize,
    pub updated: usize,
    pub error: Option<String>,
}

/// The last sync, if one ran.
pub async fn last_sync() -> Option<LastSync> {
    cache::get::<LastSync>(LAST_SYNC_KEY).await.ok().flatten()
}

/// Brings every repository the account can push to into the list, and refreshes the facts of
/// those already there. Read-only repositories are only refreshed, never added.
pub async fn sync(gh: &dyn Gh) -> laravel::Result<LastSync> {
    let mut report = LastSync {
        at: laravel::now().timestamp(),
        added: 0,
        updated: 0,
        error: None,
    };
    match gh.repos().await {
        Ok(repos) => {
            for repo in repos {
                match find(&repo.owner, &repo.name).await? {
                    Some(mut found) => {
                        refresh(&mut found, &repo).await?;
                        report.updated += 1;
                    }
                    None if repo.can_push => {
                        store(&repo, RepoSource::Github).await?;
                        report.added += 1;
                    }
                    None => {}
                }
            }
        }
        Err(error) => report.error = Some(error.to_string()),
    }
    if let Err(error) = cache::put(LAST_SYNC_KEY, &report, 30.days()).await {
        tracing::warn!(%error, "couldn't remember the repository sync");
    }
    Ok(report)
}

/// Adds one repository by `owner/name`, with its facts from GitHub. Fails with words for the
/// form when GitHub doesn't know it or it is already listed.
pub async fn add(gh: &dyn Gh, full_name: &str) -> laravel::Result<Result<Repository, String>> {
    let Some((owner, name)) = full_name.split_once('/') else {
        return Ok(Err("Enter it as owner/name.".into()));
    };
    if find(owner, name).await?.is_some() {
        return Ok(Err(format!("{full_name} is already listed.")));
    }
    let repo = match gh.repo(full_name).await {
        Ok(repo) => repo,
        Err(error) => return Ok(Err(format!("GitHub couldn't find {full_name}. {error}"))),
    };
    if let Some(found) = find(&repo.owner, &repo.name).await? {
        return Ok(Err(format!("{} is already listed.", found.full_name())));
    }
    Ok(Ok(store(&repo, RepoSource::Manual).await?))
}

/// The listed repository with this owner and name, ignoring case as GitHub does.
pub async fn find(owner: &str, name: &str) -> laravel::Result<Option<Repository>> {
    let owner = owner.to_lowercase();
    let name = name.to_lowercase();
    Ok(Repository::query()
        .get()
        .await?
        .into_iter()
        .find(|repo| repo.owner.to_lowercase() == owner && repo.name.to_lowercase() == name))
}

async fn store(repo: &Repo, source: RepoSource) -> laravel::Result<Repository> {
    create!(Repository {
        owner: repo.owner.clone(),
        name: repo.name.clone(),
        description: repo.description.clone(),
        default_branch: repo.default_branch.clone(),
        visibility: Visibility::parse(&repo.visibility),
        clone_url: repo.clone_url.clone(),
        archived: repo.archived,
        disabled: repo.disabled,
        can_push: repo.can_push,
        enabled: !repo.archived,
        auto_review: false,
        source: source,
        pushed_at: repo.pushed_at,
        synced_at: laravel::now(),
    })
    .await
}

async fn refresh(found: &mut Repository, repo: &Repo) -> laravel::Result<()> {
    update!(found {
        owner: repo.owner.clone(),
        name: repo.name.clone(),
        description: repo.description.clone(),
        default_branch: repo.default_branch.clone(),
        visibility: Visibility::parse(&repo.visibility),
        clone_url: repo.clone_url.clone(),
        archived: repo.archived,
        disabled: repo.disabled,
        can_push: repo.can_push,
        pushed_at: repo.pushed_at,
        synced_at: laravel::now(),
    })
    .await
}

/// Syncs with GitHub off the request.
#[derive(Queueable)]
pub struct SyncRepositories;

#[job(unique_for = 5.minutes(), tries = 1, timeout = 5.minutes())]
impl SyncRepositories {
    async fn handle(self) -> laravel::Result<()> {
        let gh = laravel::resolve::<dyn Gh>().await?;
        sync(&*gh).await?;
        Ok(())
    }
}

/// The folders a checkout may sit under, resolved. Roots that don't exist are left out.
pub fn roots() -> Vec<PathBuf> {
    laravel::config()
        .section::<Repositories>()
        .root_list()
        .into_iter()
        .filter_map(|root| std::fs::canonicalize(root).ok())
        .collect()
}

/// Whether a resolved path sits under one of the roots.
pub fn is_under(path: &Path, roots: &[PathBuf]) -> bool {
    roots.iter().any(|root| path.starts_with(root))
}

/// Checks a local checkout: it must exist, resolve under an allowed root once links are
/// followed, and be a git work tree. Returns the resolved path, or words for the form.
pub async fn check_path(input: &str) -> laravel::Result<Result<String, String>> {
    let input = input.trim();
    if input.is_empty() || !Path::new(input).is_absolute() {
        return Ok(Err("Enter the checkout's full path, starting with /.".into()));
    }
    let Ok(path) = std::fs::canonicalize(input) else {
        return Ok(Err("That folder doesn't exist on this machine.".into()));
    };
    if !path.is_dir() {
        return Ok(Err("That's a file, not a folder.".into()));
    }
    if !is_under(&path, &roots()) {
        return Ok(Err(
            "That folder isn't under one of the allowed roots in REPOSITORY_ROOTS.".into(),
        ));
    }
    let text = path.to_string_lossy().into_owned();
    let result = Process::new(["git", "-C", text.as_str(), "rev-parse", "--is-inside-work-tree"])
        .timeout(10.seconds())
        .run()
        .await;
    match result {
        Ok(result) if result.successful() && result.output().trim() == "true" => Ok(Ok(text)),
        _ => Ok(Err("That folder isn't a git checkout.".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_counts_only_under_a_whole_root() {
        let roots = vec![PathBuf::from("/home/sam/Code")];
        assert!(is_under(Path::new("/home/sam/Code/example-app"), &roots));
        assert!(is_under(Path::new("/home/sam/Code"), &roots));
        assert!(!is_under(Path::new("/home/sam/Codebase/example-app"), &roots));
        assert!(!is_under(Path::new("/etc"), &roots));
    }
}
