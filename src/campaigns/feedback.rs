//! Reviewer feedback on the umbrella pull request. Every few minutes the campaign reads new
//! reviews, unresolved threads and comments; the lead sorts them into fixes, answers and skips;
//! fixes become tasks and the campaign runs again. When the round lands, each comment gets a
//! reply saying what happened and its thread is resolved. A merged pull request completes the
//! campaign; a closed one ends it.

use std::collections::BTreeMap;

use laravel::model::{create, update};
use laravel::queue::{Queueable, job};
use serde::Deserialize;
use serde_json::Value;

use crate::claude::Model;
use crate::github::Gh;
use crate::models::{
    Campaign, CampaignFeedback, CampaignStatus, CampaignTask, CampaignTaskStatus, CardKind, Disposition,
    FeedbackSource, FeedbackStatus, Member, PlannedTask, TaskKind,
};
use crate::repositories::lessons;

use super::cards;
use super::engine::DispatchLanes;
use super::planning::{self, Asked, ask};
use super::{Event, FEEDBACK_ROUNDS, MAX_FIXES_PER_ROUND, clip, record, transition};

const TRIAGE: &str = include_str!("../../resources/prompts/campaigns/feedback.md");
const LESSONS: &str = include_str!("../../resources/prompts/campaigns/lessons.md");

/// Reads the umbrella pull request: its state, then new feedback.
#[derive(Queueable)]
pub struct CollectFeedback {
    pub campaign_id: u64,
    /// The owner asked for a round, past the automatic ones.
    pub forced: bool,
}

#[job(tries = 1, timeout = 5.minutes())]
impl CollectFeedback {
    async fn handle(self) -> laravel::Result<()> {
        collect(self.campaign_id, self.forced).await
    }
}

pub async fn collect(campaign_id: u64, forced: bool) -> laravel::Result<()> {
    let Some(campaign) = Campaign::find(campaign_id).await? else {
        return Ok(());
    };
    let Some(number) = campaign.umbrella_pr_number else {
        return Ok(());
    };
    if campaign.status != CampaignStatus::ReadyForReview {
        return Ok(());
    }
    let repo = super::repository(&campaign).await?.full_name();
    let gh = laravel::resolve::<dyn Gh>().await?;
    let Ok(pull) = gh.pull_request(&repo, number as u64).await else {
        return Ok(());
    };
    if pull.merged_at.is_some() {
        return complete(&campaign).await;
    }
    if pull.state.eq_ignore_ascii_case("closed") {
        transition(campaign.id, &[CampaignStatus::ReadyForReview], CampaignStatus::Closed).await?;
        return Ok(());
    }
    let Ok(items) = gh.pull_feedback(&repo, number as u64).await else {
        return Ok(());
    };
    let round = campaign.feedback_rounds + 1;
    let mut fresh = 0;
    for item in items {
        if item.body.trim().is_empty() || super::issues::is_ours(&item.body) {
            continue;
        }
        let source = match item.source.as_str() {
            "review" => FeedbackSource::Review,
            "thread" => FeedbackSource::Thread,
            _ => FeedbackSource::Comment,
        };
        let known = CampaignFeedback::query()
            .filter(CampaignFeedback::campaign_id.eq(campaign.id))
            .filter(CampaignFeedback::source.eq(source))
            .filter(CampaignFeedback::github_id.eq(item.id.clone()))
            .count()
            .await?;
        if known > 0 {
            continue;
        }
        create!(CampaignFeedback {
            campaign_id: campaign.id,
            round: round,
            source: source,
            github_id: clip(&item.id, 100),
            thread_id: item.thread_id.map(|id| clip(&id, 100)),
            author: item.author.map(|author| clip(&author, 100)),
            body: clip(&item.body, 6000),
            path: item.path.map(|path| clip(&path, 500)),
            line: item.line.map(|line| line.min(i32::MAX as u64) as i32),
            url: item.url.map(|url| clip(&url, 500)),
            status: FeedbackStatus::New,
        })
        .await?;
        fresh += 1;
    }
    let mut campaign = campaign;
    update!(campaign {
        feedback_checked_at: Some(laravel::now()),
    })
    .await?;
    let waiting = pending(campaign.id).await?;
    if waiting.is_empty() {
        return Ok(());
    }
    let auto = crate::settings::get_int(FEEDBACK_ROUNDS).await?;
    if !forced && i64::from(campaign.feedback_rounds) >= auto {
        return Ok(());
    }
    update!(campaign { feedback_rounds += 1 }).await?;
    update!(CampaignFeedback::query()
        .filter(CampaignFeedback::campaign_id.eq(campaign.id))
        .filter(CampaignFeedback::status.eq(FeedbackStatus::New)) {
        round: round,
    })
    .await?;
    record(
        campaign.id,
        None,
        Member::Lead,
        Event::FeedbackCollected {
            round,
            items: fresh.max(waiting.len()),
        },
    )
    .await?;
    TriageFeedback {
        campaign_id: campaign.id,
        round,
    }
    .dispatch()
    .await?;
    Ok(())
}

