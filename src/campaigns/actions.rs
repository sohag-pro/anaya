//! What the owner does to a campaign, and what each card's answer sets off. Every action is a
//! compare-and-set, so a stale page or a second tap gets "moved on" instead of acting twice.

use laravel::model::{create, update};
use laravel::time::Timestamp;
use serde_json::Value;

use crate::github::{Gh, IssueDetail};
use crate::models::{
    Campaign, CampaignCard, CampaignSource, CampaignStatus, CampaignTask, CampaignTaskStatus, CardKind, CardOption,
    Member, Repository,
};

use super::cards::{self, NewCard};
use super::engine::{self, DispatchLanes, Finalize, annotate, down};
use super::issues::{self, Milestone};
use super::planning::{self, PlanCampaign, ReviewPlan};
use super::{CALLS_CAP, Event, MOVED_ON, clip, move_task, record, transition};

/// A new campaign from an issue link: a proposal, or engaged at once.
pub struct Launch<'a> {
    pub url: &'a str,
    pub base_branch: Option<&'a str>,
    pub user_id: Option<u64>,
    pub source: CampaignSource,
    pub engage: bool,
}

/// Starts a campaign for an issue. Fails with words for the form.
pub async fn launch(launch: Launch<'_>) -> laravel::Result<Result<Campaign, String>> {
    let Some((repo_name, number)) = crate::github::parse_url(launch.url, "issues") else {
        return Ok(Err(
            "Paste the issue's link, such as https://github.com/example-org/example-app/issues/12.".into(),
        ));
    };
    let (owner, name) = repo_name.split_once('/').unwrap_or_default();
    let Some(repo) = crate::repositories::find(owner, name).await? else {
        return Ok(Err(format!("Add {repo_name} in Repositories first.")));
    };
    if !repo.is_usable() {
        return Ok(Err(format!(
            "{} is turned off or read-only in Repositories.",
            repo.full_name()
        )));
    }
    let base = launch
        .base_branch
        .map(str::trim)
        .filter(|base| !base.is_empty())
        .unwrap_or(&repo.default_branch)
        .to_owned();
    if !super::valid_branch(&base) {
        return Ok(Err(
            "Use a branch name of letters, digits, dots, dashes, underscores and slashes.".into(),
        ));
    }
    let url = format!("https://github.com/{}/issues/{number}", repo.full_name());
    if let Some(existing) = Campaign::query()
        .filter(Campaign::issue_url.eq(url.clone()))
        .filter(Campaign::status.is_in(CampaignStatus::OPEN.to_vec()))
        .first()
        .await?
    {
        return Ok(Err(format!("{} is already working on that issue.", existing.label())));
    }
    let gh = laravel::resolve::<dyn Gh>().await?;
    let issue = match gh.issue(&repo.full_name(), number).await {
        Ok(issue) => issue,
        Err(error) => return Ok(Err(format!("GitHub couldn't read the issue. {error}"))),
    };
    if issue.is_closed() {
        return Ok(Err("That issue is closed.".into()));
    }
    let campaign = create_from(&repo, &issue, &url, &base, launch.user_id, launch.source).await?;
    if launch.engage {
        return Ok(match engage(&campaign).await? {
            Ok(campaign) => Ok(campaign),
            Err(why) => Err(why),
        });
    }
    proposal_card(&campaign).await?;
    Ok(Ok(campaign))
}

async fn create_from(
    repo: &Repository,
    issue: &IssueDetail,
    url: &str,
    base: &str,
    user_id: Option<u64>,
    source: CampaignSource,
) -> laravel::Result<Campaign> {
    let cap = crate::settings::get_int(CALLS_CAP).await?.clamp(1, 10_000) as i32;
    let campaign = create!(Campaign {
        repository_id: repo.id,
        user_id: user_id,
        source: source,
        issue_url: url.to_owned(),
        issue_number: issue.number as i32,
        issue_title: clip(&issue.title, 500),
        issue_body: Some(clip(&issue.body, 60_000)),
        issue_labels: Some(laravel::db::Json(issue.labels.clone())),
        base_branch: base.to_owned(),
        feature_branch: super::feature_branch(issue.number, &issue.title),
        status: CampaignStatus::AwaitingApproval,
        calls_cap: cap,
    })
    .await?;
    if source == CampaignSource::IssueWatch {
        record(campaign.id, None, Member::System, Event::Proposed).await?;
    }
    Ok(campaign)
}

