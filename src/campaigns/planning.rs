//! Planning: the PM interviews the owner and writes the plan, the lead reviews it, and the plan
//! waits for the owner's one approval card in the chat.

use laravel::model::{create, update};
use laravel::queue::{Queueable, job};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::claude::limits::{self, Decision};
use crate::claude::{self, ClaudeError, Model, Purpose};
use crate::models::{
    Brief, Campaign, CampaignCard, CampaignStatus, CampaignTask, CampaignTaskStatus, CardKind, CardOption, CardStatus,
    Member, Plan, PlannedTask, TaskKind,
};
use crate::repositories::lessons;
use crate::reviews::jobs::json_object;

use super::cards::{self, NewCard};
use super::{
    Event, MAX_INTERVIEW_ROUNDS, MAX_LANE_RUNS, MAX_PLAN_REVIEWS, MAX_TASKS, clip, forecast, record, take_call,
    transition,
};

const INTERVIEW: &str = include_str!("../../resources/prompts/campaigns/interview.md");
const LEAD_REVIEW: &str = include_str!("../../resources/prompts/campaigns/lead_review.md");

/// The longest a planning call may run, in seconds.
const CALL_TIMEOUT: u64 = 900;

/// What a guarded Claude call gave back.
pub enum Asked {
    Json(Value),
    /// The limit or the call cap holds the campaign; it picks up again by itself or on the owner's
    /// word.
    Held,
    Failed(String),
}

/// Checks Claude's plan limits and the campaign's call cap before a call. False when the campaign
/// must wait: the limit pause or the budget card is already in place.
pub async fn guard(campaign: &Campaign) -> laravel::Result<bool> {
    if let Decision::Hold { until, .. } = limits::allow(Purpose::Campaign).await? {
        limit_pause(campaign, Some(until)).await?;
        return Ok(false);
    }
    if !take_call(campaign.id).await? {
        budget_card(campaign).await?;
        return Ok(false);
    }
    Ok(true)
}

/// Holds a campaign until Claude's window resets. The tick picks it up again.
pub async fn limit_pause(campaign: &Campaign, until: Option<laravel::time::Timestamp>) -> laravel::Result<()> {
    let until = until.unwrap_or_else(|| (laravel::now() + laravel::time::ToSpan::minutes(30)).timestamp());
    let moved = update!(Campaign::query()
        .filter(Campaign::id.eq(campaign.id))
        .filter(Campaign::limit_until.is_null()) {
        limit_until: Some(until),
    })
    .await?;
    if moved > 0 {
        record(
            campaign.id,
            None,
            Member::System,
            Event::LimitPaused {
                until: Some(until.to_string()),
            },
        )
        .await?;
    }
    Ok(())
}

/// Opens the card that lets the owner raise the call cap, once.
pub async fn budget_card(campaign: &Campaign) -> laravel::Result<()> {
    let open = CampaignCard::query()
        .filter(CampaignCard::campaign_id.eq(campaign.id))
        .filter(CampaignCard::kind.eq(CardKind::Budget))
        .filter(CampaignCard::status.eq(CardStatus::Open))
        .count()
        .await?;
    if open > 0 {
        return Ok(());
    }
    cards::open(
        campaign,
        NewCard::new(
            CardKind::Budget,
            Member::Pm,
            format!(
                "{} has used all {} calls it may make. Raise the cap to carry on.",
                campaign.label(),
                campaign.calls_cap
            ),
        )
        .options(vec![
            CardOption::new("raise25", "Raise by 25"),
            CardOption::new("raise50", "Raise by 50"),
            CardOption::new("raise100", "Raise by 100"),
        ])
        .blocking(),
    )
    .await?;
    Ok(())
}

