//! The Reviews screens: the list with the new review sheet, one review with its findings and
//! runs, and the owner's actions on it.

use std::collections::HashMap;

use laravel::auth::Authenticated;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::{InvalidInput, ValidRequest};
use serde_json::{Value, json};

use crate::github::Gh;
use crate::models::{
    AgentKind, Repository, Review, ReviewFinding, ReviewRun, ReviewSource, Specialist, User, WatcherRun,
};
use crate::reviews::{self, Started, jobs, prompts};

/// The most reviews the list shows.
const LIST_LIMIT: usize = 200;

fn review_json(review: &Review) -> Value {
    json!({
        "id": review.id,
        "repo": review.repo,
        "number": review.number,
        "url": review.url,
        "title": review.title,
        "author": review.author,
        "baseRef": review.base_ref,
        "headRef": review.head_ref,
        "headSha": review.head_sha,
        "additions": review.additions,
        "deletions": review.deletions,
        "changedFiles": review.changed_files,
        "status": review.status,
        "source": review.source,
        "summary": review.summary,
        "error": review.error,
        "postedUrl": review.posted_url,
        "postedAt": review.posted_at,
        "approvedAt": review.approved_at,
        "heldUntil": review.held_until,
        "createdAt": review.created_at,
        "updatedAt": review.updated_at,
    })
}

fn names(agents: &[Specialist]) -> HashMap<String, String> {
    agents
        .iter()
        .map(|agent| (agent.key.clone(), agent.name.clone()))
        .collect()
}

fn run_json(run: &ReviewRun, names: &HashMap<String, String>) -> Value {
    json!({
        "id": run.id,
        "specialist": run.specialist,
        "name": names.get(&run.specialist).cloned().unwrap_or_else(|| run.specialist.clone()),
        "kind": run.kind,
        "status": run.status,
        "model": run.model,
        "shardCount": run.shard_count,
        "shardsDone": run.shards_done,
        "shardsFailed": run.shards_failed,
        "attempts": run.attempts,
        "inputTokens": run.input_tokens,
        "outputTokens": run.output_tokens,
        "costUsd": run.cost_usd,
        "findingCount": run.finding_count,
        "error": run.error,
        "startedAt": run.started_at,
        "finishedAt": run.finished_at,
    })
}

fn finding_json(finding: &ReviewFinding, names: &HashMap<String, String>) -> Value {
    let by: Vec<String> = finding
        .specialists
        .0
        .iter()
        .map(|key| names.get(key).cloned().unwrap_or_else(|| key.clone()))
        .collect();
    json!({
        "id": finding.id,
        "severity": finding.severity,
        "file": finding.file,
        "lineStart": finding.line_start,
        "lineEnd": finding.line_end,
        "title": finding.title,
        "message": finding.message,
        "confidence": finding.confidence,
        "specialists": by,
        "included": finding.included,
        "nogo": finding.nogo,
    })
}

#[laravel::query]
pub struct IndexQuery {
    /// A repository id, to list its open pull requests in the new review sheet.
    repo: Option<u64>,
}

async fn usable_repositories() -> laravel::Result<Vec<Repository>> {
    let mut repos: Vec<Repository> = Repository::query()
        .get()
        .await?
        .into_iter()
        .filter(Repository::is_usable)
        .collect();
    repos.sort_by_key(|repo| repo.full_name().to_lowercase());
    Ok(repos)
}

/// `GET /reviews`.
pub async fn index(Query(query): Query<IndexQuery>) -> laravel::Result<Page> {
    let mut list = Review::query().get().await?;
    list.sort_by_key(|review| std::cmp::Reverse((review.created_at, review.id)));
    list.truncate(LIST_LIMIT);
    let ids: Vec<u64> = list.iter().map(|review| review.id).collect();
    let findings = ReviewFinding::query()
        .filter(ReviewFinding::review_id.is_in(ids.clone()))
        .get()
        .await?;
    let runs = ReviewRun::query().filter(ReviewRun::review_id.is_in(ids)).get().await?;
    let rows: Vec<Value> = list
        .iter()
        .map(|review| {
            let mut row = review_json(review);
            let mine: Vec<&ReviewFinding> = findings.iter().filter(|f| f.review_id == review.id).collect();
            let cost: f64 = runs
                .iter()
                .filter(|r| r.review_id == review.id)
                .map(|r| r.cost_usd)
                .sum();
            row["findingCount"] = json!(mine.len());
            row["worst"] = json!(mine.iter().map(|f| f.severity).max());
            row["costUsd"] = json!(cost);
            row
        })
        .collect();
    let repos: Vec<Value> = usable_repositories()
        .await?
        .iter()
        .map(|repo| json!({ "id": repo.id, "fullName": repo.full_name() }))
        .collect();
    let picked = query.repo;
    Ok(inertia::render(
        "Reviews/Index",
        props! {
            reviews => rows,
            repositories => repos,
            gate => crate::settings::get_bool(reviews::GATE).await?,
            watching => watching().await?,
            pulls => inertia::optional(async move || pulls(picked).await),
        },
    ))
}

