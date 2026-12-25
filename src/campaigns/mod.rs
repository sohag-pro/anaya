//! Campaigns: one GitHub issue becomes one umbrella pull request, built by a team of AI agents.
//!
//! The PM reads the issue, asks the owner what it needs and writes a plan of tasks. The lead
//! reviews the plan; the owner approves it with one card in the PM chat. Engineers build each
//! task in a lane on the runner, QA checks it, and its branch merges into the campaign's feature
//! branch. When every task has landed, the umbrella pull request opens, Reviews reads the whole
//! branch, and reviewer comments come back as fix rounds.
//!
//! The PM is the owner's one contact. Everything that waits on the owner is a card, and a card is
//! also a chat message: the campaign page shows it in the chat, the Inbox lists it while it is
//! open, and WhatsApp gets its buttons.
//!
//! Every status move is a compare-and-set on the row. A task also carries an owner token and a
//! lease: whoever holds the token owns the task until the lease ends, and the reconcile tick takes
//! back a task whose lease lapsed. That is the only lock.

pub mod actions;
pub mod cards;
pub mod chat;
pub mod engine;
pub mod events;
pub mod fake;
pub mod feedback;
pub mod issues;
pub mod lane;
pub mod planning;
pub mod tick;

use laravel::db;
use laravel::model::{create, update};
use laravel::time::{Timestamp, ToSpan};

use crate::models::{Campaign, CampaignEvent, CampaignStatus, CampaignTask, CampaignTaskStatus, Member, Repository};

pub use events::Event;

/// The topics a campaign write touches.
pub const TOPICS: &[&str] = &["campaigns", "inbox"];

/// Settings keys.
pub const ISSUE_WATCH: &str = "campaigns.issue_watch";
pub const ISSUE_MAX_AGE: &str = "campaigns.issue_max_age_days";
pub const MAX_LANES: &str = "campaigns.max_lanes";
pub const CALLS_CAP: &str = "campaigns.calls_cap";
pub const FEEDBACK_ROUNDS: &str = "campaigns.feedback_auto_rounds";

/// Interview rounds the PM may ask before it must plan.
pub const MAX_INTERVIEW_ROUNDS: i32 = 2;
/// Times the lead may send a plan back.
pub const MAX_PLAN_REVIEWS: i32 = 2;
/// The most tasks a plan may have.
pub const MAX_TASKS: usize = 12;
/// QA failures before a task goes down.
pub const MAX_QA_ATTEMPTS: i32 = 3;
/// Lane runs a task may use, before "Allow 3 more sessions".
pub const MAX_LANE_RUNS: i32 = 6;
/// Fix tasks one feedback round may add.
pub const MAX_FIXES_PER_ROUND: usize = 6;
/// Actions one change request may carry.
pub const MAX_CHANGE_ACTIONS: usize = 6;
/// A change that raises the forecast past this ratio asks for confirmation.
pub const CONFIRM_RATIO: f64 = 1.2;
/// Spend past this multiple of the forecast is an overrun.
pub const OVERRUN_RATIO: f64 = 1.5;
/// Forecast fallbacks, in US dollars.
pub const COST_PER_TASK: f64 = 1.5;
pub const COST_PLANNING: f64 = 15.0;
pub const COST_REVIEW: f64 = 3.0;
/// Campaigns the forecast learns from.
pub const FORECAST_HISTORY: u64 = 10;
/// How long a task's lane lease lasts, and how many times a lapsed one is resumed.
pub const LEASE_MINUTES: i64 = 60;
pub const MAX_RESUMES: i32 = 3;
/// Failed campaigns stay in the Inbox this long.
pub const FAILED_INBOX_HOURS: i64 = 48;
/// Card reminder and pause.
pub const CARD_REMIND_HOURS: i64 = 24;
pub const CARD_PAUSE_HOURS: i64 = 48;
/// Longest chat message the owner may send.
pub const CHAT_MAX: usize = 2400;

/// The words a refused move shows.
pub const MOVED_ON: &str = "The mission has moved on, so that no longer applies. Reload the page.";

