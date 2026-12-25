//! The campaign's side of the GitHub issue: the issue watcher's proposals, the pickup notice,
//! milestone comments, the closure guard and closing the issue once the pull request merged.
//!
//! Comments are fixed templates with a marker, so a rebuilt database never posts one twice. They
//! never carry costs, limits, models, errors, diffs or test output, and a failed comment never
//! touches the campaign.

use laravel::queue::{Queueable, job};
use laravel::time::ToSpan;

use crate::github::{Gh, MARKER};
use crate::models::{Campaign, CampaignEvent, CampaignSource, CampaignStatus, IssueComments, Member, User};

use super::actions::{self, Launch};
use super::{Event, ISSUE_MAX_AGE, ISSUE_WATCH, record};

const FOOTER: &str = "_Project Anaya · AI command center_";
const PICKUP_MARKER: &str = "<!-- anaya:pickup -->";
const CLOSE_MARKER: &str = "<!-- anaya:issue-close -->";

/// The moments a campaign comments on its issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Milestone {
    PlanApproved,
    BuildStarted,
    PrReady,
    Stopped,
    Failed,
    NoChanges,
    Superseded,
}

impl Milestone {
    pub fn key(self) -> &'static str {
        match self {
            Milestone::PlanApproved => "plan_approved",
            Milestone::BuildStarted => "build_started",
            Milestone::PrReady => "pr_ready",
            Milestone::Stopped => "stopped",
            Milestone::Failed => "failed",
            Milestone::NoChanges => "no_changes",
            Milestone::Superseded => "superseded",
        }
    }

    /// Whether the repository's comment setting posts this one. Minimal is the default.
    pub fn posts(self, setting: Option<IssueComments>) -> bool {
        match setting.unwrap_or(IssueComments::Minimal) {
            IssueComments::Off => false,
            IssueComments::Milestones => true,
            IssueComments::Minimal => self != Milestone::PlanApproved,
        }
    }
}

/// Whether issue or plan text touches something whose plan detail stays off a public issue.
pub fn sensitive(text: &str) -> bool {
    let pattern = regex::Regex::new(
        r"(?i)\b(o?auth|authentication|authorization|login|passwords?|tokens?|payments?|billing|pii|personal data|permissions?|roles?)\b",
    )
    .expect("valid pattern");
    pattern.is_match(text)
}

/// The fixed text of a milestone comment.
pub fn body(campaign: &Campaign, milestone: Milestone) -> String {
    let text = match milestone {
        Milestone::PlanApproved => {
            let plan = campaign.current_plan().cloned().unwrap_or_default();
            let count = plan.tasks.len();
            let tasks = if count == 1 {
                "1 task".to_owned()
            } else {
                format!("{count} tasks")
            };
            let private = format!(
                "{} {} {}",
                campaign.issue_title,
                campaign.issue_body.as_deref().unwrap_or(""),
                plan.summary
            );
            if sensitive(&private) {
                format!("The plan for this issue is approved, with {tasks}.")
            } else {
                let mut text = format!("The plan for this issue is approved, with {tasks}:\n\n");
                for (index, task) in plan.tasks.iter().enumerate() {
                    text.push_str(&format!("{}. {}\n", index + 1, super::clip(&task.title, 200)));
                }
                text
            }
        }
        Milestone::BuildStarted => "Work on this issue has started.".into(),
        Milestone::PrReady => format!(
            "A pull request for this issue is ready for review: {}",
            campaign.umbrella_pr_url.clone().unwrap_or_default()
        ),
        Milestone::Stopped => "Work on this issue was stopped by the owner.".into(),
        Milestone::Failed => "Work on this issue stopped after an unrecoverable error.".into(),
        Milestone::NoChanges => "Anaya looked into this issue and found nothing to change.".into(),
        Milestone::Superseded => "A newer campaign took over this issue.".into(),
    };
    format!(
        "{text}\n\n{FOOTER}\n<!-- anaya:c{}:{} -->",
        campaign.id,
        milestone.key()
    )
}

async fn already(campaign_id: u64, key: &str) -> laravel::Result<bool> {
    let events = CampaignEvent::query()
        .filter(CampaignEvent::campaign_id.eq(campaign_id))
        .filter(CampaignEvent::kind.eq("commented"))
        .get()
        .await?;
    Ok(events
        .iter()
        .any(|row| matches!(Event::read(row), Some(Event::Commented { milestone }) if milestone == key)))
}

/// Posts a milestone comment once, when the repository's setting allows it. Never fails.
pub async fn milestone(campaign_id: u64, milestone: Milestone) -> laravel::Result<()> {
    let Some(campaign) = Campaign::find(campaign_id).await? else {
        return Ok(());
    };
    let repo = super::repository(&campaign).await?;
    if !milestone.posts(repo.issue_comments) || already(campaign.id, milestone.key()).await? {
        return Ok(());
    }
    let marker = format!("<!-- anaya:c{}:{} -->", campaign.id, milestone.key());
    post(&campaign, milestone.key(), &marker, &body(&campaign, milestone)).await
}

/// The pickup notice, once per issue ever.
pub async fn pickup(campaign_id: u64) -> laravel::Result<()> {
    let Some(campaign) = Campaign::find(campaign_id).await? else {
        return Ok(());
    };
    let repo = super::repository(&campaign).await?;
    if repo.issue_comments == Some(IssueComments::Off) || already(campaign.id, "pickup").await? {
        return Ok(());
    }
    let text = format!(
        "Anaya picked up this issue. Its campaign team will plan the work and report back here.\n\n{FOOTER}\n{PICKUP_MARKER}"
    );
    post(&campaign, "pickup", PICKUP_MARKER, &text).await
}