/// One guarded, tool-less call that must answer JSON. A reply that isn't JSON gets one more ask.
pub async fn ask(campaign: &Campaign, model: Model, instructions: &str, context: String) -> laravel::Result<Asked> {
    if !guard(campaign).await? {
        return Ok(Asked::Held);
    }
    let mut prompt = instructions.to_owned();
    for attempt in 0..2 {
        if attempt > 0 {
            prompt.push_str("\n\nAnswer with raw JSON only. No prose and no code fences.");
        }
        let reply = claude::call(Purpose::Campaign)
            .model(model.clone())
            .isolated()
            .prompt(prompt.clone())
            .context(context.clone())
            .reference(campaign.reference())
            .timeout(CALL_TIMEOUT)
            .send()
            .await;
        match reply {
            Ok(reply) => {
                if let Some(value) = json_object(&reply.text) {
                    return Ok(Asked::Json(value));
                }
            }
            Err(ClaudeError::LimitHit) => {
                limit_pause(campaign, None).await?;
                return Ok(Asked::Held);
            }
            Err(error) => return Ok(Asked::Failed(error.to_string())),
        }
    }
    Ok(Asked::Failed(
        "Claude's answer wasn't the JSON it was asked for.".into(),
    ))
}

/// A planning or delivery step failed: the campaign pauses where it is, with the reason, and
/// Resume runs the step again.
pub async fn stage_failed(campaign: &Campaign, reason: &str) -> laravel::Result<()> {
    let reason = clip(reason, 500);
    update!(Campaign::query().filter(Campaign::id.eq(campaign.id)) {
        last_error: Some(reason.clone()),
    })
    .await?;
    super::actions::pause(campaign.id, &reason).await?;
    Ok(())
}

#[derive(Deserialize)]
struct Question {
    question: String,
    #[serde(default)]
    suggested: Vec<String>,
    #[serde(default)]
    recommended: Option<String>,
    #[serde(default)]
    reason: Option<String>,
}

/// The PM's interview, and the plan once nothing is left to ask.
#[derive(Queueable)]
pub struct PlanCampaign {
    pub campaign_id: u64,
}

#[job(tries = 1, timeout = 20.minutes())]
impl PlanCampaign {
    async fn handle(self) -> laravel::Result<()> {
        let Some(campaign) = Campaign::find(self.campaign_id).await? else {
            return Ok(());
        };
        let from = [
            CampaignStatus::Intake,
            CampaignStatus::Interviewing,
            CampaignStatus::Refining,
        ];
        if !from.contains(&campaign.status) || campaign.limit_until.is_some() {
            return Ok(());
        }
        if campaign.status == CampaignStatus::Interviewing && has_open_questions(campaign.id).await? {
            return Ok(());
        }
        let context = interview_context(&campaign).await?;
        let value = match ask(&campaign, Model::Opus, INTERVIEW, context).await? {
            Asked::Json(value) => value,
            Asked::Held => return Ok(()),
            Asked::Failed(why) => return stage_failed(&campaign, &format!("The PM couldn't plan: {why}")).await,
        };
        let campaign = Campaign::find(campaign.id).await?.unwrap_or(campaign);

        if value.get("no_changes").and_then(Value::as_bool) == Some(true) {
            let reason = value
                .get("reason")
                .and_then(Value::as_str)
                .unwrap_or("Nothing to change.");
            cards::say(campaign.id, Member::Pm, clip(reason, 1000)).await?;
            if transition(campaign.id, &from, CampaignStatus::NoChanges)
                .await?
                .is_some()
            {
                super::issues::milestone(campaign.id, super::issues::Milestone::NoChanges).await?;
            }
            return Ok(());
        }

        let questions: Vec<Question> = value
            .get("questions")
            .cloned()
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default();
        let may_ask = campaign.status != CampaignStatus::Refining && campaign.interview_round < MAX_INTERVIEW_ROUNDS;
        if !questions.is_empty() && may_ask {
            return ask_owner(&campaign, &from, questions).await;
        }

        let plan: Option<Plan> = value
            .get("plan")
            .cloned()
            .and_then(|plan| serde_json::from_value(plan).ok());
        let Some(mut plan) = plan else {
            return stage_failed(&campaign, "The PM answered without a plan.").await;
        };
        plan.decisions = decisions(campaign.id).await?;
        let round = campaign.plan_review_round;
        if let Err(problem) = validate(&plan) {
            record(
                campaign.id,
                None,
                Member::Lead,
                Event::PlanRejected {
                    reason: problem.clone(),
                },
            )
            .await?;
            if round >= MAX_PLAN_REVIEWS {
                return stage_failed(&campaign, &format!("The plan kept failing its checks: {problem}")).await;
            }
            plan.notes = vec![format!("blocker: {problem}")];
            return send_back(&campaign, &from, plan).await;
        }
        record(
            campaign.id,
            None,
            Member::Pm,
            Event::PlanWritten {
                tasks: plan.tasks.len(),
                round: round + 1,
            },
        )
        .await?;
        let Some(mut campaign) = transition(campaign.id, &from, CampaignStatus::PlanReview).await? else {
            return Ok(());
        };
        update!(campaign {
            plan: Some(laravel::db::Json(plan)),
        })
        .await?;
        ReviewPlan {
            campaign_id: campaign.id,
        }
        .dispatch()
        .await?;
        Ok(())
    }
}

