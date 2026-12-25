//! Reviews: Claude reviews a GitHub pull request with a panel of specialists and the owner posts
//! the result.
//!
//! A review reads the pull request through `gh`, waits for the owner's approval when the gate is
//! on, lets triage pick the specialists it needs, runs each one as the same table-driven job with
//! the prompt and model the Prompts screen set (splitting a big diff into shards), merges what
//! they found, writes a summary and holds the result until the owner posts it. Every status move
//! is a conditional update, so a click racing a job never both win, and posting has one writer.

pub mod comment;
pub mod context;
pub mod findings;
pub mod jobs;
pub mod prompts;
pub mod roster;

use laravel::model::{create, update};
use laravel::time::Timestamp;

use crate::config::reviews::Reviews as Config;
use crate::models::{Repository, Review, ReviewFinding, ReviewRun, ReviewRunStatus, ReviewSource, ReviewStatus, Stage};

pub use jobs::{FinishReview, PostReview, PrepareReview, RunSpecialist, TriageReview};

pub fn config() -> Config {
    laravel::config().section::<Config>().clone()
}

/// The setting that makes a review wait for the owner before Claude spends on it.
pub const GATE: &str = "reviews.approval_gate";

/// Moves a review from one of `from` to `to`, only when it is still there. Returns whether this
/// caller won, and the review as it now stands.
pub async fn claim(
    id: u64,
    from: &[ReviewStatus],
    to: ReviewStatus,
    note: Option<String>,
) -> laravel::Result<Option<Review>> {
    let moved = update!(Review::query()
        .filter(Review::id.eq(id))
        .filter(Review::status.is_in(from.to_vec())) {
        status: to,
    })
    .await?;
    if moved == 0 {
        return Ok(None);
    }
    let Some(mut review) = Review::find(id).await? else {
        return Ok(None);
    };
    let mut timeline = review.timeline.clone().map(|json| json.0).unwrap_or_default();
    timeline.push(Stage {
        status: to,
        at: Timestamp::now(),
        note,
    });
    update!(review { timeline: timeline }).await?;
    Ok(Some(review))
}

/// Ends a review as failed, with words for the page.
pub async fn fail(id: u64, error: impl Into<String>) -> laravel::Result<()> {
    let error: String = error.into();
    let from: Vec<ReviewStatus> = ReviewStatus::ACTIVE.to_vec();
    if let Some(mut review) = claim(id, &from, ReviewStatus::Failed, Some(error.clone())).await? {
        update!(review { error: Some(error) }).await?;
    }
    Ok(())
}

/// What starting a review did.
#[derive(Debug)]
pub enum Started {
    Created(Review),
    /// A review of this pull request is already under way.
    Existing(Review),
}

/// Starts a review of a pull request URL. `approved` says the owner asked for it now, so the gate
/// doesn't hold it. Fails with words for the form.
pub async fn start(
    url: &str,
    user_id: Option<u64>,
    approved: bool,
    source: ReviewSource,
) -> laravel::Result<Result<Started, String>> {
    start_at(url, user_id, approved, source, None).await
}

