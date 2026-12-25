//! Watcher: starts reviews by itself. Every five minutes it reads the open pull requests of each
//! repository set to auto review, and starts a review through [`crate::reviews::start_at`] for a
//! head it hasn't reviewed yet. The approval gate still holds what it starts, so with the gate on
//! a pickup costs nothing until the owner approves it; with the gate off, the running limit, the
//! daily cap and Claude's plan window bound what it spends.

use laravel::db;
use laravel::model::{create, update};
use laravel::queue::{Queueable, job};
use laravel::time::{Timestamp, ToSpan};

use crate::claude::Purpose;
use crate::claude::limits::{self, Decision};
use crate::github::{Gh, PullSummary};
use crate::models::{Repository, Review, ReviewSource, ReviewStatus, WatcherRun};
use crate::push::{self, Notification};
use crate::reviews::{self, Started};

/// How long run rows are kept.
const KEEP_DAYS: i64 = 30;

/// The longest note a run keeps.
const NOTE_LIMIT: usize = 1_000;

/// The owner's rules, from Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rules {
    pub skip_drafts: bool,
    pub max_age_days: i64,
    pub debounce_minutes: i64,
    pub max_running: i64,
    pub daily_cap: i64,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            skip_drafts: true,
            max_age_days: 3,
            debounce_minutes: 30,
            max_running: 3,
            daily_cap: 20,
        }
    }
}

pub async fn enabled() -> laravel::Result<bool> {
    crate::settings::get_bool("watcher.enabled").await
}

pub async fn rules() -> laravel::Result<Rules> {
    Ok(Rules {
        skip_drafts: crate::settings::get_bool("watcher.skip_drafts").await?,
        max_age_days: crate::settings::get_int("watcher.max_age_days").await?,
        debounce_minutes: crate::settings::get_int("watcher.debounce_minutes").await?,
        max_running: crate::settings::get_int("watcher.max_running").await?,
        daily_cap: crate::settings::get_int("watcher.daily_cap").await?,
    })
}

/// What the watcher does with one open pull request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Start,
    /// Start, after throwing away this review, which waits at the gate for an older head.
    Replace(u64),
    Draft,
    TooOld,
    /// Already reviewed at this head, under way, or looked at too recently.
    Seen,
}

/// What the rules need to know about an earlier review of the same pull request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Earlier {
    pub id: u64,
    pub status: ReviewStatus,
    pub head_sha: Option<String>,
    pub created_at: Timestamp,
}

impl From<&Review> for Earlier {
    fn from(review: &Review) -> Self {
        Self {
            id: review.id,
            status: review.status,
            head_sha: review.head_sha.clone(),
            created_at: review.created_at,
        }
    }
}

/// The rules for one pull request, as a pure function. `earlier` holds every review of it.
pub fn verdict(pull: &PullSummary, earlier: &[Earlier], rules: &Rules, now: Timestamp) -> Verdict {
    if rules.skip_drafts && pull.draft {
        return Verdict::Draft;
    }
    if pull.created_at < now - (rules.max_age_days.max(1) * 24).hours() {
        return Verdict::TooOld;
    }
    let head = (!pull.head_sha.is_empty()).then_some(pull.head_sha.as_str());
    if earlier
        .iter()
        .any(|review| head.is_some() && review.head_sha.as_deref() == head)
    {
        return Verdict::Seen;
    }
    if earlier
        .iter()
        .any(|review| review.created_at > now - rules.debounce_minutes.max(0).minutes())
    {
        return Verdict::Seen;
    }
    let open = earlier.iter().find(|review| is_open(review.status));
    match open {
        // A push landed while the review waited for approval: the newer head replaces it.
        Some(review) if review.status == ReviewStatus::AwaitingApproval && head.is_some() => {
            Verdict::Replace(review.id)
        }
        Some(_) => Verdict::Seen,
        None => Verdict::Start,
    }
}

/// Still under way or waiting on the owner, so a second review of the same pull request would
/// only repeat it.
fn is_open(status: ReviewStatus) -> bool {
    !matches!(
        status,
        ReviewStatus::Posted | ReviewStatus::Failed | ReviewStatus::Aborted | ReviewStatus::Discarded
    )
}