async fn proposal_card(campaign: &Campaign) -> laravel::Result<()> {
    cards::open(
        campaign,
        NewCard::new(
            CardKind::Proposal,
            Member::System,
            format!(
                "#{} {}. Engage it to let the PM read it and plan, or dismiss it.",
                campaign.issue_number, campaign.issue_title
            ),
        )
        .options(vec![
            CardOption::new("engage", "Engage"),
            CardOption::new("dismiss", "Dismiss").destructive(),
        ]),
    )
    .await?;
    Ok(())
}

/// The owner engages a proposal: the PM starts.
pub async fn engage(campaign: &Campaign) -> laravel::Result<Result<Campaign, String>> {
    let Some(mut campaign) =
        transition(campaign.id, &[CampaignStatus::AwaitingApproval], CampaignStatus::Intake).await?
    else {
        return Ok(Err(MOVED_ON.into()));
    };
    update!(campaign {
        engaged_at: Some(laravel::now()),
    })
    .await?;
    cards::withdraw_kinds(campaign.id, &[CardKind::Proposal]).await?;
    record(campaign.id, None, Member::Owner, Event::Engaged).await?;
    cards::say(
        campaign.id,
        Member::Pm,
        "I'm reading the issue now. I'll ask here if I need anything before I plan.",
    )
    .await?;
    issues::pickup(campaign.id).await?;
    PlanCampaign {
        campaign_id: campaign.id,
    }
    .dispatch()
    .await?;
    Ok(Ok(Campaign::find(campaign.id).await?.unwrap_or(campaign)))
}

/// The owner dismisses a proposal. The issue is never proposed again.
pub async fn dismiss(campaign: &Campaign) -> laravel::Result<bool> {
    let Some(campaign) = transition(
        campaign.id,
        &[CampaignStatus::AwaitingApproval],
        CampaignStatus::Aborted,
    )
    .await?
    else {
        return Ok(false);
    };
    record(
        campaign.id,
        None,
        Member::Owner,
        Event::Stopped {
            reason: "Dismissed by you.".into(),
        },
    )
    .await?;
    update!(Campaign::query().filter(Campaign::id.eq(campaign.id)) {
        last_error: Some("Dismissed by you.".to_owned()),
        inbox_dismissed_at: Some(laravel::now()),
    })
    .await?;
    Ok(true)
}

/// The owner approves the plan: the feature branch is made and the build starts.
pub async fn proceed(campaign: &Campaign) -> laravel::Result<Result<(), String>> {
    let repo = super::repository(campaign).await?;
    let gh = laravel::resolve::<dyn Gh>().await?;
    if campaign.status == CampaignStatus::AwaitingPlanApproval
        && let Err(error) = gh
            .create_branch(&repo.full_name(), &campaign.feature_branch, &campaign.base_branch)
            .await
    {
        return Ok(Err(format!("GitHub couldn't make the feature branch. {error}")));
    }
    let Some(mut campaign) = transition(
        campaign.id,
        &[CampaignStatus::AwaitingPlanApproval],
        CampaignStatus::Running,
    )
    .await?
    else {
        return Ok(Err(MOVED_ON.into()));
    };
    update!(campaign {
        approved_at: Some(laravel::now()),
    })
    .await?;
    cards::withdraw_kinds(campaign.id, &[CardKind::PlanApproval]).await?;
    record(campaign.id, None, Member::Owner, Event::PlanApproved).await?;
    issues::milestone(campaign.id, Milestone::PlanApproved).await?;
    issues::milestone(campaign.id, Milestone::BuildStarted).await?;
    if crate::runner::enabled() {
        let env = crate::runner::environment_for(Some(campaign.id), &repo).await?;
        let _ = crate::runner::arm(&env, None).await?;
    }
    DispatchLanes.dispatch().await?;
    Ok(Ok(()))
}

/// The owner holds the plan: the campaign pauses at the gate.
pub async fn hold(campaign: &Campaign) -> laravel::Result<bool> {
    if campaign.status != CampaignStatus::AwaitingPlanApproval {
        return Ok(false);
    }
    record(campaign.id, None, Member::Owner, Event::Held).await?;
    pause(campaign.id, "You held the plan.").await
}