async fn ask_owner(campaign: &Campaign, from: &[CampaignStatus], questions: Vec<Question>) -> laravel::Result<()> {
    let Some(mut campaign) = transition(campaign.id, from, CampaignStatus::Interviewing).await? else {
        return Ok(());
    };
    update!(campaign { interview_round += 1 }).await?;
    let questions: Vec<Question> = questions.into_iter().take(3).collect();
    record(
        campaign.id,
        None,
        Member::Pm,
        Event::Asked {
            questions: questions.len(),
        },
    )
    .await?;
    for question in questions {
        let mut options: Vec<CardOption> = question
            .suggested
            .iter()
            .filter(|answer| !answer.trim().is_empty())
            .take(3)
            .enumerate()
            .map(|(index, answer)| CardOption::new(&format!("s{index}"), &clip(answer, 200)))
            .collect();
        options.push(CardOption::new("answer", "Answer in your own words").with_text(1));
        let mut body = clip(&question.question, 1500);
        if let Some(reason) = question.reason.as_deref().filter(|reason| !reason.trim().is_empty()) {
            body.push_str("\n\nWhy it matters: ");
            body.push_str(&clip(reason, 500));
        }
        cards::open(
            &campaign,
            NewCard::new(CardKind::Question, Member::Pm, body)
                .options(options)
                .recommended(question.recommended.map(|answer| clip(&answer, 500)))
                .meta(json!({ "phase": "interview" }))
                .blocking(),
        )
        .await?;
    }
    Ok(())
}

async fn has_open_questions(campaign_id: u64) -> laravel::Result<bool> {
    Ok(CampaignCard::query()
        .filter(CampaignCard::campaign_id.eq(campaign_id))
        .filter(CampaignCard::kind.eq(CardKind::Question))
        .filter(CampaignCard::task_id.is_null())
        .filter(CampaignCard::status.eq(CardStatus::Open))
        .count()
        .await?
        > 0)
}

/// Called when the owner answers an interview question. Once none is left open, the PM goes on.
pub async fn interview_answered(campaign_id: u64) -> laravel::Result<()> {
    let Some(campaign) = Campaign::find(campaign_id).await? else {
        return Ok(());
    };
    if campaign.status == CampaignStatus::Interviewing && !has_open_questions(campaign_id).await? {
        PlanCampaign { campaign_id }.dispatch().await?;
    }
    Ok(())
}

/// The owner's answers so far, as decisions the plan keeps.
async fn decisions(campaign_id: u64) -> laravel::Result<Vec<String>> {
    Ok(CampaignCard::query()
        .filter(CampaignCard::campaign_id.eq(campaign_id))
        .filter(CampaignCard::kind.eq(CardKind::Question))
        .filter(CampaignCard::task_id.is_null())
        .filter(CampaignCard::status.eq(CardStatus::Answered))
        .order_by(CampaignCard::id)
        .get()
        .await?
        .into_iter()
        .map(|card| {
            let question = card.body.lines().next().unwrap_or_default().to_owned();
            format!("{question} Answer: {}", card.answer.unwrap_or_default())
        })
        .collect())
}