/// How many more reviews this run may start. `None` means no limit: with the gate on, a pickup
/// only waits for the owner.
pub fn slots(gate: bool, rules: &Rules, running: u64, today: u64) -> Option<u64> {
    if gate {
        return None;
    }
    let running_left = (rules.max_running.max(0) as u64).saturating_sub(running);
    let daily_left = (rules.daily_cap.max(0) as u64).saturating_sub(today);
    Some(running_left.min(daily_left))
}

/// The repositories the watcher reads: set to auto review and usable by Reviews.
pub async fn watched() -> laravel::Result<Vec<Repository>> {
    let mut repos: Vec<Repository> = Repository::query()
        .filter(Repository::auto_review.eq(true))
        .get()
        .await?
        .into_iter()
        .filter(Repository::is_usable)
        .collect();
    repos.sort_by_key(|repo| repo.full_name().to_lowercase());
    Ok(repos)
}

/// The latest runs, newest first.
pub async fn recent(limit: usize) -> laravel::Result<Vec<WatcherRun>> {
    let mut runs = WatcherRun::query().get().await?;
    runs.sort_by_key(|run| std::cmp::Reverse((run.started_at, run.id)));
    runs.truncate(limit);
    Ok(runs)
}

/// Counts one run gathers before it is saved.
#[derive(Debug, Default)]
struct Tally {
    repos_scanned: i32,
    prs_seen: i32,
    started: i32,
    skipped_draft: i32,
    skipped_age: i32,
    skipped_seen: i32,
    skipped_cap: i32,
    errors: i32,
    notes: Vec<String>,
}

impl Tally {
    fn note(&self) -> Option<String> {
        if self.notes.is_empty() {
            return None;
        }
        let text = self.notes.join(" ");
        Some(if text.chars().count() > NOTE_LIMIT {
            let cut: String = text.chars().take(NOTE_LIMIT - 1).collect();
            format!("{cut}…")
        } else {
            text
        })
    }
}

/// Auto reviews still moving on their own. Reviews parked on the owner don't count.
async fn running() -> laravel::Result<u64> {
    Review::query()
        .filter(Review::source.eq(ReviewSource::Auto))
        .filter(Review::status.is_in(ReviewStatus::ACTIVE.to_vec()))
        .count()
        .await
}

async fn started_today(now: Timestamp) -> laravel::Result<u64> {
    Review::query()
        .filter(Review::source.eq(ReviewSource::Auto))
        .filter(Review::created_at.gt(now - 24.hours()))
        .count()
        .await
}

fn hold_note(decision: &Decision) -> Option<String> {
    match decision {
        Decision::Allow => None,
        Decision::Hold { label, used, .. } => Some(format!(
            "Held back while Claude's {label} is {used:.0}% used. With the approval gate on, pull requests are still picked up."
        )),
    }
}

/// One look at every watched repository. Returns the saved run.
pub async fn tick(gh: &dyn Gh) -> laravel::Result<WatcherRun> {
    let now = Timestamp::now();
    let mut run = create!(WatcherRun { started_at: now }).await?;
    let mut tally = Tally::default();
    let gate = crate::settings::get_bool(reviews::GATE).await?;
    let rules = rules().await?;

    let held = if gate {
        None
    } else {
        hold_note(&limits::allow(Purpose::Review).await?)
    };
    if let Some(note) = held {
        tally.notes.push(note);
    } else {
        scan(gh, gate, &rules, now, &mut tally).await?;
    }

    update!(run {
        finished_at: Some(Timestamp::now()),
        repos_scanned: tally.repos_scanned,
        prs_seen: tally.prs_seen,
        started: tally.started,
        skipped_draft: tally.skipped_draft,
        skipped_age: tally.skipped_age,
        skipped_seen: tally.skipped_seen,
        skipped_cap: tally.skipped_cap,
        errors: tally.errors,
        note: tally.note(),
    })
    .await?;
    prune(now).await?;
    Ok(run)
}