/// Moves a campaign from one of `from` to `to`, only when it is still there. Returns the campaign
/// as it now stands when this caller won.
pub async fn transition(id: u64, from: &[CampaignStatus], to: CampaignStatus) -> laravel::Result<Option<Campaign>> {
    let Some(before) = Campaign::find(id).await? else {
        return Ok(None);
    };
    if !from.contains(&before.status) {
        return Ok(None);
    }
    if before.status == to {
        return Ok(Some(before));
    }
    let moved = update!(Campaign::query()
        .filter(Campaign::id.eq(id))
        .filter(Campaign::status.eq(before.status)) {
        status: to,
    })
    .await?;
    if moved == 0 {
        return Ok(None);
    }
    if to.is_terminal() {
        update!(Campaign::query().filter(Campaign::id.eq(id)) {
            finished_at: Some(laravel::now()),
        })
        .await?;
        close_tasks(id).await?;
        cards::withdraw_all(id).await?;
    }
    record(
        id,
        None,
        Member::System,
        Event::Moved {
            from: before.status.key().into(),
            to: to.key().into(),
        },
    )
    .await?;
    Campaign::find(id).await
}

/// Appends one event to a campaign's ledger.
pub async fn record(campaign_id: u64, task_id: Option<u64>, actor: Member, event: Event) -> laravel::Result<()> {
    let (kind, data) = event.split();
    create!(CampaignEvent {
        campaign_id: campaign_id,
        task_id: task_id,
        actor: actor,
        kind: kind,
        data: data.map(laravel::db::Json),
    })
    .await?;
    Ok(())
}

/// Moves a task from one of `from` to `to` when it is still there and `token` still owns it.
/// Moving into a lane state hands it a fresh token and lease; moving out of one clears them.
pub async fn move_task(
    id: u64,
    from: &[CampaignTaskStatus],
    to: CampaignTaskStatus,
    token: Option<&str>,
) -> laravel::Result<Option<CampaignTask>> {
    let mut query = CampaignTask::query()
        .filter(CampaignTask::id.eq(id))
        .filter(CampaignTask::status.is_in(from.to_vec()));
    query = match token {
        Some(token) => query.filter(CampaignTask::owner_token.eq(token.to_owned())),
        None => query,
    };
    let owned = CampaignTaskStatus::BUSY.contains(&to);
    let next_token = (owned && token.is_none()).then(new_token).or(token.map(str::to_owned));
    let moved = if owned {
        update!(query {
            status: to,
            owner_token: next_token,
            lease_until: Some(laravel::now() + LEASE_MINUTES.minutes()),
        })
        .await?
    } else {
        update!(query {
            status: to,
            owner_token: None::<String>,
            lease_until: None::<Timestamp>,
        })
        .await?
    };
    if moved == 0 {
        return Ok(None);
    }
    CampaignTask::find(id).await
}

/// A fresh owner token.
pub fn new_token() -> String {
    laravel::str::random(32)
}

/// Ends every live task of a campaign that just finished.
async fn close_tasks(campaign_id: u64) -> laravel::Result<()> {
    update!(CampaignTask::query()
        .filter(CampaignTask::campaign_id.eq(campaign_id))
        .filter(CampaignTask::status.is_in(CampaignTaskStatus::LIVE.to_vec())) {
        status: CampaignTaskStatus::Failed,
        last_error: Some("The mission ended.".to_owned()),
        owner_token: None::<String>,
        lease_until: None::<Timestamp>,
    })
    .await?;
    Ok(())
}

pub async fn found(id: u64) -> laravel::Result<Campaign> {
    match Campaign::find(id).await? {
        Some(campaign) => Ok(campaign),
        None => laravel::abort!(404),
    }
}

pub async fn repository(campaign: &Campaign) -> laravel::Result<Repository> {
    match Repository::find(campaign.repository_id).await? {
        Some(repo) => Ok(repo),
        None => laravel::abort!(404),
    }
}

pub async fn tasks(campaign_id: u64) -> laravel::Result<Vec<CampaignTask>> {
    CampaignTask::query()
        .filter(CampaignTask::campaign_id.eq(campaign_id))
        .order_by(CampaignTask::number)
        .get()
        .await
}

