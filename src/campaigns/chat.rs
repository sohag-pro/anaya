//! The PM chat. The owner writes; one call decides whether it is a remark, a question back, an
//! answer to the PM's open questions or a change request. A change applies at once unless it
//! raises the forecast past the confirm ratio, which asks first.

use laravel::model::update;
use laravel::queue::{Queueable, job};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::claude::Model;
use crate::models::{
    Brief, Campaign, CampaignCard, CampaignStatus, CampaignTask, CampaignTaskStatus, CardKind, CardOption, CardStatus,
    Member, PlannedTask, TaskKind,
};

use super::cards::{self, NewCard};
use super::engine::{DispatchLanes, down};
use super::planning::{Asked, ask, make_task};
use super::{CHAT_MAX, CONFIRM_RATIO, COST_PER_TASK, Event, MAX_CHANGE_ACTIONS, clip, record};

const PM_CHAT: &str = include_str!("../../resources/prompts/campaigns/pm_chat.md");
const UNAVAILABLE: &str = "The PM is unavailable. Try again.";

/// The owner writes in the chat. Fails with words for the form.
pub async fn send(campaign: &Campaign, text: &str) -> laravel::Result<Result<(), String>> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(Err("Write a message first.".into()));
    }
    if text.chars().count() > CHAT_MAX {
        return Ok(Err(format!("Keep it under {CHAT_MAX} characters.")));
    }
    if !campaign.status.is_open() || campaign.status == CampaignStatus::AwaitingApproval {
        return Ok(Err("The PM only chats while the campaign is engaged.".into()));
    }
    let message = cards::say(campaign.id, Member::Owner, text).await?;
    PmReply {
        campaign_id: campaign.id,
        message_id: message.id,
    }
    .dispatch()
    .await?;
    Ok(Ok(()))
}

/// The PM answers one message from the owner.
#[derive(Queueable)]
pub struct PmReply {
    pub campaign_id: u64,
    pub message_id: u64,
}

#[derive(Deserialize)]
struct Answer {
    card: u64,
    text: String,
}

#[job(tries = 1, timeout = 6.minutes())]
impl PmReply {
    async fn handle(self) -> laravel::Result<()> {
        let campaign = super::found(self.campaign_id).await?;
        let Some(message) = CampaignCard::find(self.message_id).await? else {
            return Ok(());
        };
        let context = context(&campaign, &message).await?;
        let value = match ask(&campaign, Model::Opus, PM_CHAT, context).await? {
            Asked::Json(value) => value,
            Asked::Held | Asked::Failed(_) => {
                cards::say(campaign.id, Member::Pm, UNAVAILABLE).await?;
                return Ok(());
            }
        };
        let kind = value.get("kind").and_then(Value::as_str).unwrap_or("reply");
        let reply = value
            .get("reply")
            .and_then(Value::as_str)
            .map(|reply| clip(reply, 2400))
            .filter(|reply| !reply.is_empty());
        match kind {
            "answer" => {
                let answers: Vec<Answer> = value
                    .get("answers")
                    .cloned()
                    .and_then(|answers| serde_json::from_value(answers).ok())
                    .unwrap_or_default();
                if let Some(reply) = reply {
                    cards::say(campaign.id, Member::Pm, reply).await?;
                }
                for answer in answers {
                    let Some(card) = CampaignCard::find(answer.card).await? else {
                        continue;
                    };
                    if card.campaign_id != campaign.id || card.kind != CardKind::Question || !card.is_open() {
                        continue;
                    }
                    let _ = cards::answer(card.id, "answer", Some(&clip(&answer.text, 2000)), "the chat").await?;
                }
            }
            "change_request" => {
                let actions = value.get("actions").cloned().unwrap_or(Value::Array(Vec::new()));
                change(&campaign, actions, reply).await?;
            }
            _ => {
                cards::say(campaign.id, Member::Pm, reply.unwrap_or_else(|| UNAVAILABLE.into())).await?;
            }
        }
        Ok(())
    }
}