/// Pauses a campaign where it is. Resume returns it there.
pub async fn pause(campaign_id: u64, reason: &str) -> laravel::Result<bool> {
    let Some(before) = Campaign::find(campaign_id).await? else {
        return Ok(false);
    };
    if !CampaignStatus::HOLDABLE.contains(&before.status) {
        return Ok(false);
    }
    let Some(mut campaign) = transition(campaign_id, &[before.status], CampaignStatus::Paused).await? else {
        return Ok(false);
    };
    update!(campaign {
        paused_from: Some(before.status),
    })
    .await?;
    record(
        campaign_id,
        None,
        Member::System,
        Event::Paused {
            reason: clip(reason, 500),
        },
    )
    .await?;
    Ok(true)
}

/// Resumes a paused campaign where it stopped, and runs that step again.
pub async fn resume(campaign: &Campaign) -> laravel::Result<bool> {
    let to = campaign.paused_from.unwrap_or(CampaignStatus::Running);
    let Some(mut campaign) = transition(campaign.id, &[CampaignStatus::Paused], to).await? else {
        return Ok(false);
    };
    update!(campaign {
        paused_from: None::<CampaignStatus>,
        limit_until: None::<Timestamp>,
        last_error: None::<String>,
    })
    .await?;
    record(campaign.id, None, Member::Owner, Event::Resumed).await?;
    kick(&campaign).await?;
    Ok(true)
}

/// Runs the job a campaign's status waits on. Safe to call twice: each job checks its status.
pub async fn kick(campaign: &Campaign) -> laravel::Result<()> {
    match campaign.status {
        CampaignStatus::Intake | CampaignStatus::Interviewing | CampaignStatus::Refining => {
            PlanCampaign {
                campaign_id: campaign.id,
            }
            .dispatch()
            .await?;
        }
        CampaignStatus::PlanReview => {
            ReviewPlan {
                campaign_id: campaign.id,
            }
            .dispatch()
            .await?;
        }
        CampaignStatus::Running => {
            for task in super::tasks(campaign.id).await? {
                if task.status == CampaignTaskStatus::Qa {
                    engine::check(campaign, &task).await?;
                }
            }
            DispatchLanes.dispatch().await?;
            engine::settle(campaign.id).await?;
        }
        CampaignStatus::Merging => {
            Finalize {
                campaign_id: campaign.id,
            }
            .dispatch()
            .await?;
        }
        CampaignStatus::BranchReview => engine::review_done(campaign.id).await?,
        _ => {}
    }
    Ok(())
}

/// The owner stops a campaign.
pub async fn abort(campaign: &Campaign, reason: &str) -> laravel::Result<bool> {
    let from: Vec<CampaignStatus> = CampaignStatus::OPEN
        .iter()
        .copied()
        .filter(|status| *status != CampaignStatus::AwaitingApproval)
        .collect();
    let Some(campaign) = transition(campaign.id, &from, CampaignStatus::Aborted).await? else {
        return Ok(false);
    };
    update!(Campaign::query().filter(Campaign::id.eq(campaign.id)) {
        last_error: Some(clip(reason, 500)),
    })
    .await?;
    record(
        campaign.id,
        None,
        Member::Owner,
        Event::Stopped {
            reason: clip(reason, 500),
        },
    )
    .await?;
    issues::milestone(campaign.id, Milestone::Stopped).await?;
    Ok(true)
}

/// A campaign that just failed: the reason, the issue comment and the Inbox card.
pub async fn failed(campaign: &Campaign, reason: &str) -> laravel::Result<()> {
    update!(Campaign::query().filter(Campaign::id.eq(campaign.id)) {
        last_error: Some(clip(reason, 500)),
    })
    .await?;
    record(
        campaign.id,
        None,
        Member::System,
        Event::Stopped {
            reason: clip(reason, 500),
        },
    )
    .await?;
    issues::milestone(campaign.id, Milestone::Failed).await?;
    cards::open(
        campaign,
        NewCard::new(CardKind::Failed, Member::Pm, clip(reason, 1000))
            .options(vec![CardOption::new("dismiss", "Dismiss")]),
    )
    .await?;
    Ok(())
}