/// How many repositories the watcher reads, or `None` while it is off.
async fn watching() -> laravel::Result<Option<usize>> {
    if !crate::watcher::enabled().await? {
        return Ok(None);
    }
    Ok(Some(crate::watcher::watched().await?.len()))
}

/// The open pull requests of one listed repository, for the picker. Asks GitHub, so it only runs
/// when the sheet asks for it.
async fn pulls(repo_id: Option<u64>) -> laravel::Result<Value> {
    let Some(repo) = (match repo_id {
        Some(id) => Repository::find(id).await?,
        None => None,
    }) else {
        return Ok(json!({ "repo": null, "items": [], "error": null }));
    };
    let gh = laravel::resolve::<dyn Gh>().await?;
    Ok(match gh.pull_requests(&repo.full_name()).await {
        Ok(list) => json!({
            "repo": repo.id,
            "items": list.iter().map(|pull| json!({
                "number": pull.number,
                "title": pull.title,
                "author": pull.author,
                "url": pull.url,
                "draft": pull.draft,
                "updatedAt": pull.updated_at,
            })).collect::<Vec<_>>(),
            "error": null,
        }),
        Err(error) => json!({ "repo": repo.id, "items": [], "error": error.to_string() }),
    })
}

#[laravel::input]
#[validate(authenticated)]
pub struct StartForm {
    #[validate(required.message("Paste the pull request's link."), max_length(500))]
    url: String,
    /// Start reviewing now instead of waiting at the gate.
    approve: Option<bool>,
}

/// `POST /reviews`.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    form: ValidRequest<StartForm>,
) -> laravel::Result<Redirect> {
    let approve = form.approve.unwrap_or(true);
    match reviews::start(&form.url, Some(user.id), approve, ReviewSource::Manual).await? {
        Ok(Started::Created(review)) => {
            let message = if approve || !crate::settings::get_bool(reviews::GATE).await? {
                format!("Reviewing {}.", review.label())
            } else {
                format!("{} waits for your approval.", review.label())
            };
            Ok(Redirect::to(format!("/reviews/{}", review.id)).with("status", message))
        }
        Ok(Started::Existing(review)) => Ok(Redirect::to(format!("/reviews/{}", review.id))
            .with("status", format!("{} is already being reviewed.", review.label()))),
        Err(message) => {
            let mut errors = InvalidInput::new();
            errors.add("url", message);
            Err(errors.into())
        }
    }
}

async fn found(id: u64) -> laravel::Result<Review> {
    match Review::find(id).await? {
        Some(review) => Ok(review),
        None => laravel::abort!(404),
    }
}

/// `GET /reviews/{id}`.
pub async fn show(Params(id): Params<u64>) -> laravel::Result<Page> {
    let review = found(id).await?;
    let agents = prompts::all().await?;
    let names = names(&agents);
    let mut runs = ReviewRun::query()
        .filter(ReviewRun::review_id.eq(review.id))
        .get()
        .await?;
    // Triage first, then the specialists in the order they started, then the summary.
    runs.sort_by_key(|run| {
        let order = match run.kind {
            AgentKind::Triage => 0,
            AgentKind::Specialist => 1,
            AgentKind::Summary => 2,
        };
        (order, run.id)
    });
    let mut findings = ReviewFinding::query()
        .filter(ReviewFinding::review_id.eq(review.id))
        .get()
        .await?;
    findings.sort_by(|a, b| {
        b.severity
            .cmp(&a.severity)
            .then_with(|| a.file.cmp(&b.file))
            .then_with(|| a.line_start.cmp(&b.line_start))
    });
    let preview = jobs::preview(&review).await?;
    let triage = review.triage.as_ref().map(|triage| {
        let triage = &triage.0;
        json!({
            "summary": triage.summary,
            "fallback": triage.fallback,
            "confidence": triage.confidence,
            "reasons": triage.selected.iter().map(|key| json!({
                "name": names.get(key).cloned().unwrap_or_else(|| key.clone()),
                "reason": triage.reasons.get(key),
            })).collect::<Vec<_>>(),
        })
    });
    let timeline = review.timeline.as_ref().map(|t| t.0.clone()).unwrap_or_default();
    Ok(inertia::render(
        "Reviews/Show",
        props! {
            review => review_json(&review),
            findings => findings.iter().map(|f| finding_json(f, &names)).collect::<Vec<_>>(),
            runs => runs.iter().map(|r| run_json(r, &names)).collect::<Vec<_>>(),
            triage => triage,
            timeline => timeline,
            preview => json!({
                "event": preview.event,
                "inline": preview.comments.len(),
                "text": preview.flattened(),
            }),
        },
    ))
}