async fn interview_context(campaign: &Campaign) -> laravel::Result<String> {
    let repo = super::repository(campaign).await?;
    let mut out = String::from("<<<UNTRUSTED_ISSUE>>>\n");
    out.push_str(&format!(
        "Repository: {}\nIssue #{}: {}\n",
        repo.full_name(),
        campaign.issue_number,
        campaign.issue_title
    ));
    if let Some(labels) = &campaign.issue_labels
        && !labels.0.is_empty()
    {
        out.push_str(&format!("Labels: {}\n", labels.0.join(", ")));
    }
    out.push('\n');
    out.push_str(&clip(campaign.issue_body.as_deref().unwrap_or(""), 20_000));
    out.push_str("\n<<<END_UNTRUSTED_ISSUE>>>\n\n");
    let lessons = lessons::for_prompt(repo.id).await?;
    if !lessons.is_empty() {
        out.push_str("## Lessons from earlier campaigns on this repository\n\n");
        for lesson in lessons {
            out.push_str(&format!("- {lesson}\n"));
        }
        out.push('\n');
    }
    let decisions = decisions(campaign.id).await?;
    if !decisions.is_empty() {
        out.push_str("## The owner's answers so far\n\n");
        for decision in decisions {
            out.push_str(&format!("- {decision}\n"));
        }
        out.push('\n');
    }
    if campaign.interview_round >= MAX_INTERVIEW_ROUNDS {
        out.push_str("You may not ask more questions. Write the plan.\n\n");
    }
    if let Some(plan) = campaign.current_plan()
        && !plan.notes.is_empty()
    {
        out.push_str("## Your last plan\n\n");
        out.push_str(&serde_json::to_string_pretty(&plan.tasks).unwrap_or_default());
        out.push_str("\n\n## The lead's notes, which the new plan must answer\n\n");
        for note in &plan.notes {
            out.push_str(&format!("- {note}\n"));
        }
    }
    Ok(out)
}

/// Checks a plan before the lead or the owner sees it.
pub fn validate(plan: &Plan) -> Result<(), String> {
    if plan.summary.trim().is_empty() {
        return Err("The plan has no summary.".into());
    }
    if plan.tasks.is_empty() {
        return Err("The plan has no tasks.".into());
    }
    if plan.tasks.len() > MAX_TASKS {
        return Err(format!(
            "The plan has {} tasks; the most is {MAX_TASKS}.",
            plan.tasks.len()
        ));
    }
    for (index, task) in plan.tasks.iter().enumerate() {
        let number = index as u32 + 1;
        if task.title.trim().is_empty() {
            return Err(format!("Task {number} has no title."));
        }
        if [&task.what, &task.why, &task.how]
            .iter()
            .any(|part| part.trim().is_empty())
        {
            return Err(format!("Task {number}'s brief needs a what, a why and a how."));
        }
        if task.kind == TaskKind::Build && task.scope.iter().all(|path| path.trim().is_empty()) {
            return Err(format!("Task {number} doesn't say which paths it may change."));
        }
        if let Some(path) = task.scope.iter().find(|path| !safe_path(path)) {
            return Err(format!("Task {number} has a path Anaya can't use: {path}"));
        }
        if let Some(bad) = task.depends_on.iter().find(|dep| **dep == 0 || **dep >= number) {
            return Err(format!(
                "Task {number} depends on task {bad}, which doesn't come before it."
            ));
        }
    }
    Ok(())
}

/// A scope path: relative, no parent steps, no denied folders.
pub fn safe_path(path: &str) -> bool {
    let path = path.trim();
    !path.is_empty()
        && !path.starts_with('/')
        && !path.split('/').any(|part| part == "..")
        && !path.starts_with(".anaya")
        && path.len() <= 300
}