async fn scan(gh: &dyn Gh, gate: bool, rules: &Rules, now: Timestamp, tally: &mut Tally) -> laravel::Result<()> {
    let mut left = slots(gate, rules, running().await?, started_today(now).await?);
    let owner = crate::internet::alerts::owner().await?.map(|user| user.id);
    for repo in watched().await? {
        let name = repo.full_name();
        let pulls = match gh.pull_requests(&name).await {
            Ok(pulls) => pulls,
            Err(error) => {
                tally.errors += 1;
                tally.notes.push(format!("{name}: {error}"));
                continue;
            }
        };
        tally.repos_scanned += 1;
        let mut pulls = pulls;
        pulls.sort_by_key(|pull| pull.number);
        for pull in pulls {
            tally.prs_seen += 1;
            let earlier: Vec<Earlier> = Review::query()
                .filter(Review::repo.eq(name.clone()))
                .filter(Review::number.eq(pull.number as i32))
                .get()
                .await?
                .iter()
                .map(Earlier::from)
                .collect();
            let replace = match verdict(&pull, &earlier, rules, now) {
                Verdict::Draft => {
                    tally.skipped_draft += 1;
                    continue;
                }
                Verdict::TooOld => {
                    tally.skipped_age += 1;
                    continue;
                }
                Verdict::Seen => {
                    tally.skipped_seen += 1;
                    continue;
                }
                Verdict::Start => None,
                Verdict::Replace(id) => Some(id),
            };
            if left == Some(0) {
                tally.skipped_cap += 1;
                continue;
            }
            if let Some(id) = replace
                && !reviews::supersede(id).await?
            {
                // The owner acted on it first, so leave this head for the next look.
                tally.skipped_seen += 1;
                continue;
            }
            let url = format!("https://github.com/{name}/pull/{}", pull.number);
            match reviews::start_at(&url, owner, false, ReviewSource::Auto, Some(&pull.head_sha)).await? {
                Ok(Started::Created(review)) => {
                    tally.started += 1;
                    left = left.map(|left| left.saturating_sub(1));
                    if !gate && let Some(owner) = owner {
                        announce(owner, &review).await;
                    }
                }
                Ok(Started::Existing(_)) => tally.skipped_seen += 1,
                Err(message) => {
                    tally.errors += 1;
                    tally.notes.push(format!("{name}#{}: {message}", pull.number));
                }
            }
        }
    }
    Ok(())
}

/// With the gate off nothing else says a review started, so one push says so. The gate sends its
/// own when it holds one.
async fn announce(owner: u64, review: &Review) {
    let notification = Notification::new(
        "Claude is reviewing a pull request",
        format!("Picked up {} by itself.", review.label()),
        format!("/reviews/{}", review.id),
    )
    .tag("reviews", review.id)
    .browsers_only();
    push::notify(owner, &notification).await;
}

async fn prune(now: Timestamp) -> laravel::Result<()> {
    let before = now - (KEEP_DAYS * 24).hours();
    db::query!("DELETE FROM watcher_runs WHERE started_at < {before}")
        .statement()
        .await?;
    Ok(())
}

/// Runs one look off the scheduler or the request, so a slow `gh` holds up neither.
#[derive(Queueable)]
pub struct WatchPullRequests;

#[job(unique_for = 4.minutes(), tries = 1, timeout = 4.minutes())]
impl WatchPullRequests {
    async fn handle(self) -> laravel::Result<()> {
        let gh = laravel::resolve::<dyn Gh>().await?;
        tick(&*gh).await?;
        Ok(())
    }
}