/// `POST /reviews/{id}/{action}`: approve, post, abort or discard.
pub async fn act(Params((id, action)): Params<(u64, String)>) -> laravel::Result<Redirect> {
    let mut review = found(id).await?;
    let (done, ok) = match action.as_str() {
        "approve" => (
            reviews::approve(&mut review).await?,
            "Approved. Claude is reviewing it.",
        ),
        "post" => (reviews::post(review.id).await?, "Posting to GitHub."),
        "abort" => (reviews::abort(review.id).await?, "Stopped."),
        "discard" => (reviews::discard(review.id).await?, "Discarded."),
        _ => laravel::abort!(404),
    };
    if done {
        Ok(Redirect::back().with("status", ok))
    } else {
        Ok(Redirect::back().with(
            "error",
            "The review has moved on, so that no longer applies. Reload the page.",
        ))
    }
}

/// `POST /reviews/{id}/retry`: runs the failed parts again.
pub async fn retry(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let review = found(id).await?;
    match reviews::retry(review.id, None).await? {
        Ok(()) => Ok(Redirect::back().with("status", "Running it again.")),
        Err(message) => Ok(Redirect::back().with("error", message)),
    }
}

/// `POST /reviews/{id}/runs/{run}/retry`: runs one failed specialist again.
pub async fn retry_run(Params((id, run_id)): Params<(u64, u64)>) -> laravel::Result<Redirect> {
    let review = found(id).await?;
    match reviews::retry(review.id, Some(run_id)).await? {
        Ok(()) => Ok(Redirect::back().with("status", "Running it again.")),
        Err(message) => Ok(Redirect::back().with("error", message)),
    }
}

/// `POST /reviews/{id}/findings/{finding}/flip`.
pub async fn flip(Params((id, finding_id)): Params<(u64, u64)>) -> laravel::Result<Redirect> {
    let review = found(id).await?;
    if reviews::flip(&review, finding_id).await? {
        Ok(Redirect::back())
    } else {
        Ok(Redirect::back().with("error", "Findings can only change while the review waits to be posted."))
    }
}

fn watcher_run_json(run: &WatcherRun) -> Value {
    json!({
        "id": run.id,
        "startedAt": run.started_at,
        "finishedAt": run.finished_at,
        "reposScanned": run.repos_scanned,
        "prsSeen": run.prs_seen,
        "started": run.started,
        "skippedDraft": run.skipped_draft,
        "skippedAge": run.skipped_age,
        "skippedSeen": run.skipped_seen,
        "skippedCap": run.skipped_cap,
        "errors": run.errors,
        "note": run.note,
    })
}

/// The most watcher runs Settings lists.
const RUNS_SHOWN: usize = 10;

/// `GET /settings/reviews`.
pub async fn settings() -> laravel::Result<Page> {
    let watched: Vec<Value> = crate::watcher::watched()
        .await?
        .iter()
        .map(|repo| json!({ "id": repo.id, "fullName": repo.full_name() }))
        .collect();
    let runs: Vec<Value> = crate::watcher::recent(RUNS_SHOWN)
        .await?
        .iter()
        .map(watcher_run_json)
        .collect();
    Ok(inertia::render(
        "Settings/Reviews",
        props! {
            settings => Value::Object(crate::settings::section("reviews").await?),
            watcher => Value::Object(crate::settings::section("watcher").await?),
            watched => watched,
            runs => runs,
        },
    ))
}

/// `POST /settings/reviews/check`: the watcher looks at the watched repositories now.
pub async fn check() -> laravel::Result<Redirect> {
    if !crate::watcher::enabled().await? {
        return Ok(Redirect::back().with("error", "Turn the watcher on first."));
    }
    crate::watcher::WatchPullRequests.dispatch().await?;
    Ok(Redirect::back().with("status", "Looking at the watched repositories now."))
}