async fn pending(campaign_id: u64) -> laravel::Result<Vec<CampaignFeedback>> {
    CampaignFeedback::query()
        .filter(CampaignFeedback::campaign_id.eq(campaign_id))
        .filter(CampaignFeedback::status.eq(FeedbackStatus::New))
        .order_by(CampaignFeedback::id)
        .get()
        .await
}

#[derive(Deserialize)]
struct Sorted {
    id: u64,
    disposition: Disposition,
    #[serde(default)]
    reply: Option<String>,
    #[serde(default)]
    fix: Option<Fix>,
}

#[derive(Deserialize, Clone)]
struct Fix {
    title: String,
    what: String,
    why: String,
    how: String,
    #[serde(default)]
    scope: Vec<String>,
}

/// The lead sorts one round of feedback.
#[derive(Queueable)]
pub struct TriageFeedback {
    pub campaign_id: u64,
    pub round: i32,
}

#[job(tries = 1, timeout = 20.minutes())]
impl TriageFeedback {
    async fn handle(self) -> laravel::Result<()> {
        let Some(campaign) = Campaign::find(self.campaign_id).await? else {
            return Ok(());
        };
        if campaign.status != CampaignStatus::ReadyForReview {
            return Ok(());
        }
        let items = pending(campaign.id).await?;
        if items.is_empty() {
            return Ok(());
        }
        let listed: Vec<Value> = items
            .iter()
            .map(|item| {
                serde_json::json!({
                    "id": item.id,
                    "source": item.source,
                    "author": item.author,
                    "path": item.path,
                    "line": item.line,
                    "body": item.body,
                })
            })
            .collect();
        let context = format!(
            "<<<UNTRUSTED_REVIEW_COMMENTS>>>\n{}\n<<<END_UNTRUSTED_REVIEW_COMMENTS>>>\n\n## The plan\n\n{}",
            serde_json::to_string_pretty(&listed).unwrap_or_default(),
            campaign
                .current_plan()
                .map(|plan| plan.summary.clone())
                .unwrap_or_default()
        );
        let value = match ask(&campaign, Model::Sonnet, TRIAGE, context).await? {
            Asked::Json(value) => value,
            Asked::Held => return Ok(()),
            Asked::Failed(why) => {
                tracing::warn!(campaign = campaign.id, %why, "feedback triage failed");
                return Ok(());
            }
        };
        let sorted: Vec<Sorted> = value
            .get("items")
            .cloned()
            .and_then(|items| serde_json::from_value(items).ok())
            .unwrap_or_default();
        sort(&campaign, self.round, items, sorted).await
    }
}

async fn sort(
    campaign: &Campaign,
    round: i32,
    items: Vec<CampaignFeedback>,
    sorted: Vec<Sorted>,
) -> laravel::Result<()> {
    let repo = super::repository(campaign).await?.full_name();
    let number = campaign.umbrella_pr_number.unwrap_or_default() as u64;
    let gh = laravel::resolve::<dyn Gh>().await?;
    let mut next = super::tasks(campaign.id)
        .await?
        .iter()
        .map(|task| task.number)
        .max()
        .unwrap_or(0);
    let mut fixes: BTreeMap<String, CampaignTask> = BTreeMap::new();
    let (mut code, mut explain, mut skip) = (0, 0, 0);
    for mut item in items {
        let Some(found) = sorted.iter().find(|sorted| sorted.id == item.id) else {
            update!(item {
                status: FeedbackStatus::Skipped,
                disposition: Some(Disposition::Skip),
            })
            .await?;
            skip += 1;
            continue;
        };
        let reply = found.reply.as_deref().map(|reply| clip(reply, 2000));
        match (found.disposition, &found.fix) {
            (Disposition::Code, Some(fix)) if fixes.len() < MAX_FIXES_PER_ROUND || fixes.contains_key(&fix.title) => {
                let task = match fixes.get(&fix.title) {
                    Some(task) => task.clone(),
                    None => {
                        next += 1;
                        let task = planning::make_task(
                            campaign.id,
                            next,
                            &PlannedTask {
                                title: fix.title.clone(),
                                kind: TaskKind::Build,
                                stack: "fix".into(),
                                what: fix.what.clone(),
                                why: fix.why.clone(),
                                how: fix.how.clone(),
                                scope: fix.scope.clone(),
                                depends_on: Vec::new(),
                            },
                            Some(round),
                        )
                        .await?;
                        fixes.insert(fix.title.clone(), task.clone());
                        task
                    }
                };
                update!(item {
                    status: FeedbackStatus::Fixing,
                    disposition: Some(Disposition::Code),
                    reply: reply,
                    task_id: Some(task.id),
                })
                .await?;
                code += 1;
            }
            (Disposition::Explain, _) if reply.is_some() => {
                let text = reply.clone().unwrap_or_default();
                let _ = gh.comment(&repo, number, &answer_text(&item, &text)).await;
                update!(item {
                    status: FeedbackStatus::Answered,
                    disposition: Some(Disposition::Explain),
                    reply: Some(text),
                    replied_at: Some(laravel::now()),
                })
                .await?;
                explain += 1;
            }
            _ => {
                update!(item {
                    status: FeedbackStatus::Skipped,
                    disposition: Some(Disposition::Skip),
                })
                .await?;
                skip += 1;
            }
        }
    }
    record(
        campaign.id,
        None,
        Member::Lead,
        Event::FeedbackTriaged {
            round,
            code,
            explain,
            skip,
        },
    )
    .await?;
    if fixes.is_empty() {
        return Ok(());
    }
    if transition(campaign.id, &[CampaignStatus::ReadyForReview], CampaignStatus::Running)
        .await?
        .is_some()
    {
        cards::withdraw_kinds(campaign.id, &[CardKind::PrReady]).await?;
        DispatchLanes.dispatch().await?;
    }
    Ok(())
}