/// Starts a review the way [`start`] does, noting the head commit it was started for, so a later
/// look at the same pull request can tell a new push from one already reviewed.
pub async fn start_at(
    url: &str,
    user_id: Option<u64>,
    approved: bool,
    source: ReviewSource,
    head_sha: Option<&str>,
) -> laravel::Result<Result<Started, String>> {
    let Some((repo, number)) = crate::github::parse_url(url, "pull") else {
        return Ok(Err(
            "Paste the pull request's link, such as https://github.com/example-org/example-app/pull/12.".into(),
        ));
    };
    let (owner, name) = repo.split_once('/').unwrap_or_default();
    let listed: Option<Repository> = crate::repositories::find(owner, name).await?;
    if let Some(listed) = &listed
        && !listed.is_usable()
    {
        return Ok(Err(format!(
            "{} is turned off or read-only in Repositories, so it can't be reviewed.",
            listed.full_name()
        )));
    }
    let repo = listed.as_ref().map(Repository::full_name).unwrap_or(repo);
    let open = Review::query()
        .filter(Review::repo.eq(repo.clone()))
        .filter(Review::number.eq(number as i32))
        .filter(Review::status.is_not_in(vec![
            ReviewStatus::Posted,
            ReviewStatus::Failed,
            ReviewStatus::Aborted,
            ReviewStatus::Discarded,
        ]))
        .first()
        .await?;
    if let Some(open) = open {
        return Ok(Ok(Started::Existing(open)));
    }
    let now = Timestamp::now();
    let review = create!(Review {
        repository_id: listed.as_ref().map(|repo| repo.id),
        user_id: user_id,
        repo: repo.clone(),
        number: number as i32,
        url: format!("https://github.com/{repo}/pull/{number}"),
        title: format!("Pull request #{number}"),
        status: ReviewStatus::Queued,
        source: source,
        head_sha: head_sha.filter(|sha| !sha.is_empty()).map(str::to_owned),
        approved_at: approved.then_some(now),
        timeline: vec![Stage {
            status: ReviewStatus::Queued,
            at: now,
            note: None,
        }],
    })
    .await?;
    PrepareReview { review_id: review.id }.dispatch().await?;
    Ok(Ok(Started::Created(Review::find(review.id).await?.unwrap_or(review))))
}

/// The owner approves a review held at the gate.
pub async fn approve(review: &mut Review) -> laravel::Result<bool> {
    if review.status != ReviewStatus::AwaitingApproval {
        return Ok(false);
    }
    update!(review {
        approved_at: Some(Timestamp::now())
    })
    .await?;
    TriageReview { review_id: review.id }.dispatch().await?;
    Ok(true)
}

/// Stops a review that is still running or waiting. Runs that haven't finished are marked aborted.
pub async fn abort(id: u64) -> laravel::Result<bool> {
    let Some(_) = claim(
        id,
        ReviewStatus::ABORTABLE,
        ReviewStatus::Aborted,
        Some("Stopped by you.".into()),
    )
    .await?
    else {
        return Ok(false);
    };
    update!(ReviewRun::query()
        .filter(ReviewRun::review_id.eq(id))
        .filter(ReviewRun::status.is_in(vec![
            ReviewRunStatus::Queued,
            ReviewRunStatus::Running,
            ReviewRunStatus::Held,
        ])) {
        status: ReviewRunStatus::Aborted,
        finished_at: Some(Timestamp::now()),
        error: Some("Stopped by you.".to_owned()),
    })
    .await?;
    Ok(true)
}

/// Throws away a review still waiting at the gate because a newer push replaced it. False when it
/// moved on first.
pub async fn supersede(id: u64) -> laravel::Result<bool> {
    Ok(claim(
        id,
        &[ReviewStatus::AwaitingApproval],
        ReviewStatus::Discarded,
        Some("A newer push replaced it.".into()),
    )
    .await?
    .is_some())
}

pub async fn discard(id: u64) -> laravel::Result<bool> {
    Ok(claim(id, ReviewStatus::DISCARDABLE, ReviewStatus::Discarded, None)
        .await?
        .is_some())
}

/// Asks to post a ready review. Only one caller ever gets past the claim.
pub async fn post(id: u64) -> laravel::Result<bool> {
    let Some(_) = claim(id, &[ReviewStatus::Ready], ReviewStatus::Posting, None).await? else {
        return Ok(false);
    };
    PostReview { review_id: id }.dispatch().await?;
    Ok(true)
}