/// What the campaign has spent: its Claude calls and its lane runs.
pub async fn spend(campaign: &Campaign) -> laravel::Result<f64> {
    let reference = campaign.reference();
    let like = format!("{reference}:%");
    let calls = db::query!(
        "SELECT CAST(SUM(cost_usd) AS DOUBLE PRECISION) AS total FROM claude_usage_events
         WHERE reference = {reference} OR reference LIKE {like}"
    )
    .scalar::<Option<f64>>()
    .await?
    .flatten();
    let lanes: f64 = tasks(campaign.id).await?.iter().map(|task| task.cost_usd).sum();
    Ok(calls.unwrap_or(0.0) + lanes)
}

/// Takes one call from the campaign's cap. False when the cap is used up.
pub async fn take_call(campaign_id: u64) -> laravel::Result<bool> {
    let taken = db::query!(
        "UPDATE campaigns SET calls_used = calls_used + 1 WHERE id = {campaign_id} AND calls_used < calls_cap"
    )
    .statement()
    .await?;
    Ok(taken.rows_affected() > 0)
}

/// The forecast for a plan of `tasks` tasks: what earlier campaigns spent per task, else the
/// fallback rates, plus planning and the branch review.
pub async fn forecast(tasks: usize) -> laravel::Result<f64> {
    let per_task = history_per_task().await?.unwrap_or(COST_PER_TASK);
    Ok(COST_PLANNING + COST_REVIEW + per_task * tasks as f64)
}

async fn history_per_task() -> laravel::Result<Option<f64>> {
    let done = Campaign::query()
        .filter(Campaign::status.eq(CampaignStatus::Completed))
        .order_by(Campaign::id.desc())
        .limit(FORECAST_HISTORY)
        .get()
        .await?;
    let mut total = 0.0;
    let mut count = 0usize;
    for campaign in &done {
        let tasks = tasks(campaign.id).await?.len();
        if tasks == 0 {
            continue;
        }
        total += spend(campaign).await?;
        count += tasks;
    }
    Ok((count > 0 && total > 0.0).then(|| total / count as f64))
}

/// The feature branch for an issue: `anaya/<issue>-<slug>`.
pub fn feature_branch(number: u64, title: &str) -> String {
    let slug: String = title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .take(6)
        .collect::<Vec<_>>()
        .join("-");
    let slug: String = slug.chars().take(40).collect();
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        format!("anaya/{number}")
    } else {
        format!("anaya/{number}-{slug}")
    }
}

/// Whether a branch name is one Anaya may push: letters, digits and `._/-`, at most 200.
pub fn valid_branch(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && !name.starts_with(['-', '/', '.'])
        && !name.contains("..")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '/' | '-'))
}

/// The engineer branch of a task's lane.
pub fn engineer_branch(campaign: &Campaign, task: &CampaignTask) -> String {
    format!("{}-t{}", campaign.feature_branch, task.number)
}

/// The campaigns waiting on the owner, for the sidebar of Campaigns.
pub async fn badge() -> laravel::Result<u64> {
    cards::open_count().await
}

/// Clips untrusted or long text for storage.
pub fn clip(text: &str, max: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feature_branches_carry_the_issue_and_a_short_slug() {
        assert_eq!(
            feature_branch(42, "Add CSV export to Orders!"),
            "anaya/42-add-csv-export-to-orders"
        );
        assert_eq!(feature_branch(7, "???"), "anaya/7");
        assert!(valid_branch(&feature_branch(9, &"long words ".repeat(20))));
    }

    #[test]
    fn branch_names_are_safe() {
        assert!(valid_branch("main"));
        assert!(valid_branch("release/2.0"));
        assert!(!valid_branch("-x"));
        assert!(!valid_branch("a..b"));
        assert!(!valid_branch("a b"));
        assert!(!valid_branch(""));
    }

    #[test]
    fn clipping_keeps_short_text() {
        assert_eq!(clip("  hi  ", 10), "hi");
        assert_eq!(clip("abcdef", 4), "abc…");
    }
}