fn answer_text(item: &CampaignFeedback, reply: &str) -> String {
    let quoted: String = item
        .body
        .lines()
        .take(3)
        .map(|line| format!("> {}\n", clip(line, 200)))
        .collect();
    let who = item
        .author
        .as_deref()
        .map(|author| format!("@{author} "))
        .unwrap_or_default();
    format!("{quoted}\n{who}{reply}")
}

/// Every fix task of the round has settled: reply on each comment and resolve its thread, then
/// hand the pull request back to the owner.
pub async fn landed(campaign: &Campaign) -> laravel::Result<()> {
    let repo = super::repository(campaign).await?.full_name();
    let number = campaign.umbrella_pr_number.unwrap_or_default() as u64;
    let gh = laravel::resolve::<dyn Gh>().await?;
    let fixing = CampaignFeedback::query()
        .filter(CampaignFeedback::campaign_id.eq(campaign.id))
        .filter(CampaignFeedback::status.eq(FeedbackStatus::Fixing))
        .get()
        .await?;
    for mut item in fixing {
        let task = match item.task_id {
            Some(id) => CampaignTask::find(id).await?,
            None => None,
        };
        let (status, text) = match &task {
            Some(task) if task.status == CampaignTaskStatus::Merged => (
                FeedbackStatus::Fixed,
                format!(
                    "Fixed in {}.",
                    task.merge_sha
                        .as_deref()
                        .map(|sha| sha.chars().take(7).collect::<String>())
                        .unwrap_or_default()
                ),
            ),
            _ => (
                FeedbackStatus::Failed,
                "We couldn't land a fix for this one. It needs a person to look at it.".to_owned(),
            ),
        };
        let _ = gh.comment(&repo, number, &answer_text(&item, &text)).await;
        if status == FeedbackStatus::Fixed
            && let Some(thread) = item.thread_id.as_deref()
        {
            let _ = gh.resolve_thread(thread).await;
        }
        update!(item {
            status: status,
            reply: Some(text),
            replied_at: Some(laravel::now()),
        })
        .await?;
    }
    record(
        campaign.id,
        None,
        Member::Lead,
        Event::FeedbackLanded {
            round: campaign.feedback_rounds,
        },
    )
    .await?;
    let Some(campaign) = transition(campaign.id, &[CampaignStatus::Running], CampaignStatus::BranchReview).await?
    else {
        return Ok(());
    };
    super::actions::ready(&campaign).await
}

/// The umbrella pull request merged: the campaign completes, the issue closes and the campaign's
/// lessons are kept for the next one.
pub async fn complete(campaign: &Campaign) -> laravel::Result<()> {
    let from: Vec<CampaignStatus> = CampaignStatus::OPEN.to_vec();
    let Some(campaign) = transition(campaign.id, &from, CampaignStatus::Completed).await? else {
        return Ok(());
    };
    record(
        campaign.id,
        None,
        Member::System,
        Event::Finished {
            status: "completed".into(),
        },
    )
    .await?;
    super::issues::close(&campaign).await?;
    LearnLessons {
        campaign_id: campaign.id,
    }
    .dispatch()
    .await?;
    Ok(())
}

/// One cheap call that keeps up to two lessons about the repository.
#[derive(Queueable)]
pub struct LearnLessons {
    pub campaign_id: u64,
}

#[job(tries = 1, timeout = 5.minutes())]
impl LearnLessons {
    async fn handle(self) -> laravel::Result<()> {
        let Some(campaign) = Campaign::find(self.campaign_id).await? else {
            return Ok(());
        };
        let mut context = format!(
            "Issue: {}\n\nPlan: {}\n\n## What went wrong\n\n",
            campaign.issue_title,
            campaign
                .current_plan()
                .map(|plan| plan.summary.clone())
                .unwrap_or_default()
        );
        for task in super::tasks(campaign.id).await? {
            if let Some(error) = &task.last_error {
                context.push_str(&format!("- Task {}: {}\n", task.number, clip(error, 300)));
            }
        }
        let Asked::Json(value) = ask(&campaign, Model::Haiku, LESSONS, context).await? else {
            return Ok(());
        };
        let texts: Vec<String> = value
            .get("lessons")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(|text| text.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        if texts.is_empty() {
            return Ok(());
        }
        let count = lessons::learn(campaign.repository_id, &texts, "campaign").await?;
        record(campaign.id, None, Member::Lead, Event::LessonsLearned { count }).await
    }
}