/// Runs again what failed: the whole review when it never got past reading the pull request or
/// triage, else the failed specialists (all of them, or just `only`).
pub async fn retry(id: u64, only: Option<u64>) -> laravel::Result<Result<(), String>> {
    let Some(review) = Review::find(id).await? else {
        return Ok(Err("That review is gone.".into()));
    };
    let retryable = [ReviewStatus::Failed, ReviewStatus::Ready, ReviewStatus::Aborted];
    if !retryable.contains(&review.status) {
        return Ok(Err("Only a finished review can run again.".into()));
    }
    if review.context.is_none() {
        let Some(mut review) = claim(id, &retryable, ReviewStatus::Queued, Some("Run again.".into())).await? else {
            return Ok(Err("The review moved on. Reload the page.".into()));
        };
        update!(review { error: None::<String> }).await?;
        PrepareReview { review_id: id }.dispatch().await?;
        return Ok(Ok(()));
    }
    let runs = jobs::specialist_runs(id).await?;
    if runs.is_empty() {
        let Some(mut review) = claim(id, &retryable, ReviewStatus::Waiting, Some("Run again.".into())).await? else {
            return Ok(Err("The review moved on. Reload the page.".into()));
        };
        update!(review { error: None::<String> }).await?;
        TriageReview { review_id: id }.dispatch().await?;
        return Ok(Ok(()));
    }
    let again: Vec<ReviewRun> = runs
        .into_iter()
        .filter(|run| {
            matches!(
                run.status,
                ReviewRunStatus::Failed | ReviewRunStatus::Partial | ReviewRunStatus::Aborted
            ) && only.is_none_or(|only| only == run.id)
        })
        .collect();
    if again.is_empty() {
        return Ok(Err("Nothing failed, so there is nothing to run again.".into()));
    }
    let Some(mut review) = claim(id, &retryable, ReviewStatus::Reviewing, Some("Run again.".into())).await? else {
        return Ok(Err("The review moved on. Reload the page.".into()));
    };
    update!(review { error: None::<String> }).await?;
    for mut run in again {
        update!(run {
            status: ReviewRunStatus::Queued,
            shard_count: 1,
            shards_done: 0,
            shards_failed: 0,
            error: None::<String>,
            finished_at: None::<Timestamp>,
        })
        .await?;
        RunSpecialist {
            run_id: run.id,
            shard: None,
        }
        .dispatch()
        .await?;
    }
    Ok(Ok(()))
}

/// Flips a finding between "asks for a change" and "worth a look", while the review waits to post.
pub async fn flip(review: &Review, finding_id: u64) -> laravel::Result<bool> {
    if review.status != ReviewStatus::Ready {
        return Ok(false);
    }
    let Some(mut finding) = ReviewFinding::query()
        .filter(ReviewFinding::id.eq(finding_id))
        .filter(ReviewFinding::review_id.eq(review.id))
        .first()
        .await?
    else {
        return Ok(false);
    };
    let nogo = !finding.nogo;
    update!(finding {
        nogo: nogo,
        included: finding.included || nogo,
        touched: true,
    })
    .await?;
    Ok(true)
}

/// Reviews waiting on the owner, for the sidebar and the Overview.
pub async fn badge() -> laravel::Result<u64> {
    Review::query()
        .filter(Review::status.is_in(ReviewStatus::NEEDS_YOU.to_vec()))
        .count()
        .await
}

/// Picks up work that waited on Claude's plan window, once the guard lets it through.
pub async fn resume() -> laravel::Result<()> {
    if !crate::claude::limits::allow(crate::claude::Purpose::Review)
        .await?
        .allowed()
    {
        return Ok(());
    }
    for review in Review::query()
        .filter(Review::status.eq(ReviewStatus::Waiting))
        .get()
        .await?
    {
        TriageReview { review_id: review.id }.dispatch().await?;
    }
    let reviewing: Vec<u64> = Review::query()
        .filter(Review::status.eq(ReviewStatus::Reviewing))
        .get()
        .await?
        .into_iter()
        .map(|review| review.id)
        .collect();
    for run in ReviewRun::query()
        .filter(ReviewRun::status.eq(ReviewRunStatus::Held))
        .filter(ReviewRun::review_id.is_in(reviewing))
        .get()
        .await?
    {
        RunSpecialist {
            run_id: run.id,
            shard: None,
        }
        .dispatch()
        .await?;
    }
    Ok(())
}