async fn context(campaign: &Campaign, message: &CampaignCard) -> laravel::Result<String> {
    let tasks = super::tasks(campaign.id).await?;
    let open: Vec<Value> = cards::open_cards(campaign.id)
        .await?
        .iter()
        .filter(|card| card.kind == CardKind::Question)
        .map(|card| json!({ "card": card.id, "question": card.body }))
        .collect();
    let mut recent = CampaignCard::query()
        .filter(CampaignCard::campaign_id.eq(campaign.id))
        .filter(CampaignCard::id.lt(message.id))
        .order_by(CampaignCard::id.desc())
        .limit(12)
        .get()
        .await?;
    recent.reverse();
    let chat: Vec<String> = recent
        .iter()
        .map(|card| format!("{}: {}", card.author.label(), clip(&card.body, 600)))
        .collect();
    let tasks: Vec<Value> = tasks
        .iter()
        .map(|task| json!({ "number": task.number, "title": task.title, "status": task.status }))
        .collect();
    Ok(format!(
        "<<<UNTRUSTED_CAMPAIGN>>>\nCampaign {} is {}.\nIssue #{}: {}\n\nPlan: {}\n\nTasks: {}\n\nOpen questions: {}\n\nRecent chat:\n{}\n<<<END_UNTRUSTED_CAMPAIGN>>>\n\nThe owner says:\n{}",
        campaign.label(),
        campaign.status.key(),
        campaign.issue_number,
        campaign.issue_title,
        campaign
            .current_plan()
            .map(|plan| plan.summary.clone())
            .unwrap_or_default(),
        serde_json::to_string(&tasks).unwrap_or_default(),
        serde_json::to_string(&open).unwrap_or_default(),
        chat.join("\n"),
        message.body
    ))
}

#[derive(Deserialize, Clone)]
struct Action {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    task: Option<i32>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    stack: Option<String>,
    #[serde(default)]
    what: Option<String>,
    #[serde(default)]
    why: Option<String>,
    #[serde(default)]
    how: Option<String>,
    #[serde(default)]
    scope: Vec<String>,
}

fn parse(actions: &Value) -> Vec<Action> {
    serde_json::from_value::<Vec<Action>>(actions.clone())
        .unwrap_or_default()
        .into_iter()
        .take(MAX_CHANGE_ACTIONS)
        .collect()
}

/// The forecast after a change: a task added costs a task, one dropped gives one back.
pub fn new_forecast(current: f64, added: usize, dropped: usize) -> f64 {
    (current + COST_PER_TASK * added as f64 - COST_PER_TASK * dropped as f64).max(0.0)
}

/// Whether a change needs the owner's confirmation.
pub fn needs_confirm(current: f64, next: f64) -> bool {
    current > 0.0 && next > current * CONFIRM_RATIO
}

async fn change(campaign: &Campaign, actions: Value, reply: Option<String>) -> laravel::Result<()> {
    let list = parse(&actions);
    if list.is_empty() {
        cards::say(
            campaign.id,
            Member::Pm,
            reply.unwrap_or_else(|| "I couldn't tell what to change. Say which task and how.".into()),
        )
        .await?;
        return Ok(());
    }
    let changeable = matches!(
        campaign.status,
        CampaignStatus::AwaitingPlanApproval | CampaignStatus::Running | CampaignStatus::Paused
    );
    if !changeable {
        cards::say(
            campaign.id,
            Member::Pm,
            "The plan can change once it waits for your approval or while the build runs.",
        )
        .await?;
        return Ok(());
    }
    let added = list.iter().filter(|action| action.kind == "add").count();
    let dropped = list.iter().filter(|action| action.kind == "drop").count();
    let next = new_forecast(campaign.forecast_usd, added, dropped);
    let actions = serde_json::to_value(
        list.iter()
            .map(|action| {
                json!({
                    "type": action.kind, "task": action.task, "title": action.title, "stack": action.stack,
                    "what": action.what, "why": action.why, "how": action.how, "scope": action.scope,
                })
            })
            .collect::<Vec<_>>(),
    )
    .unwrap_or_default();
    if needs_confirm(campaign.forecast_usd, next) {
        record(
            campaign.id,
            None,
            Member::Pm,
            Event::ChangeRequested {
                actions: list.len(),
                applied: false,
            },
        )
        .await?;
        cards::withdraw_kinds(campaign.id, &[CardKind::ChangeConfirm]).await?;
        cards::open(
            campaign,
            NewCard::new(
                CardKind::ChangeConfirm,
                Member::Pm,
                format!(
                    "{}\n\nThis raises the forecast from ${:.2} to ${next:.2}. Confirm to apply it.",
                    reply.unwrap_or_else(|| "I'll change the plan as you asked.".into()),
                    campaign.forecast_usd
                ),
            )
            .options(vec![
                CardOption::new("confirm", "Confirm the change"),
                CardOption::new("withdraw", "Keep the plan"),
            ])
            .meta(json!({ "actions": actions, "forecast": next })),
        )
        .await?;
        return Ok(());
    }
    let summary = apply(campaign, &actions).await?;
    cards::say(
        campaign.id,
        Member::Pm,
        match reply {
            Some(reply) => format!("{reply}\n\n{summary}"),
            None => summary,
        },
    )
    .await?;
    Ok(())
}