/// Comments and closes the issue once the umbrella pull request merged. GitHub only closes
/// linked issues from the default branch, so Anaya does it itself.
pub async fn close(campaign: &Campaign) -> laravel::Result<()> {
    if already(campaign.id, "closed").await? {
        return Ok(());
    }
    let repo = super::repository(campaign).await?;
    let text = format!(
        "This issue was resolved by {}.\n\n{FOOTER}\n{CLOSE_MARKER}",
        campaign.umbrella_pr_url.clone().unwrap_or_default()
    );
    post(campaign, "closed", CLOSE_MARKER, &text).await?;
    let gh = laravel::resolve::<dyn Gh>().await?;
    if let Err(error) = gh.close_issue(&repo.full_name(), campaign.issue_number as u64).await {
        tracing::warn!(campaign = campaign.id, %error, "couldn't close the issue");
    }
    Ok(())
}

async fn post(campaign: &Campaign, key: &str, marker: &str, text: &str) -> laravel::Result<()> {
    let repo = super::repository(campaign).await?.full_name();
    let number = campaign.issue_number as u64;
    let gh = laravel::resolve::<dyn Gh>().await?;
    let seen = match gh.issue(&repo, number).await {
        Ok(issue) => issue.comments.iter().any(|comment| comment.body.contains(marker)),
        Err(_) => false,
    };
    if !seen && let Err(error) = gh.comment_on_issue(&repo, number, text).await {
        tracing::warn!(campaign = campaign.id, %error, "couldn't comment on the issue");
        record(
            campaign.id,
            None,
            Member::System,
            Event::CommentFailed {
                milestone: key.to_owned(),
            },
        )
        .await?;
        return Ok(());
    }
    record(
        campaign.id,
        None,
        Member::System,
        Event::Commented {
            milestone: key.to_owned(),
        },
    )
    .await
}

/// Whether a comment body is one of Anaya's.
pub fn is_ours(body: &str) -> bool {
    body.contains(MARKER) || body.contains("<!-- anaya:")
}

/// Turns issues assigned to the account into proposals. One proposal per issue, ever.
#[derive(Queueable)]
pub struct WatchIssues;

#[job(unique_for = 5.minutes(), tries = 1, timeout = 5.minutes())]
impl WatchIssues {
    async fn handle(self) -> laravel::Result<()> {
        watch().await.map(|_| ())
    }
}

/// One look at the assigned issues. Returns how many proposals it made.
pub async fn watch() -> laravel::Result<usize> {
    if !crate::settings::get_bool(ISSUE_WATCH).await? {
        return Ok(0);
    }
    let gh = laravel::resolve::<dyn Gh>().await?;
    let assigned = match gh.assigned_issues().await {
        Ok(list) => list,
        Err(error) => {
            tracing::warn!(%error, "issue watch couldn't read assigned issues");
            return Ok(0);
        }
    };
    let max_age = crate::settings::get_int(ISSUE_MAX_AGE).await?.clamp(1, 365);
    let since = (laravel::now() - (max_age * 24).hours()).timestamp();
    let owner = User::query().order_by(User::id).first().await?.map(|user| user.id);
    let mut made = 0;
    for found in assigned {
        if found.issue.updated_at < since || !found.issue.state.eq_ignore_ascii_case("open") {
            continue;
        }
        let (owner_name, name) = found.repo.split_once('/').unwrap_or_default();
        let Some(repo) = crate::repositories::find(owner_name, name).await? else {
            continue;
        };
        if !repo.is_usable() {
            continue;
        }
        let url = format!("https://github.com/{}/issues/{}", repo.full_name(), found.issue.number);
        if Campaign::query()
            .filter(Campaign::issue_url.eq(url.clone()))
            .count()
            .await?
            > 0
        {
            continue;
        }
        let launched = actions::launch(Launch {
            url: &url,
            base_branch: None,
            user_id: owner,
            source: CampaignSource::IssueWatch,
            engage: false,
        })
        .await?;
        if launched.is_ok() {
            made += 1;
        }
    }
    Ok(made)
}

/// Stands down campaigns whose issue closed before the pull request opened. Once the pull
/// request exists, a closed issue is the success path.
pub async fn guard_closures() -> laravel::Result<()> {
    let open = Campaign::query()
        .filter(Campaign::status.is_in(CampaignStatus::OPEN.to_vec()))
        .filter(Campaign::umbrella_pr_url.is_null())
        .get()
        .await?;
    if open.is_empty() {
        return Ok(());
    }
    let gh = laravel::resolve::<dyn Gh>().await?;
    for campaign in open {
        let repo = super::repository(&campaign).await?;
        let Ok(issue) = gh.issue(&repo.full_name(), campaign.issue_number as u64).await else {
            continue;
        };
        if !issue.is_closed() {
            continue;
        }
        if campaign.status == CampaignStatus::AwaitingApproval {
            actions::dismiss(&campaign).await?;
        } else {
            actions::abort(&campaign, "The issue was closed before delivery.").await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimal_skips_plan_detail_and_off_posts_nothing() {
        assert!(Milestone::BuildStarted.posts(None));
        assert!(!Milestone::PlanApproved.posts(None));
        assert!(Milestone::PlanApproved.posts(Some(IssueComments::Milestones)));
        assert!(!Milestone::PrReady.posts(Some(IssueComments::Off)));
    }

    #[test]
    fn security_words_withhold_plan_detail() {
        assert!(sensitive("Fix the login redirect"));
        assert!(sensitive("Rotate API tokens"));
        assert!(sensitive("Billing page"));
        assert!(!sensitive("Add CSV export to orders"));
        assert!(!sensitive("Author list"), "auth only matches as a word");
    }
}
