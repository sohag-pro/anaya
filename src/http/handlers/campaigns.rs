//! The Campaigns screens: the list with the launch sheet and proposals, one campaign with its
//! PM chat, tasks, feedback and activity, one task, and the owner's actions.

use laravel::auth::Authenticated;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::{InvalidInput, ValidRequest};
use serde_json::{Value, json};

use crate::campaigns::{self, Event, actions, cards, chat};
use crate::models::{
    Campaign, CampaignCard, CampaignEvent, CampaignFeedback, CampaignSource, CampaignStatus, CampaignTask, Repository,
    User,
};

/// The most campaigns the list shows.
const LIST_LIMIT: u64 = 200;
/// The most chat messages and log events a campaign page shows.
const CHAT_LIMIT: u64 = 200;
const LOG_LIMIT: u64 = 200;

fn campaign_json(campaign: &Campaign, repo: &str, spend: f64) -> Value {
    json!({
        "id": campaign.id,
        "label": campaign.label(),
        "repo": repo,
        "source": campaign.source,
        "issueUrl": campaign.issue_url,
        "issueNumber": campaign.issue_number,
        "issueTitle": campaign.issue_title,
        "baseBranch": campaign.base_branch,
        "featureBranch": campaign.feature_branch,
        "status": campaign.status,
        "pausedFrom": campaign.paused_from,
        "callsCap": campaign.calls_cap,
        "callsUsed": campaign.calls_used,
        "forecastUsd": campaign.forecast_usd,
        "spendUsd": spend,
        "umbrellaPrUrl": campaign.umbrella_pr_url,
        "reviewId": campaign.review_id,
        "feedbackRounds": campaign.feedback_rounds,
        "lastError": campaign.last_error,
        "reengagedFromId": campaign.reengaged_from_id,
        "reengagedAsId": campaign.reengaged_as_id,
        "limitUntil": campaign.limit_until,
        "approvedAt": campaign.approved_at,
        "engagedAt": campaign.engaged_at,
        "finishedAt": campaign.finished_at,
        "createdAt": campaign.created_at,
        "updatedAt": campaign.updated_at,
    })
}

fn task_json(task: &CampaignTask) -> Value {
    json!({
        "id": task.id,
        "number": task.number,
        "title": task.title,
        "kind": task.kind,
        "stack": task.stack,
        "status": task.status,
        "brief": task.brief.0,
        "briefVersion": task.brief_version,
        "scope": task.scope.0,
        "dependsOn": task.depends_on.0,
        "attempts": task.attempts,
        "maxAttempts": task.max_attempts,
        "qaAttempts": task.qa_attempts,
        "costUsd": task.cost_usd,
        "engineerBranch": task.engineer_branch,
        "engineerPrNumber": task.engineer_pr_number,
        "headSha": task.head_sha,
        "mergeSha": task.merge_sha,
        "lastReport": task.last_report,
        "lastError": task.last_error,
        "feedbackRound": task.feedback_round,
        "notes": task.notes(),
        "result": task.result.as_ref().map(|result| &result.0),
    })
}

fn card_json(card: &CampaignCard) -> Value {
    json!({
        "id": card.id,
        "taskId": card.task_id,
        "kind": card.kind,
        "author": card.author,
        "body": card.body,
        "options": card.choices(),
        "recommended": card.recommended,
        "status": card.status,
        "answer": card.answer,
        "pinned": card.pinned,
        "createdAt": card.created_at,
        "answeredAt": card.answered_at,
    })
}

fn event_json(row: &CampaignEvent) -> Option<Value> {
    let event = Event::read(row)?;
    Some(json!({
        "id": row.id,
        "taskId": row.task_id,
        "actor": row.actor,
        "group": event.group(),
        "problem": event.is_problem(),
        "text": event.describe(),
        "at": row.created_at,
    }))
}

fn feedback_json(item: &CampaignFeedback) -> Value {
    json!({
        "id": item.id,
        "round": item.round,
        "source": item.source,
        "author": item.author,
        "body": item.body,
        "path": item.path,
        "line": item.line,
        "url": item.url,
        "status": item.status,
        "disposition": item.disposition,
        "reply": item.reply,
    })
}

#[laravel::query]
pub struct IndexQuery {
    /// active, waiting, finished or all.
    filter: Option<String>,
}