async fn send_back(campaign: &Campaign, from: &[CampaignStatus], plan: Plan) -> laravel::Result<()> {
    let Some(mut campaign) = transition(campaign.id, from, CampaignStatus::Refining).await? else {
        return Ok(());
    };
    update!(campaign {
        plan: Some(laravel::db::Json(plan)),
        plan_review_round += 1,
    })
    .await?;
    PlanCampaign {
        campaign_id: campaign.id,
    }
    .dispatch()
    .await?;
    Ok(())
}

#[derive(Deserialize)]
struct Note {
    #[serde(default)]
    severity: String,
    note: String,
}

/// The lead reviews the PM's plan: approve, or send it back with notes.
#[derive(Queueable)]
pub struct ReviewPlan {
    pub campaign_id: u64,
}

#[job(tries = 1, timeout = 20.minutes())]
impl ReviewPlan {
    async fn handle(self) -> laravel::Result<()> {
        let Some(campaign) = Campaign::find(self.campaign_id).await? else {
            return Ok(());
        };
        if campaign.status != CampaignStatus::PlanReview || campaign.limit_until.is_some() {
            return Ok(());
        }
        let Some(plan) = campaign.current_plan().cloned() else {
            return stage_failed(&campaign, "There is no plan to review.").await;
        };
        let context = format!(
            "<<<UNTRUSTED_ISSUE>>>\nIssue #{}: {}\n\n{}\n<<<END_UNTRUSTED_ISSUE>>>\n\n## The plan\n\n{}",
            campaign.issue_number,
            campaign.issue_title,
            clip(campaign.issue_body.as_deref().unwrap_or(""), 12_000),
            serde_json::to_string_pretty(&plan).unwrap_or_default()
        );
        let value = match ask(&campaign, Model::Opus, LEAD_REVIEW, context).await? {
            Asked::Json(value) => value,
            Asked::Held => return Ok(()),
            Asked::Failed(why) => {
                return stage_failed(&campaign, &format!("The lead couldn't review the plan: {why}")).await;
            }
        };
        let approved = value.get("approved").and_then(Value::as_bool).unwrap_or(false);
        let notes: Vec<Note> = value
            .get("notes")
            .cloned()
            .and_then(|notes| serde_json::from_value(notes).ok())
            .unwrap_or_default();
        let notes: Vec<String> = notes
            .into_iter()
            .take(8)
            .map(|note| format!("{}: {}", note.severity.trim(), clip(&note.note, 600)))
            .collect();
        record(
            campaign.id,
            None,
            Member::Lead,
            Event::PlanReviewed {
                approved,
                notes: notes.len(),
            },
        )
        .await?;
        if !approved && !notes.is_empty() && campaign.plan_review_round < MAX_PLAN_REVIEWS {
            let plan = Plan { notes, ..plan };
            return send_back(&campaign, &[CampaignStatus::PlanReview], plan).await;
        }
        let plan = Plan { notes, ..plan };
        install(&campaign, plan, &[CampaignStatus::PlanReview]).await
    }
}

/// Makes the plan's tasks, sets the forecast and opens the approval card.
pub async fn install(campaign: &Campaign, plan: Plan, from: &[CampaignStatus]) -> laravel::Result<()> {
    let Some(mut campaign) = transition(campaign.id, from, CampaignStatus::AwaitingPlanApproval).await? else {
        return Ok(());
    };
    CampaignTask::query()
        .filter(CampaignTask::campaign_id.eq(campaign.id))
        .delete()
        .await?;
    for (index, task) in plan.tasks.iter().enumerate() {
        make_task(campaign.id, index as i32 + 1, task, None).await?;
    }
    let forecast = forecast(plan.tasks.len()).await?;
    update!(campaign {
        plan: Some(laravel::db::Json(plan.clone())),
        forecast_usd: forecast,
    })
    .await?;
    cards::withdraw_kinds(campaign.id, &[CardKind::PlanApproval]).await?;
    cards::open(
        &campaign,
        NewCard::new(CardKind::PlanApproval, Member::Pm, approval_text(&plan, forecast))
            .options(vec![
                CardOption::new("proceed", "Approve and start"),
                CardOption::new("hold", "Hold"),
            ])
            .pinned()
            .blocking(),
    )
    .await?;
    Ok(())
}