/// Applies a change request's actions to tasks that haven't started. Returns what happened, in
/// words for the chat.
pub async fn apply(campaign: &Campaign, actions: &Value) -> laravel::Result<String> {
    let campaign = super::found(campaign.id).await?;
    let list = parse(actions);
    let mut tasks = super::tasks(campaign.id).await?;
    let mut done: Vec<String> = Vec::new();
    let (mut added, mut removed) = (0, 0);
    for action in &list {
        match action.kind.as_str() {
            "add" => {
                let (Some(title), Some(what), Some(why), Some(how)) =
                    (&action.title, &action.what, &action.why, &action.how)
                else {
                    done.push("Skipped an added task without a full brief.".into());
                    continue;
                };
                let number = tasks.iter().map(|task| task.number).max().unwrap_or(0) + 1;
                let task = make_task(
                    campaign.id,
                    number,
                    &PlannedTask {
                        title: title.clone(),
                        kind: TaskKind::Build,
                        stack: action.stack.clone().unwrap_or_default(),
                        what: what.clone(),
                        why: why.clone(),
                        how: how.clone(),
                        scope: action.scope.clone(),
                        depends_on: Vec::new(),
                    },
                    None,
                )
                .await?;
                done.push(format!("Added task {number}: {}.", task.title));
                tasks.push(task);
                added += 1;
            }
            "drop" | "rewrite" => {
                let Some(task) = action
                    .task
                    .and_then(|number| tasks.iter().find(|task| task.number == number))
                else {
                    done.push("Skipped a change to a task that doesn't exist.".into());
                    continue;
                };
                if !matches!(
                    task.status,
                    CampaignTaskStatus::Queued | CampaignTaskStatus::Held | CampaignTaskStatus::Blocked
                ) {
                    done.push(format!(
                        "Task {} has already started or shipped, so it is too late to change it.",
                        task.number
                    ));
                    continue;
                }
                if action.kind == "drop" {
                    down(campaign.id, task, "Dropped by your change request.").await?;
                    done.push(format!("Dropped task {}.", task.number));
                    removed += 1;
                } else {
                    rewrite(task, action).await?;
                    done.push(format!("Rewrote task {}'s brief.", task.number));
                }
            }
            _ => done.push("Skipped a change I didn't understand.".into()),
        }
    }
    let forecast = new_forecast(campaign.forecast_usd, added, removed);
    update!(Campaign::query().filter(Campaign::id.eq(campaign.id)) {
        forecast_usd: forecast,
    })
    .await?;
    record(
        campaign.id,
        None,
        Member::Pm,
        Event::ChangeRequested {
            actions: list.len(),
            applied: true,
        },
    )
    .await?;
    if campaign.status == CampaignStatus::AwaitingPlanApproval {
        let open = CampaignCard::query()
            .filter(CampaignCard::campaign_id.eq(campaign.id))
            .filter(CampaignCard::kind.eq(CardKind::PlanApproval))
            .filter(CampaignCard::status.eq(CardStatus::Open))
            .count()
            .await?;
        if open > 0 {
            done.push("The plan still waits for your approval.".into());
        }
    } else if campaign.status == CampaignStatus::Running {
        DispatchLanes.dispatch().await?;
    }
    Ok(done.join(" "))
}

async fn rewrite(task: &CampaignTask, action: &Action) -> laravel::Result<()> {
    let brief = task.brief.0.clone();
    let brief = Brief {
        what: action.what.clone().map(|text| clip(&text, 4000)).unwrap_or(brief.what),
        why: action.why.clone().map(|text| clip(&text, 4000)).unwrap_or(brief.why),
        how: action.how.clone().map(|text| clip(&text, 4000)).unwrap_or(brief.how),
    };
    update!(CampaignTask::query().filter(CampaignTask::id.eq(task.id)) {
        brief: laravel::db::Json(brief),
        brief_version: task.brief_version + 1,
    })
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_past_one_point_two_times_the_forecast_asks_first() {
        let next = new_forecast(20.0, 4, 0);
        assert_eq!(next, 26.0);
        assert!(needs_confirm(20.0, next));
        assert!(!needs_confirm(20.0, new_forecast(20.0, 1, 0)));
        assert!(!needs_confirm(20.0, new_forecast(20.0, 0, 3)));
    }
}