/// `GET /campaigns`.
pub async fn index(Query(query): Query<IndexQuery>) -> laravel::Result<Page> {
    let mut list = Campaign::query()
        .order_by(Campaign::id.desc())
        .limit(LIST_LIMIT)
        .get()
        .await?;
    let repositories = Repository::query().get().await?;
    let name = |id: u64| {
        repositories
            .iter()
            .find(|repo| repo.id == id)
            .map(Repository::full_name)
            .unwrap_or_default()
    };
    let counts = json!({
        "active": list.iter().filter(|c| CampaignStatus::ENGAGED.contains(&c.status) && c.status != CampaignStatus::ReadyForReview).count(),
        "waiting": cards::open_count().await?,
        "ready": list.iter().filter(|c| c.status == CampaignStatus::ReadyForReview).count(),
        "completed": list.iter().filter(|c| c.status == CampaignStatus::Completed).count(),
    });
    let proposals: Vec<Value> = list
        .iter()
        .filter(|campaign| campaign.status == CampaignStatus::AwaitingApproval)
        .map(|campaign| campaign_json(campaign, &name(campaign.repository_id), 0.0))
        .collect();
    let filter = query.filter.unwrap_or_else(|| "all".into());
    list.retain(|campaign| match filter.as_str() {
        "active" => CampaignStatus::ENGAGED.contains(&campaign.status),
        "finished" => campaign.status.is_terminal(),
        _ => campaign.status != CampaignStatus::AwaitingApproval,
    });
    let mut rows = Vec::new();
    for campaign in &list {
        let spend = campaigns::spend(campaign).await?;
        let tasks = campaigns::tasks(campaign.id).await?;
        let mut row = campaign_json(campaign, &name(campaign.repository_id), spend);
        row["tasks"] = json!(tasks.len());
        row["tasksDone"] = json!(tasks.iter().filter(|task| task.status.is_shipped()).count());
        rows.push(row);
    }
    let repos: Vec<Value> = repositories
        .iter()
        .filter(|repo| repo.is_usable())
        .map(|repo| json!({ "id": repo.id, "fullName": repo.full_name(), "defaultBranch": repo.default_branch }))
        .collect();
    Ok(inertia::render(
        "Campaigns/Index",
        props! {
            campaigns => rows,
            proposals => proposals,
            counts => counts,
            filter => filter,
            repositories => repos,
            runner => crate::runner::enabled(),
        },
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct LaunchForm {
    #[validate(required.message("Paste the issue's link."), max_length(500))]
    url: String,
    #[validate(max_length(200))]
    base_branch: Option<String>,
}

/// `POST /campaigns`: launches a campaign for an issue, engaged at once.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    form: ValidRequest<LaunchForm>,
) -> laravel::Result<Redirect> {
    let launched = actions::launch(actions::Launch {
        url: &form.url,
        base_branch: form.base_branch.as_deref(),
        user_id: Some(user.id),
        source: CampaignSource::Owner,
        engage: true,
    })
    .await?;
    match launched {
        Ok(campaign) => Ok(Redirect::to(campaign.url()).with(
            "status",
            format!("{} is engaged. The PM is reading the issue.", campaign.label()),
        )),
        Err(message) => {
            let mut errors = InvalidInput::new();
            errors.add("url", message);
            Err(errors.into())
        }
    }
}

/// `GET /campaigns/{id}`.
pub async fn show(Params(id): Params<u64>) -> laravel::Result<Page> {
    let campaign = campaigns::found(id).await?;
    let repo = campaigns::repository(&campaign).await?;
    let spend = campaigns::spend(&campaign).await?;
    let tasks = campaigns::tasks(campaign.id).await?;
    let mut chat = CampaignCard::query()
        .filter(CampaignCard::campaign_id.eq(campaign.id))
        .order_by(CampaignCard::id.desc())
        .limit(CHAT_LIMIT)
        .get()
        .await?;
    chat.reverse();
    let log: Vec<Value> = CampaignEvent::query()
        .filter(CampaignEvent::campaign_id.eq(campaign.id))
        .order_by(CampaignEvent::id.desc())
        .limit(LOG_LIMIT)
        .get()
        .await?
        .iter()
        .filter_map(event_json)
        .collect();
    let feedback: Vec<Value> = CampaignFeedback::query()
        .filter(CampaignFeedback::campaign_id.eq(campaign.id))
        .order_by(CampaignFeedback::id)
        .get()
        .await?
        .iter()
        .map(feedback_json)
        .collect();
    Ok(inertia::render(
        "Campaigns/Show",
        props! {
            campaign => campaign_json(&campaign, &repo.full_name(), spend),
            plan => campaign.current_plan().map(|plan| json!({ "summary": plan.summary, "decisions": plan.decisions, "notes": plan.notes })),
            tasks => tasks.iter().map(task_json).collect::<Vec<_>>(),
            chat => chat.iter().map(card_json).collect::<Vec<_>>(),
            log => log,
            feedback => feedback,
        },
    ))
}

/// `GET /campaigns/{id}/tasks/{number}`.
pub async fn task(Params((id, number)): Params<(u64, i32)>) -> laravel::Result<Page> {
    let campaign = campaigns::found(id).await?;
    let repo = campaigns::repository(&campaign).await?;
    let Some(task) = CampaignTask::query()
        .filter(CampaignTask::campaign_id.eq(campaign.id))
        .filter(CampaignTask::number.eq(number))
        .first()
        .await?
    else {
        laravel::abort!(404)
    };
    let log: Vec<Value> = CampaignEvent::query()
        .filter(CampaignEvent::task_id.eq(task.id))
        .order_by(CampaignEvent::id.desc())
        .limit(LOG_LIMIT)
        .get()
        .await?
        .iter()
        .filter_map(event_json)
        .collect();
    let cards: Vec<Value> = CampaignCard::query()
        .filter(CampaignCard::task_id.eq(task.id))
        .order_by(CampaignCard::id)
        .get()
        .await?
        .iter()
        .map(card_json)
        .collect();
    Ok(inertia::render(
        "Campaigns/Task",
        props! {
            campaign => campaign_json(&campaign, &repo.full_name(), 0.0),
            task => task_json(&task),
            cards => cards,
            log => log,
        },
    ))
}

/// `POST /campaigns/{id}/{action}`.
pub async fn act(Params((id, action)): Params<(u64, String)>) -> laravel::Result<Redirect> {
    let campaign = campaigns::found(id).await?;
    let label = campaign.label();
    let result: Result<String, String> = match action.as_str() {
        "engage" => actions::engage(&campaign)
            .await?
            .map(|_| format!("{label} is engaged. The PM is reading the issue.")),
        "dismiss" => moved(actions::dismiss(&campaign).await?, format!("Dismissed {label}.")),
        "proceed" => actions::proceed(&campaign)
            .await?
            .map(|_| format!("Approved. {label} starts the build.")),
        "hold" => moved(
            actions::hold(&campaign).await?,
            format!("Held. {label} waits until you resume it."),
        ),
        "resume" => moved(actions::resume(&campaign).await?, format!("Resumed {label}.")),
        "abort" => moved(
            actions::abort(&campaign, "Stopped by you.").await?,
            format!("Stopped {label}."),
        ),
        "reengage" => {
            return Ok(match actions::reengage(&campaign).await? {
                Ok(fresh) => Redirect::to(fresh.url()).with("status", format!("Re-engaged as {}.", fresh.label())),
                Err(message) => Redirect::back().with("error", message),
            });
        }
        "retry-finalize" => moved(
            actions::retry_finalize(&campaign).await?,
            "Opening the pull request again.".into(),
        ),
        "sweep" => moved(
            actions::sweep(&campaign).await?,
            "Reading reviewer feedback now.".into(),
        ),
        "raise25" | "raise50" | "raise100" => {
            let by = action.trim_start_matches("raise").parse().unwrap_or(25);
            moved(
                actions::raise_cap(&campaign, by).await?,
                format!("Raised the cap by {by} calls."),
            )
        }
        _ => laravel::abort!(404),
    };
    Ok(match result {
        Ok(message) => Redirect::back().with("status", message),
        Err(message) => Redirect::back().with("error", message),
    })
}

fn moved(done: bool, message: String) -> Result<String, String> {
    if done {
        Ok(message)
    } else {
        Err(campaigns::MOVED_ON.into())
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct ChatForm {
    #[validate(required.message("Write a message first."), max_length(2400))]
    body: String,
}

/// `POST /campaigns/{id}/chat`.
pub async fn message(Params(id): Params<u64>, form: ValidRequest<ChatForm>) -> laravel::Result<Redirect> {
    let campaign = campaigns::found(id).await?;
    match chat::send(&campaign, &form.body).await? {
        Ok(()) => Ok(Redirect::back()),
        Err(message) => {
            let mut errors = InvalidInput::new();
            errors.add("body", message);
            Err(errors.into())
        }
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct AnswerForm {
    #[validate(required, max_length(32))]
    option: String,
    #[validate(max_length(2000))]
    text: Option<String>,
}

/// `POST /campaign-cards/{id}`: answers a card, from the chat or the Inbox.
pub async fn answer(Params(id): Params<u64>, form: ValidRequest<AnswerForm>) -> laravel::Result<Redirect> {
    match cards::answer(id, &form.option, form.text.as_deref(), "you").await? {
        Ok(message) => Ok(Redirect::back().with("status", message)),
        Err(message) => {
            let mut errors = InvalidInput::new();
            errors.add("text", message);
            Err(errors.into())
        }
    }
}

/// `GET /settings/campaigns`.
pub async fn settings() -> laravel::Result<Page> {
    Ok(inertia::render(
        "Settings/Campaigns",
        props! {
            settings => Value::Object(crate::settings::section("campaigns").await?),
            runner => crate::runner::enabled(),
        },
    ))
}

/// `POST /settings/campaigns/watch`: the issue watch looks now.
pub async fn watch() -> laravel::Result<Redirect> {
    if !crate::settings::get_bool(campaigns::ISSUE_WATCH).await? {
        return Ok(Redirect::back().with("error", "Turn the issue watch on first."));
    }
    crate::campaigns::issues::WatchIssues.dispatch().await?;
    Ok(Redirect::back().with("status", "Looking for issues assigned to you now."))
}