/// The umbrella pull request is ready: the owner reviews it.
pub async fn ready(campaign: &Campaign) -> laravel::Result<()> {
    let Some(campaign) = transition(
        campaign.id,
        &[CampaignStatus::BranchReview],
        CampaignStatus::ReadyForReview,
    )
    .await?
    else {
        return Ok(());
    };
    issues::milestone(campaign.id, Milestone::PrReady).await?;
    cards::open(
        &campaign,
        NewCard::new(
            CardKind::PrReady,
            Member::Pm,
            format!(
                "The pull request for #{} is ready for your review: {}",
                campaign.issue_number,
                campaign.umbrella_pr_url.clone().unwrap_or_default()
            ),
        )
        .options(vec![CardOption::new("dismiss", "Dismiss")]),
    )
    .await?;
    Ok(())
}

/// Starts a new campaign from a stopped one's last approved plan, once. The code starts fresh.
pub async fn reengage(campaign: &Campaign) -> laravel::Result<Result<Campaign, String>> {
    if !matches!(campaign.status, CampaignStatus::Aborted | CampaignStatus::Failed) {
        return Ok(Err("Only a stopped or failed campaign can be re-engaged.".into()));
    }
    if campaign.reengaged_as_id.is_some() {
        return Ok(Err("This campaign was already re-engaged.".into()));
    }
    let Some(plan) = campaign
        .current_plan()
        .cloned()
        .filter(|_| campaign.approved_at.is_some())
    else {
        return Ok(Err("Only a campaign whose plan you approved can be re-engaged.".into()));
    };
    let fresh = create!(Campaign {
        repository_id: campaign.repository_id,
        user_id: campaign.user_id,
        source: CampaignSource::Owner,
        issue_url: campaign.issue_url.clone(),
        issue_number: campaign.issue_number,
        issue_title: campaign.issue_title.clone(),
        issue_body: campaign.issue_body.clone(),
        issue_labels: campaign.issue_labels.clone(),
        base_branch: campaign.base_branch.clone(),
        feature_branch: format!("{}-r{}", campaign.feature_branch, campaign.id),
        status: CampaignStatus::PlanReview,
        calls_cap: campaign.calls_cap,
        reengaged_from_id: Some(campaign.id),
        engaged_at: Some(laravel::now()),
    })
    .await?;
    let claimed = update!(Campaign::query()
        .filter(Campaign::id.eq(campaign.id))
        .filter(Campaign::reengaged_as_id.is_null()) {
        reengaged_as_id: Some(fresh.id),
    })
    .await?;
    if claimed == 0 {
        Campaign::query().filter(Campaign::id.eq(fresh.id)).delete().await?;
        return Ok(Err("This campaign was already re-engaged.".into()));
    }
    record(
        campaign.id,
        None,
        Member::Owner,
        Event::Reengaged { campaign: fresh.id },
    )
    .await?;
    record(fresh.id, None, Member::Owner, Event::Engaged).await?;
    planning::install(&fresh, plan, &[CampaignStatus::PlanReview]).await?;
    Ok(Ok(Campaign::find(fresh.id).await?.unwrap_or(fresh)))
}

/// Raises the call cap and carries on.
pub async fn raise_cap(campaign: &Campaign, by: i32) -> laravel::Result<bool> {
    if !campaign.status.is_open() || !(1..=500).contains(&by) {
        return Ok(false);
    }
    let cap = campaign.calls_cap + by;
    update!(Campaign::query().filter(Campaign::id.eq(campaign.id)) {
        calls_cap: cap,
    })
    .await?;
    record(campaign.id, None, Member::Owner, Event::CapRaised { by, cap }).await?;
    cards::withdraw_kinds_without_task(campaign.id, CardKind::Budget).await?;
    let campaign = super::found(campaign.id).await?;
    kick(&campaign).await?;
    Ok(true)
}

/// Runs the umbrella pull request step again after it failed.
pub async fn retry_finalize(campaign: &Campaign) -> laravel::Result<bool> {
    if campaign.status != CampaignStatus::Paused || campaign.paused_from != Some(CampaignStatus::Merging) {
        return Ok(false);
    }
    resume(campaign).await
}

/// Reads reviewer feedback now and starts a round, even past the automatic rounds.
pub async fn sweep(campaign: &Campaign) -> laravel::Result<bool> {
    if campaign.status != CampaignStatus::ReadyForReview {
        return Ok(false);
    }
    super::feedback::CollectFeedback {
        campaign_id: campaign.id,
        forced: true,
    }
    .dispatch()
    .await?;
    Ok(true)
}