/// The scheduled entry: a no-op while the watcher is off.
pub async fn scheduled() -> laravel::Result<()> {
    if !enabled().await? {
        return Ok(());
    }
    WatchPullRequests.dispatch().await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(second: i64) -> Timestamp {
        Timestamp::from_second(second).unwrap()
    }

    const NOW: i64 = 1_800_000_000;

    fn pull(draft: bool, created: i64, head: &str) -> PullSummary {
        PullSummary {
            number: 7,
            title: "Add the export".into(),
            author: Some("sam-example".into()),
            head_ref: "export".into(),
            head_sha: head.into(),
            base_ref: "main".into(),
            draft,
            url: "https://github.com/example-org/example-app/pull/7".into(),
            created_at: at(created),
            updated_at: at(created),
        }
    }

    fn review(id: u64, status: ReviewStatus, head: Option<&str>, created: i64) -> Earlier {
        Earlier {
            id,
            status,
            head_sha: head.map(str::to_owned),
            created_at: at(created),
        }
    }

    const HOUR: i64 = 3_600;

    #[test]
    fn a_fresh_pull_request_starts() {
        let rules = Rules::default();
        assert_eq!(
            verdict(&pull(false, NOW - HOUR, "a1"), &[], &rules, at(NOW)),
            Verdict::Start
        );
    }

    #[test]
    fn drafts_wait_unless_the_owner_wants_them() {
        let rules = Rules::default();
        assert_eq!(
            verdict(&pull(true, NOW - HOUR, "a1"), &[], &rules, at(NOW)),
            Verdict::Draft
        );
        let all = Rules {
            skip_drafts: false,
            ..rules
        };
        assert_eq!(
            verdict(&pull(true, NOW - HOUR, "a1"), &[], &all, at(NOW)),
            Verdict::Start
        );
    }

    #[test]
    fn old_pull_requests_are_left_alone() {
        let rules = Rules::default();
        let old = pull(false, NOW - 4 * 24 * HOUR, "a1");
        assert_eq!(verdict(&old, &[], &rules, at(NOW)), Verdict::TooOld);
    }

    #[test]
    fn a_head_reviewed_once_is_never_picked_again() {
        let rules = Rules::default();
        let done = review(1, ReviewStatus::Posted, Some("a1"), NOW - 10 * HOUR);
        let thrown = review(2, ReviewStatus::Discarded, Some("b2"), NOW - 9 * HOUR);
        assert_eq!(
            verdict(
                &pull(false, NOW - 20 * HOUR, "a1"),
                std::slice::from_ref(&done),
                &rules,
                at(NOW)
            ),
            Verdict::Seen
        );
        assert_eq!(
            verdict(
                &pull(false, NOW - 20 * HOUR, "b2"),
                &[done.clone(), thrown],
                &rules,
                at(NOW)
            ),
            Verdict::Seen
        );
        assert_eq!(
            verdict(&pull(false, NOW - 20 * HOUR, "c3"), &[done], &rules, at(NOW)),
            Verdict::Start,
            "a new push after a posted review starts again"
        );
    }

    #[test]
    fn a_new_push_waits_out_the_debounce() {
        let rules = Rules::default();
        let recent = review(1, ReviewStatus::Posted, Some("a1"), NOW - 10 * 60);
        assert_eq!(
            verdict(
                &pull(false, NOW - HOUR, "b2"),
                std::slice::from_ref(&recent),
                &rules,
                at(NOW)
            ),
            Verdict::Seen
        );
        let none = Rules {
            debounce_minutes: 0,
            ..rules
        };
        assert_eq!(
            verdict(&pull(false, NOW - HOUR, "b2"), &[recent], &none, at(NOW)),
            Verdict::Start
        );
    }

    #[test]
    fn a_new_push_replaces_a_review_waiting_at_the_gate_but_not_one_under_way() {
        let rules = Rules::default();
        let parked = review(4, ReviewStatus::AwaitingApproval, Some("a1"), NOW - 2 * HOUR);
        assert_eq!(
            verdict(&pull(false, NOW - 3 * HOUR, "b2"), &[parked], &rules, at(NOW)),
            Verdict::Replace(4)
        );
        let busy = review(5, ReviewStatus::Reviewing, Some("a1"), NOW - 2 * HOUR);
        assert_eq!(
            verdict(&pull(false, NOW - 3 * HOUR, "b2"), &[busy], &rules, at(NOW)),
            Verdict::Seen
        );
        let ready = review(6, ReviewStatus::Ready, Some("a1"), NOW - 2 * HOUR);
        assert_eq!(
            verdict(&pull(false, NOW - 3 * HOUR, "b2"), &[ready], &rules, at(NOW)),
            Verdict::Seen
        );
    }

    #[test]
    fn the_gate_lifts_the_caps_and_otherwise_the_tighter_one_wins() {
        let rules = Rules::default();
        assert_eq!(slots(true, &rules, 10, 100), None);
        assert_eq!(slots(false, &rules, 0, 0), Some(3));
        assert_eq!(slots(false, &rules, 1, 19), Some(1));
        assert_eq!(slots(false, &rules, 5, 0), Some(0));
        assert_eq!(slots(false, &rules, 0, 25), Some(0));
    }
}