/// Adds one task to a campaign.
pub async fn make_task(
    campaign_id: u64,
    number: i32,
    task: &PlannedTask,
    feedback_round: Option<i32>,
) -> laravel::Result<CampaignTask> {
    let stack = if task.stack.trim().is_empty() {
        "app".to_owned()
    } else {
        clip(&task.stack.to_lowercase(), 32)
    };
    create!(CampaignTask {
        campaign_id: campaign_id,
        number: number,
        title: clip(&task.title, 300),
        kind: task.kind,
        stack: stack,
        brief: laravel::db::Json(Brief {
            what: clip(&task.what, 4000),
            why: clip(&task.why, 4000),
            how: clip(&task.how, 4000),
        }),
        scope: laravel::db::Json(task.scope.iter().map(|path| path.trim().to_owned()).collect::<Vec<_>>()),
        depends_on: laravel::db::Json(task.depends_on.iter().map(|dep| *dep as i32).collect::<Vec<_>>()),
        status: CampaignTaskStatus::Queued,
        max_attempts: MAX_LANE_RUNS,
        feedback_round: feedback_round,
    })
    .await
}

fn approval_text(plan: &Plan, forecast: f64) -> String {
    let mut text = clip(&plan.summary, 1000);
    text.push_str("\n\n");
    for (index, task) in plan.tasks.iter().enumerate() {
        text.push_str(&format!("{}. {}\n", index + 1, clip(&task.title, 200)));
    }
    text.push_str(&format!(
        "\nForecast: about ${forecast:.2}. Approve to start the build, or hold it."
    ));
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(title: &str, depends_on: Vec<u32>) -> PlannedTask {
        PlannedTask {
            title: title.into(),
            kind: TaskKind::Build,
            stack: "api".into(),
            what: "Add the endpoint.".into(),
            why: "The issue asks for it.".into(),
            how: "A new handler.".into(),
            scope: vec!["src/orders/".into()],
            depends_on,
        }
    }

    fn plan(tasks: Vec<PlannedTask>) -> Plan {
        Plan {
            summary: "Export orders as CSV.".into(),
            tasks,
            ..Plan::default()
        }
    }

    #[test]
    fn a_complete_plan_passes() {
        assert_eq!(validate(&plan(vec![task("One", vec![]), task("Two", vec![1])])), Ok(()));
    }

    #[test]
    fn briefs_need_all_three_parts_and_a_scope() {
        let mut bad = task("One", vec![]);
        bad.how = " ".into();
        assert!(
            validate(&plan(vec![bad]))
                .unwrap_err()
                .contains("what, a why and a how")
        );
        let mut bad = task("One", vec![]);
        bad.scope = vec![];
        assert!(validate(&plan(vec![bad])).unwrap_err().contains("which paths"));
        let mut investigation = task("Look", vec![]);
        investigation.kind = TaskKind::Investigation;
        investigation.scope = vec![];
        assert_eq!(validate(&plan(vec![investigation])), Ok(()));
    }

    #[test]
    fn dependencies_point_backwards_and_paths_stay_inside() {
        assert!(validate(&plan(vec![task("One", vec![1])])).is_err());
        assert!(validate(&plan(vec![task("One", vec![]), task("Two", vec![3])])).is_err());
        let mut bad = task("One", vec![]);
        bad.scope = vec!["../etc".into()];
        assert!(validate(&plan(vec![bad])).is_err());
        assert!(!safe_path(".anaya/recipe.yml"));
        assert!(!safe_path("/etc/passwd"));
        assert!(safe_path("src/"));
    }

    #[test]
    fn plans_have_at_most_twelve_tasks() {
        let tasks = (0..13).map(|index| task(&format!("T{index}"), vec![])).collect();
        assert!(validate(&plan(tasks)).unwrap_err().contains("most is 12"));
    }
}