/// Acts on an answered card. Returns what to tell the owner, or why nothing happened.
pub async fn on_answer(
    card: &CampaignCard,
    option: &CardOption,
    text: Option<&str>,
) -> laravel::Result<Result<String, String>> {
    let campaign = super::found(card.campaign_id).await?;
    let task = match card.task_id {
        Some(id) => CampaignTask::find(id).await?,
        None => None,
    };
    let label = campaign.label();
    let id = option.id.as_str();
    let done = |text: String| Ok(Ok(text));
    match (card.kind, id) {
        (CardKind::Question, _) => {
            let answer = text.map(str::to_owned).unwrap_or_else(|| option.label.clone());
            if let Some(task) = task {
                annotate(
                    &task,
                    "answer",
                    &format!("You asked: {}\nThe owner answered: {answer}", card.body),
                )
                .await?;
                if move_task(
                    task.id,
                    &[CampaignTaskStatus::Blocked],
                    CampaignTaskStatus::Queued,
                    None,
                )
                .await?
                .is_some()
                {
                    DispatchLanes.dispatch().await?;
                }
            } else {
                planning::interview_answered(campaign.id).await?;
            }
            done(format!("Sent. {label} carries on with your answer."))
        }
        (CardKind::PlanApproval, "proceed") => match proceed(&campaign).await? {
            Ok(()) => done(format!("Approved. {label} starts the build.")),
            Err(why) => {
                reopen(card).await?;
                Ok(Err(why))
            }
        },
        (CardKind::PlanApproval, "hold") => {
            hold(&campaign).await?;
            done(format!("Held. {label} waits until you resume it."))
        }
        (CardKind::ChangeConfirm, "confirm") => {
            let actions = card.meta_value("actions").cloned().unwrap_or(Value::Null);
            let applied = super::chat::apply(&campaign, &actions).await?;
            done(format!("Confirmed. {applied}"))
        }
        (CardKind::ChangeConfirm, _) => done("Withdrawn. The plan stays as it was.".into()),
        (CardKind::Proposal, "engage") => match engage(&campaign).await? {
            Ok(_) => done(format!("Engaged. The PM of {label} is reading the issue.")),
            Err(why) => Ok(Err(why)),
        },
        (CardKind::Proposal, "dismiss") => {
            dismiss(&campaign).await?;
            done(format!("Dismissed. {label} won't be proposed again."))
        }
        (_, "abort") => {
            abort(&campaign, "Stopped by you.").await?;
            done(format!("Stopped {label}."))
        }
        (CardKind::TaskStuck | CardKind::EnvFault, "retry") | (CardKind::Budget, "more") => {
            let Some(task) = task else {
                return Ok(Err("That task is gone.".into()));
            };
            if card.kind == CardKind::Budget || task.attempts >= task.max_attempts {
                update!(CampaignTask::query().filter(CampaignTask::id.eq(task.id)) {
                    max_attempts: task.max_attempts.max(task.attempts) + engine::MORE_RUNS,
                })
                .await?;
            }
            if card.kind == CardKind::EnvFault {
                engine::repair_environment(&campaign).await?;
            }
            requeue_held(&campaign, &task, "you asked for another run").await?;
            done(format!("Running task {} again.", task.number))
        }
        (CardKind::TaskStuck, "guidance") => {
            let Some(task) = task else {
                return Ok(Err("That task is gone.".into()));
            };
            annotate(&task, "guidance", text.unwrap_or_default()).await?;
            requeue_held(&campaign, &task, "with your guidance").await?;
            done(format!("Running task {} again with your guidance.", task.number))
        }
        (CardKind::TaskStuck | CardKind::Budget, "drop") => {
            let Some(task) = task else {
                return Ok(Err("That task is gone.".into()));
            };
            down(campaign.id, &task, "Dropped by you.").await?;
            done(format!("Dropped task {}.", task.number))
        }
        (CardKind::Budget, raise) if raise.starts_with("raise") => {
            let by: i32 = raise.trim_start_matches("raise").parse().unwrap_or(25);
            raise_cap(&campaign, by).await?;
            done(format!("Raised the cap by {by} calls. {label} carries on."))
        }
        (CardKind::Untested, "waive") => {
            let Some(task) = task else {
                return Ok(Err("That task is gone.".into()));
            };
            let head = card
                .meta_value("head_sha")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            annotate(&task, "waiver", &format!("{head}:{}", text.unwrap_or_default())).await?;
            if let Some(task) = move_task(task.id, &[CampaignTaskStatus::Held], CampaignTaskStatus::Qa, None).await? {
                engine::check(&campaign, &task).await?;
            }
            done(format!(
                "Waived. QA passes task {} at this head.",
                card.task_id.unwrap_or_default()
            ))
        }
        (CardKind::Untested, "rebuild") => {
            let Some(task) = task else {
                return Ok(Err("That task is gone.".into()));
            };
            engine::repair_environment(&campaign).await?;
            requeue_held(&campaign, &task, "the environment was rebuilt").await?;
            done(format!(
                "Rebuilding the environment, then task {} runs again.",
                task.number
            ))
        }
        (CardKind::CiApproval, "approve") => {
            let Some(task) = task else {
                return Ok(Err("That task is gone.".into()));
            };
            let head = card.meta_value("head_sha").and_then(Value::as_str).unwrap_or_default();
            if task.head_sha.as_deref() != Some(head) {
                return Ok(Err("The task moved past the head you reviewed.".into()));
            }
            annotate(&task, "ci_approved", head).await?;
            if let Some(task) = move_task(task.id, &[CampaignTaskStatus::Held], CampaignTaskStatus::Qa, None).await? {
                engine::check(&campaign, &task).await?;
            }
            done(format!("Approved. {label} pushes exactly the diff you reviewed."))
        }
        (CardKind::CiApproval, "reject") => {
            let Some(task) = task else {
                return Ok(Err("That task is gone.".into()));
            };
            annotate(
                &task,
                "guidance",
                "Leave the CI files alone; the owner didn't approve that change.",
            )
            .await?;
            requeue_held(&campaign, &task, "you sent the CI change back").await?;
            done(format!(
                "Sent back. Task {} runs again without the CI change.",
                task.number
            ))
        }
        (CardKind::PartialDelivery, "open") => {
            if transition(campaign.id, &[CampaignStatus::Running], CampaignStatus::Merging)
                .await?
                .is_some()
            {
                Finalize {
                    campaign_id: campaign.id,
                }
                .dispatch()
                .await?;
            }
            done(format!("Opening the pull request with what landed in {label}."))
        }
        (CardKind::PartialDelivery, "retry") => {
            for task in super::tasks(campaign.id).await? {
                if task.status == CampaignTaskStatus::Failed && !engine::dropped(&task) {
                    update!(CampaignTask::query().filter(CampaignTask::id.eq(task.id)) {
                        status: CampaignTaskStatus::Queued,
                        max_attempts: task.attempts + engine::MORE_RUNS,
                        last_error: None::<String>,
                    })
                    .await?;
                }
            }
            DispatchLanes.dispatch().await?;
            done(format!("Running the downed tasks of {label} again."))
        }
        (CardKind::PrReady | CardKind::Failed, "dismiss") => {
            update!(Campaign::query().filter(Campaign::id.eq(campaign.id)) {
                inbox_dismissed_at: Some(laravel::now()),
            })
            .await?;
            done("Dismissed.".into())
        }
        _ => Ok(Err("That answer doesn't apply any more.".into())),
    }
}

/// Puts a held or blocked task back in the queue and wakes the scheduler.
async fn requeue_held(campaign: &Campaign, task: &CampaignTask, reason: &str) -> laravel::Result<()> {
    let from = [CampaignTaskStatus::Held, CampaignTaskStatus::Blocked];
    if move_task(task.id, &from, CampaignTaskStatus::Queued, None)
        .await?
        .is_some()
    {
        record(
            campaign.id,
            Some(task.id),
            Member::Owner,
            Event::TaskRequeued {
                number: task.number,
                reason: reason.into(),
            },
        )
        .await?;
        DispatchLanes.dispatch().await?;
    }
    Ok(())
}

/// Opens an answered card again, when acting on the answer failed.
async fn reopen(card: &CampaignCard) -> laravel::Result<()> {
    update!(CampaignCard::query().filter(CampaignCard::id.eq(card.id)) {
        status: crate::models::CardStatus::Open,
        answer: None::<String>,
        answered_with: None::<String>,
        answered_at: None::<Timestamp>,
    })
    .await?;
    Ok(())
}
