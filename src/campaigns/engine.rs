//! The build: the lane scheduler hands queued tasks to engineer lanes, QA checks what each lane
//! brought back, the task's branch merges into the feature branch only while its head is still
//! the one QA checked, and once nothing is in flight the campaign settles: the umbrella pull
//! request opens, part of the work goes to the owner, or the campaign ends.
//!
//! A lane is behind the [`Lane`] trait. The bound lane is [`super::lane::RunnerLane`], an AI
//! engineer in the mission's build environment on the runner, once the runner and engineer
//! settings are configured; until then it answers [`LaneOutcome::Unavailable`] like [`Unbuilt`]
//! and the task waits on a card. Tests swap in [`super::fake::FakeLane`].

use async_trait::async_trait;
use laravel::container::singleton;
use laravel::db;
use laravel::model::update;
use laravel::queue::{Queueable, job};
use laravel::time::Timestamp;
use serde_json::json;

use crate::claude::Purpose;
use crate::claude::limits::{self, Decision};
use crate::github::{Gh, NewPull};
use crate::models::{
    Annotation, Brief, Campaign, CampaignCard, CampaignStatus, CampaignTask, CampaignTaskStatus, CardKind, CardOption,
    CardStatus, LaneResult, Member, ReviewSource, ReviewStatus, TaskKind, TestMode, Tests,
};
use crate::repositories::lessons;
use crate::reviews::{self, Started};

use super::cards::{self, NewCard};
use super::planning::limit_pause;
use super::{Event, MAX_LANES, MAX_QA_ATTEMPTS, clip, move_task, record, transition};

/// The most files one task may change.
pub const MAX_FILES: usize = 400;
/// A lane run's spend cap and time limit.
pub const LANE_BUDGET_USD: f64 = 3.0;
pub const LANE_MINUTES: u32 = 45;
/// Lane runs "Allow 3 more sessions" adds.
pub const MORE_RUNS: i32 = 3;

/// Folders a task may never commit.
const NEVER_COMMITTED: &[&str] = &[
    "vendor",
    "node_modules",
    "storage",
    "bootstrap/cache",
    ".phpunit.cache",
    "target",
];
/// Files that change only with the owner's approval.
const CI_PATHS: &[&str] = &[".github/workflows/", ".circleci/", ".gitlab-ci.yml"];
/// Lockfiles may change beside any task.
const LOCKFILES: &[&str] = &[
    "package-lock.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "composer.lock",
    "Cargo.lock",
];

/// One run of a task in an engineer lane.
#[derive(Debug, Clone, PartialEq)]
pub struct LaneJob {
    pub campaign_id: u64,
    pub task_id: u64,
    pub number: i32,
    pub repository_id: u64,
    pub repo: String,
    /// The lane starts from the feature branch's head and pushes `branch`.
    pub feature_branch: String,
    pub branch: String,
    pub kind: TaskKind,
    pub title: String,
    pub brief: Brief,
    pub scope: Vec<String>,
    pub annotations: Vec<Annotation>,
    pub lessons: Vec<String>,
    pub attempt: i32,
    pub budget_usd: f64,
    pub minutes: u32,
}

/// How a lane run ended.
#[derive(Debug, Clone, PartialEq)]
pub enum LaneOutcome {
    /// The engineer pushed `branch` at `head_sha`.
    Done {
        head_sha: String,
        result: LaneResult,
        cost_usd: f64,
    },
    Question {
        text: String,
        cost_usd: f64,
    },
    CannotDo {
        why: String,
        cost_usd: f64,
    },
    /// The environment broke under the engineer.
    EnvBroken {
        why: String,
        cost_usd: f64,
    },
    /// Claude's plan limit stopped the run.
    Limit {
        until: Option<Timestamp>,
    },
    /// The run used its budget before it finished.
    Budget {
        cost_usd: f64,
    },
    /// No lane can run here.
    Unavailable {
        why: String,
    },
    /// The lane can't start yet, such as while the environment builds. The task goes back to
    /// the queue without spending a run, and the minute tick hands it out again.
    Wait {
        why: String,
    },
}

#[async_trait]
pub trait Lane: Send + Sync {
    async fn work(&self, job: &LaneJob) -> LaneOutcome;
}

/// The answer while engineer lanes aren't set up.
pub struct Unbuilt;

#[async_trait]
impl Lane for Unbuilt {
    async fn work(&self, _job: &LaneJob) -> LaneOutcome {
        LaneOutcome::Unavailable {
            why: "Engineer lanes on the runner aren't set up in this version of Anaya, so tasks can't be built yet."
                .into(),
        }
    }
}

#[singleton(as = dyn Lane)]
async fn lane() -> laravel::Result<super::lane::RunnerLane> {
    Ok(super::lane::RunnerLane)
}

/// What the scope and path checks say about a lane's changed files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Ok,
    /// Fine, but CI files changed, which only the owner may approve.
    NeedsCi(Vec<String>),
    Reject(String),
}

/// Checks a lane's changed files: something changed, nothing denied, everything inside the
/// task's scope apart from CI files and lockfiles.
pub fn verify(files: &[String], scope: &[String]) -> Verdict {
    if files.is_empty() {
        return Verdict::Reject("The lane changed nothing.".into());
    }
    if files.len() > MAX_FILES {
        return Verdict::Reject(format!(
            "The lane changed {} files; the most is {MAX_FILES}.",
            files.len()
        ));
    }
    if let Some(path) = files.iter().find(|path| never_committed(path)) {
        return Verdict::Reject(format!("{path} must never be committed."));
    }
    if let Some(path) = files.iter().find(|path| path.starts_with(".anaya/")) {
        return Verdict::Reject(format!("{path} is the environment recipe, which DevOps owns."));
    }
    let ci: Vec<String> = files.iter().filter(|path| is_ci(path)).cloned().collect();
    let outside: Vec<&String> = files
        .iter()
        .filter(|path| !is_ci(path) && !is_lockfile(path) && !in_scope(path, scope))
        .collect();
    if !outside.is_empty() {
        let list: Vec<&str> = outside.iter().take(5).map(|path| path.as_str()).collect();
        return Verdict::Reject(format!("Changed files outside the task's scope: {}.", list.join(", ")));
    }
    if ci.is_empty() {
        Verdict::Ok
    } else {
        Verdict::NeedsCi(ci)
    }
}

fn never_committed(path: &str) -> bool {
    NEVER_COMMITTED
        .iter()
        .any(|dir| path.starts_with(&format!("{dir}/")) || path.contains(&format!("/{dir}/")))
}

fn is_ci(path: &str) -> bool {
    CI_PATHS
        .iter()
        .any(|ci| path == ci.trim_end_matches('/') || path.starts_with(ci))
}

fn is_lockfile(path: &str) -> bool {
    LOCKFILES
        .iter()
        .any(|lock| path == *lock || path.ends_with(&format!("/{lock}")))
}

/// Whether a path sits inside the scope: a folder entry ending in `/` covers what is under it,
/// a file entry covers itself and, as a folder, what is under it.
pub fn in_scope(path: &str, scope: &[String]) -> bool {
    scope.iter().map(|entry| entry.trim()).any(|entry| {
        entry == "*"
            || entry == "."
            || (entry.ends_with('/') && path.starts_with(entry))
            || path == entry
            || path.starts_with(&format!("{entry}/"))
    })
}

/// What QA decides about a lane's tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gate {
    Pass(TestMode),
    /// The tests couldn't run, and no waiver covers this head.
    Untested,
    /// Tests failed that don't already fail on the feature branch.
    Failing(Vec<String>),
}

/// The merge refusal rule: a task merges only when tests ran in full or related mode and none of
/// its own failed, or the owner waived the tests for exactly this head.
pub fn gate(tests: &Tests, waived: bool) -> Gate {
    let blamed: Vec<String> = tests
        .failed
        .iter()
        .filter(|test| !tests.known.contains(test))
        .cloned()
        .collect();
    if !blamed.is_empty() {
        return Gate::Failing(blamed);
    }
    match tests.mode {
        TestMode::Full | TestMode::Related => Gate::Pass(tests.mode),
        _ if waived => Gate::Pass(tests.mode),
        _ => Gate::Untested,
    }
}

fn mode_word(mode: TestMode) -> &'static str {
    match mode {
        TestMode::Full => "full",
        TestMode::Related => "related",
        TestMode::Compile => "compile only",
        TestMode::None => "no",
    }
}

/// Adds a note the task's next lane run reads.
pub async fn annotate(task: &CampaignTask, kind: &str, text: &str) -> laravel::Result<()> {
    let mut notes = task.notes();
    notes.push(Annotation {
        kind: kind.to_owned(),
        text: clip(text, 6000),
        at: laravel::now().timestamp(),
    });
    let keep = notes.len().saturating_sub(20);
    let notes: Vec<Annotation> = notes.into_iter().skip(keep).collect();
    update!(CampaignTask::query().filter(CampaignTask::id.eq(task.id)) {
        annotations: Some(laravel::db::Json(notes)),
    })
    .await?;
    Ok(())
}

fn has_note(task: &CampaignTask, kind: &str, text: Option<&str>) -> bool {
    task.notes()
        .iter()
        .any(|note| note.kind == kind && text.is_none_or(|text| note.text == text))
}

/// Hands queued tasks to free lanes. One lane cap covers every campaign; the oldest campaign
/// goes first, then the lowest task number. The claim happens under a transaction lock, the
/// lane runs are queued after it commits.
#[derive(Queueable)]
pub struct DispatchLanes;

#[job(tries = 1, timeout = 1.minutes())]
impl DispatchLanes {
    async fn handle(self) -> laravel::Result<()> {
        let cap = crate::settings::get_int(MAX_LANES).await?.max(1) as usize;
        let claimed = db::transaction(async |_| {
            db::query!("SELECT pg_advisory_xact_lock(hashtext('campaigns:lanes'))")
                .statement()
                .await?;
            let running: Vec<Campaign> = Campaign::query()
                .filter(Campaign::status.eq(CampaignStatus::Running))
                .filter(Campaign::limit_until.is_null())
                .order_by(Campaign::id)
                .get()
                .await?;
            let ids: Vec<u64> = running.iter().map(|campaign| campaign.id).collect();
            let busy = CampaignTask::query()
                .filter(CampaignTask::campaign_id.is_in(ids.clone()))
                .filter(CampaignTask::status.is_in(CampaignTaskStatus::BUSY.to_vec()))
                .count()
                .await? as usize;
            let mut free = cap.saturating_sub(busy);
            let mut claimed = Vec::new();
            for campaign in &running {
                if free == 0 {
                    break;
                }
                let tasks = super::tasks(campaign.id).await?;
                for task in tasks.iter().filter(|task| task.status == CampaignTaskStatus::Queued) {
                    if free == 0 {
                        break;
                    }
                    if !ready(task, &tasks) {
                        continue;
                    }
                    if let Some(task) = move_task(
                        task.id,
                        &[CampaignTaskStatus::Queued],
                        CampaignTaskStatus::InProgress,
                        None,
                    )
                    .await?
                    {
                        free -= 1;
                        claimed.push(task);
                    }
                }
            }
            Ok(claimed)
        })
        .await?;
        for task in claimed {
            RunTask {
                task_id: task.id,
                token: task.owner_token.clone().unwrap_or_default(),
            }
            .dispatch()
            .await?;
        }
        Ok(())
    }
}

/// Whether every task this one depends on has shipped.
fn ready(task: &CampaignTask, all: &[CampaignTask]) -> bool {
    task.depends_on.0.iter().all(|number| {
        all.iter()
            .find(|other| other.number == *number)
            .is_none_or(|other| other.status.is_shipped())
    })
}

/// One lane run of one task, by the holder of its token.
#[derive(Queueable)]
pub struct RunTask {
    pub task_id: u64,
    pub token: String,
}

#[job(tries = 1, timeout = 50.minutes())]
impl RunTask {
    async fn handle(self) -> laravel::Result<()> {
        let Some(task) = CampaignTask::find(self.task_id).await? else {
            return Ok(());
        };
        if task.status != CampaignTaskStatus::InProgress || task.owner_token.as_deref() != Some(self.token.as_str()) {
            return Ok(());
        }
        let campaign = super::found(task.campaign_id).await?;
        if campaign.status != CampaignStatus::Running {
            requeue(&task, &self.token).await?;
            return Ok(());
        }
        if let Decision::Hold { until, .. } = limits::allow(Purpose::Campaign).await? {
            requeue(&task, &self.token).await?;
            return limit_pause(&campaign, Some(until)).await;
        }
        if task.attempts >= task.max_attempts {
            if let Some(task) = hold(&task, Some(&self.token)).await? {
                runs_card(&campaign, &task).await?;
            }
            return Ok(());
        }
        let attempt = task.attempts + 1;
        update!(CampaignTask::query().filter(CampaignTask::id.eq(task.id)) {
            attempts: attempt,
            engineer_branch: Some(super::engineer_branch(&campaign, &task)),
        })
        .await?;
        record(
            campaign.id,
            Some(task.id),
            Member::Engineer,
            Event::LaneStarted {
                number: task.number,
                attempt,
            },
        )
        .await?;
        let repo = super::repository(&campaign).await?;
        let job = LaneJob {
            campaign_id: campaign.id,
            task_id: task.id,
            number: task.number,
            repository_id: repo.id,
            repo: repo.full_name(),
            feature_branch: campaign.feature_branch.clone(),
            branch: super::engineer_branch(&campaign, &task),
            kind: task.kind,
            title: task.title.clone(),
            brief: task.brief.0.clone(),
            scope: task.scope.0.clone(),
            annotations: task.notes(),
            lessons: lessons::for_prompt(repo.id).await?,
            attempt,
            budget_usd: LANE_BUDGET_USD,
            minutes: LANE_MINUTES,
        };
        let lane = laravel::resolve::<dyn Lane>().await?;
        let outcome = lane.work(&job).await;
        charge(task.id, &outcome).await?;
        let task = CampaignTask::find(task.id).await?.unwrap_or(task);
        if task.owner_token.as_deref() != Some(self.token.as_str()) {
            return Ok(());
        }
        handle_outcome(&campaign, &task, &self.token, outcome).await
    }
}

async fn charge(task_id: u64, outcome: &LaneOutcome) -> laravel::Result<()> {
    let cost = match outcome {
        LaneOutcome::Done { cost_usd, .. }
        | LaneOutcome::Question { cost_usd, .. }
        | LaneOutcome::CannotDo { cost_usd, .. }
        | LaneOutcome::EnvBroken { cost_usd, .. }
        | LaneOutcome::Budget { cost_usd } => *cost_usd,
        LaneOutcome::Limit { .. } | LaneOutcome::Unavailable { .. } | LaneOutcome::Wait { .. } => 0.0,
    };
    if cost > 0.0 {
        db::query!("UPDATE campaign_tasks SET cost_usd = cost_usd + {cost} WHERE id = {task_id}")
            .statement()
            .await?;
    }
    Ok(())
}

async fn handle_outcome(
    campaign: &Campaign,
    task: &CampaignTask,
    token: &str,
    outcome: LaneOutcome,
) -> laravel::Result<()> {
    let number = task.number;
    match outcome {
        LaneOutcome::Done {
            head_sha,
            result,
            cost_usd,
        } => {
            record(
                campaign.id,
                Some(task.id),
                Member::Engineer,
                Event::LaneFinished {
                    number,
                    files: result.files.len(),
                    cost_usd,
                },
            )
            .await?;
            update!(CampaignTask::query().filter(CampaignTask::id.eq(task.id)) {
                head_sha: Some(head_sha),
                result: Some(laravel::db::Json(result.clone())),
                last_report: Some(clip(&result.summary, 6000)),
            })
            .await?;
            if task.kind == TaskKind::Investigation {
                return conclude(campaign, task, token, &result.summary).await;
            }
            let Some(task) = move_task(
                task.id,
                &[CampaignTaskStatus::InProgress],
                CampaignTaskStatus::Qa,
                Some(token),
            )
            .await?
            else {
                return Ok(());
            };
            check(campaign, &task).await
        }
        LaneOutcome::Question { text, .. } => {
            record(
                campaign.id,
                Some(task.id),
                Member::Engineer,
                Event::LaneAsked { number },
            )
            .await?;
            let Some(task) = move_task(
                task.id,
                &[CampaignTaskStatus::InProgress],
                CampaignTaskStatus::Blocked,
                Some(token),
            )
            .await?
            else {
                return Ok(());
            };
            cards::open(
                campaign,
                NewCard::new(
                    CardKind::Question,
                    Member::Pm,
                    format!(
                        "The engineer on task {number}, {}, asks: {}",
                        task.title,
                        clip(&text, 1500)
                    ),
                )
                .options(vec![CardOption::new("answer", "Answer").with_text(1)])
                .task(task.id)
                .meta(json!({ "phase": "build" }))
                .blocking(),
            )
            .await?;
            Ok(())
        }
        LaneOutcome::CannotDo { why, .. } => recover(campaign, task, Some(token), &why).await,
        LaneOutcome::EnvBroken { why, .. } => env_broken(campaign, task, token, &why).await,
        LaneOutcome::Limit { until } => {
            requeue(task, token).await?;
            limit_pause(campaign, until).await
        }
        LaneOutcome::Budget { .. } => {
            if let Some(task) = hold(task, Some(token)).await? {
                runs_card(campaign, &task).await?;
            }
            Ok(())
        }
        LaneOutcome::Wait { why } => {
            tracing::info!(campaign = campaign.id, task = task.id, %why, "the lane waits");
            let task_id = task.id;
            db::query!("UPDATE campaign_tasks SET attempts = GREATEST(attempts - 1, 0) WHERE id = {task_id}")
                .statement()
                .await?;
            requeue(task, token).await
        }
        LaneOutcome::Unavailable { why } => {
            record(
                campaign.id,
                Some(task.id),
                Member::Devops,
                Event::LaneFailed {
                    number,
                    reason: why.clone(),
                },
            )
            .await?;
            if let Some(task) = hold(task, Some(token)).await? {
                env_card(campaign, &task, &why).await?;
            }
            Ok(())
        }
    }
}

/// QA's check of a task in `qa`: the files, then the tests, then CI files.
pub async fn check(campaign: &Campaign, task: &CampaignTask) -> laravel::Result<()> {
    let result = task.result.as_ref().map(|json| json.0.clone()).unwrap_or_default();
    let head = task.head_sha.clone().unwrap_or_default();
    let ci = match verify(&result.files, &task.scope.0) {
        Verdict::Reject(reason) => return qa_failed(campaign, task, &reason).await,
        Verdict::NeedsCi(files) => files,
        Verdict::Ok => Vec::new(),
    };
    let waived = has_waiver(task, &head);
    match gate(&result.tests, waived) {
        Gate::Failing(tests) => {
            let list: Vec<&str> = tests.iter().take(8).map(String::as_str).collect();
            return qa_failed(campaign, task, &format!("Tests failed: {}.", list.join(", "))).await;
        }
        Gate::Untested => {
            if let Some(task) = hold(task, None).await? {
                cards::open(
                    campaign,
                    NewCard::new(
                        CardKind::Untested,
                        Member::Qa,
                        format!(
                            "Task {}, {}, came back but its tests couldn't run, so QA can't pass it. Waive the tests with a reason, or have DevOps rebuild the environment.",
                            task.number, task.title
                        ),
                    )
                    .options(vec![
                        CardOption::new("waive", "Waive the tests").with_text(10),
                        CardOption::new("rebuild", "Rebuild the environment"),
                    ])
                    .task(task.id)
                    .meta(json!({ "head_sha": head })),
                )
                .await?;
            }
            return Ok(());
        }
        Gate::Pass(mode) => {
            record(
                campaign.id,
                Some(task.id),
                Member::Qa,
                Event::QaPassed {
                    number: task.number,
                    mode: mode_word(mode).into(),
                },
            )
            .await?;
        }
    }
    if !ci.is_empty() && !has_note(task, "ci_approved", Some(&head)) {
        if let Some(task) = hold(task, None).await? {
            cards::open(
                campaign,
                NewCard::new(
                    CardKind::CiApproval,
                    Member::Qa,
                    format!(
                        "Task {}, {}, changes CI files, which only you may approve: {}. Approving pushes exactly this head.",
                        task.number,
                        task.title,
                        ci.join(", ")
                    ),
                )
                .options(vec![
                    CardOption::new("approve", "Approve the CI change"),
                    CardOption::new("reject", "Send it back").destructive(),
                ])
                .task(task.id)
                .meta(json!({ "head_sha": head, "files": ci })),
            )
            .await?;
        }
        return Ok(());
    }
    MergeTask { task_id: task.id }.dispatch().await?;
    Ok(())
}

fn has_waiver(task: &CampaignTask, head: &str) -> bool {
    !head.is_empty()
        && task
            .notes()
            .iter()
            .any(|note| note.kind == "waiver" && note.text.starts_with(&format!("{head}:")))
}

async fn qa_failed(campaign: &Campaign, task: &CampaignTask, reason: &str) -> laravel::Result<()> {
    record(
        campaign.id,
        Some(task.id),
        Member::Qa,
        Event::QaFailed {
            number: task.number,
            reason: clip(reason, 500),
        },
    )
    .await?;
    let attempts = task.qa_attempts + 1;
    update!(CampaignTask::query().filter(CampaignTask::id.eq(task.id)) {
        qa_attempts: attempts,
        last_error: Some(clip(reason, 2000)),
    })
    .await?;
    annotate(task, "qa", reason).await?;
    if attempts >= MAX_QA_ATTEMPTS {
        return recover(
            campaign,
            task,
            None,
            &format!("QA failed it {attempts} times. Last: {reason}"),
        )
        .await;
    }
    let from = [
        CampaignTaskStatus::Qa,
        CampaignTaskStatus::InProgress,
        CampaignTaskStatus::Held,
    ];
    if move_task(task.id, &from, CampaignTaskStatus::Queued, None)
        .await?
        .is_some()
    {
        DispatchLanes.dispatch().await?;
    }
    Ok(())
}

async fn conclude(campaign: &Campaign, task: &CampaignTask, token: &str, summary: &str) -> laravel::Result<()> {
    if move_task(
        task.id,
        &[CampaignTaskStatus::InProgress],
        CampaignTaskStatus::Concluded,
        Some(token),
    )
    .await?
    .is_none()
    {
        return Ok(());
    }
    record(
        campaign.id,
        Some(task.id),
        Member::Engineer,
        Event::Concluded { number: task.number },
    )
    .await?;
    for other in super::tasks(campaign.id).await? {
        if other.depends_on.0.contains(&task.number) {
            annotate(&other, "intel", &format!("Task {} found: {summary}", task.number)).await?;
        }
    }
    settle(campaign.id).await
}

/// Gives a task back to the queue, as its owner.
pub async fn requeue(task: &CampaignTask, token: &str) -> laravel::Result<()> {
    move_task(
        task.id,
        CampaignTaskStatus::BUSY,
        CampaignTaskStatus::Queued,
        Some(token),
    )
    .await?;
    Ok(())
}

/// Parks a task on a card. `token` is the lane's, or None for a task QA holds.
async fn hold(task: &CampaignTask, token: Option<&str>) -> laravel::Result<Option<CampaignTask>> {
    let from = [
        CampaignTaskStatus::InProgress,
        CampaignTaskStatus::Qa,
        CampaignTaskStatus::Queued,
        CampaignTaskStatus::Blocked,
    ];
    move_task(task.id, &from, CampaignTaskStatus::Held, token).await
}

/// A lane that couldn't finish: one more run with a note, then the task-stuck card.
pub async fn recover(campaign: &Campaign, task: &CampaignTask, token: Option<&str>, why: &str) -> laravel::Result<()> {
    record(
        campaign.id,
        Some(task.id),
        Member::Engineer,
        Event::LaneFailed {
            number: task.number,
            reason: clip(why, 500),
        },
    )
    .await?;
    update!(CampaignTask::query().filter(CampaignTask::id.eq(task.id)) {
        last_error: Some(clip(why, 2000)),
    })
    .await?;
    if !has_note(task, "retry", None) {
        annotate(task, "retry", &format!("The last run didn't finish: {why}")).await?;
        let from = [
            CampaignTaskStatus::InProgress,
            CampaignTaskStatus::Qa,
            CampaignTaskStatus::Held,
            CampaignTaskStatus::Queued,
        ];
        let moved = match token {
            Some(token) => move_task(task.id, &from, CampaignTaskStatus::Queued, Some(token)).await?,
            None => move_task(task.id, &from, CampaignTaskStatus::Queued, None).await?,
        };
        if moved.is_some() {
            record(
                campaign.id,
                Some(task.id),
                Member::Lead,
                Event::TaskRequeued {
                    number: task.number,
                    reason: "one more run".into(),
                },
            )
            .await?;
            DispatchLanes.dispatch().await?;
        }
        return Ok(());
    }
    let Some(task) = hold(task, token).await? else {
        return Ok(());
    };
    cards::open(
        campaign,
        NewCard::new(
            CardKind::TaskStuck,
            Member::Lead,
            format!("Task {}, {}, is stuck: {}", task.number, task.title, clip(why, 1200)),
        )
        .options(vec![
            CardOption::new("retry", "Retry once more"),
            CardOption::new("guidance", "Retry with guidance").with_text(20),
            CardOption::new("drop", "Drop the task").destructive(),
            CardOption::new("abort", "Abort mission").destructive(),
        ])
        .task(task.id)
        .blocking(),
    )
    .await?;
    Ok(())
}

/// The one repair route: the first break restarts or rebuilds the environment and runs the task
/// again; a second goes to the owner.
async fn env_broken(campaign: &Campaign, task: &CampaignTask, token: &str, why: &str) -> laravel::Result<()> {
    record(
        campaign.id,
        Some(task.id),
        Member::Devops,
        Event::LaneFailed {
            number: task.number,
            reason: clip(why, 500),
        },
    )
    .await?;
    if !has_note(task, "devops", None)
        && let Some(action) = repair_environment(campaign).await?
    {
        annotate(
            task,
            "devops",
            &format!("The environment broke ({why}); DevOps {action}."),
        )
        .await?;
        record(
            campaign.id,
            Some(task.id),
            Member::Devops,
            Event::EnvRepaired { action },
        )
        .await?;
        requeue(task, token).await?;
        DispatchLanes.dispatch().await?;
        return Ok(());
    }
    if let Some(task) = hold(task, Some(token)).await? {
        env_card(campaign, &task, why).await?;
    }
    Ok(())
}

/// Restarts the campaign's environment, or rebuilds it when it can't start. None when there is
/// nothing DevOps can do, such as the runner being off.
pub async fn repair_environment(campaign: &Campaign) -> laravel::Result<Option<String>> {
    if !crate::runner::enabled() {
        return Ok(None);
    }
    let repo = super::repository(campaign).await?;
    let env = crate::runner::environment_for(Some(campaign.id), &repo).await?;
    if crate::runner::restart(&env).await?.is_ok() {
        return Ok(Some("restarted the environment".into()));
    }
    Ok(match crate::runner::arm(&env, None).await? {
        Ok(_) => Some("rebuilt the environment".into()),
        Err(_) => None,
    })
}

async fn env_card(campaign: &Campaign, task: &CampaignTask, why: &str) -> laravel::Result<()> {
    cards::open(
        campaign,
        NewCard::new(
            CardKind::EnvFault,
            Member::Devops,
            format!("Task {} can't run: {}", task.number, clip(why, 1200)),
        )
        .options(vec![
            CardOption::new("retry", "Retry the environment"),
            CardOption::new("abort", "Abort mission").destructive(),
        ])
        .task(task.id)
        .blocking(),
    )
    .await?;
    Ok(())
}

async fn runs_card(campaign: &Campaign, task: &CampaignTask) -> laravel::Result<()> {
    cards::open(
        campaign,
        NewCard::new(
            CardKind::Budget,
            Member::Lead,
            format!(
                "Task {}, {}, used all {} lane runs it may have.",
                task.number, task.title, task.max_attempts
            ),
        )
        .options(vec![
            CardOption::new("more", "Allow 3 more sessions"),
            CardOption::new("drop", "Drop the task").destructive(),
        ])
        .task(task.id),
    )
    .await?;
    Ok(())
}

/// Takes a task down, and every task that depends on it, then settles the campaign.
pub async fn down(campaign_id: u64, task: &CampaignTask, reason: &str) -> laravel::Result<()> {
    let all = super::tasks(campaign_id).await?;
    let mut queue = vec![(task.clone(), reason.to_owned())];
    while let Some((task, reason)) = queue.pop() {
        let moved = update!(CampaignTask::query()
            .filter(CampaignTask::id.eq(task.id))
            .filter(CampaignTask::status.is_in(CampaignTaskStatus::LIVE.to_vec())) {
            status: CampaignTaskStatus::Failed,
            last_error: Some(clip(&reason, 2000)),
            owner_token: None::<String>,
            lease_until: None::<Timestamp>,
        })
        .await?;
        if moved == 0 {
            continue;
        }
        cards::withdraw_task(task.id).await?;
        record(
            campaign_id,
            Some(task.id),
            Member::Lead,
            Event::TaskDown {
                number: task.number,
                reason: clip(&reason, 500),
            },
        )
        .await?;
        for other in all.iter().filter(|other| other.depends_on.0.contains(&task.number)) {
            queue.push((
                other.clone(),
                format!("It depends on task {}, which is down.", task.number),
            ));
        }
    }
    settle(campaign_id).await
}

/// Whether a failed task was dropped on purpose, so it doesn't count as down.
pub fn dropped(task: &CampaignTask) -> bool {
    task.last_error
        .as_deref()
        .is_some_and(|error| error.starts_with("Dropped"))
}

/// Once nothing is in flight: open the pull request, offer part of the work, or end.
pub async fn settle(campaign_id: u64) -> laravel::Result<()> {
    let Some(campaign) = Campaign::find(campaign_id).await? else {
        return Ok(());
    };
    if campaign.status != CampaignStatus::Running {
        return Ok(());
    }
    let tasks = super::tasks(campaign.id).await?;
    if tasks.iter().any(|task| !task.status.is_done()) {
        if tasks.iter().any(|task| task.status == CampaignTaskStatus::Queued) {
            DispatchLanes.dispatch().await?;
        }
        return Ok(());
    }
    if campaign.umbrella_pr_number.is_some() {
        return super::feedback::landed(&campaign).await;
    }
    let merged = tasks
        .iter()
        .filter(|task| task.status == CampaignTaskStatus::Merged)
        .count();
    let down: Vec<&CampaignTask> = tasks
        .iter()
        .filter(|task| task.status == CampaignTaskStatus::Failed && !dropped(task))
        .collect();
    if !down.is_empty() && merged > 0 {
        return partial_card(&campaign, &down).await;
    }
    if merged == 0 {
        let to = if down.is_empty() {
            CampaignStatus::NoChanges
        } else {
            CampaignStatus::Failed
        };
        if let Some(campaign) = transition(campaign.id, &[CampaignStatus::Running], to).await? {
            if to == CampaignStatus::Failed {
                super::actions::failed(&campaign, "Every task went down, so nothing shipped.").await?;
            } else {
                super::issues::milestone(campaign.id, super::issues::Milestone::NoChanges).await?;
            }
        }
        return Ok(());
    }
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
    Ok(())
}

async fn partial_card(campaign: &Campaign, down: &[&CampaignTask]) -> laravel::Result<()> {
    let open = CampaignCard::query()
        .filter(CampaignCard::campaign_id.eq(campaign.id))
        .filter(CampaignCard::kind.eq(CardKind::PartialDelivery))
        .filter(CampaignCard::status.eq(CardStatus::Open))
        .count()
        .await?;
    if open > 0 {
        return Ok(());
    }
    let list: Vec<String> = down
        .iter()
        .map(|task| format!("task {} ({})", task.number, task.title))
        .collect();
    cards::open(
        campaign,
        NewCard::new(
            CardKind::PartialDelivery,
            Member::Pm,
            format!(
                "Everything else landed, but {} went down: {}. Open the pull request with what landed, try those tasks again, or abort.",
                if down.len() == 1 { "one task" } else { "some tasks" },
                list.join(", ")
            ),
        )
        .options(vec![
            CardOption::new("open", "Open the pull request"),
            CardOption::new("retry", "Retry the downed tasks"),
            CardOption::new("abort", "Abort mission").destructive(),
        ])
        .blocking(),
    )
    .await?;
    Ok(())
}

/// Merges a task's branch into the feature branch, only at the head QA checked.
#[derive(Queueable)]
pub struct MergeTask {
    pub task_id: u64,
}

#[job(tries = 1, timeout = 10.minutes())]
impl MergeTask {
    async fn handle(self) -> laravel::Result<()> {
        let Some(task) = CampaignTask::find(self.task_id).await? else {
            return Ok(());
        };
        if task.status != CampaignTaskStatus::Qa {
            return Ok(());
        }
        let campaign = super::found(task.campaign_id).await?;
        if campaign.status != CampaignStatus::Running {
            return Ok(());
        }
        let repo = super::repository(&campaign).await?.full_name();
        let (Some(branch), Some(head)) = (task.engineer_branch.clone(), task.head_sha.clone()) else {
            return recover(
                &campaign,
                &task,
                None,
                "The lane didn't say which branch and commit to merge.",
            )
            .await;
        };
        let gh = laravel::resolve::<dyn Gh>().await?;
        let result = task.result.as_ref().map(|json| json.0.clone()).unwrap_or_default();
        let pull = gh
            .open_pull_request(
                &repo,
                &NewPull {
                    head: branch,
                    base: campaign.feature_branch.clone(),
                    title: clip(
                        &format!("{} task {}: {}", campaign.label(), task.number, task.title),
                        250,
                    ),
                    body: format!(
                        "Part of {} for #{}.\n\n{}",
                        campaign.label(),
                        campaign.issue_number,
                        clip(&result.summary, 3000)
                    ),
                    draft: false,
                },
            )
            .await;
        let pull = match pull {
            Ok(pull) => pull,
            Err(error) => {
                return recover(
                    &campaign,
                    &task,
                    None,
                    &format!("GitHub refused the pull request: {error}"),
                )
                .await;
            }
        };
        update!(CampaignTask::query().filter(CampaignTask::id.eq(task.id)) {
            engineer_pr_number: Some(pull.number as i32),
        })
        .await?;
        let sha = match gh.merge_pull_request(&repo, pull.number, &head).await {
            Ok(sha) => sha,
            Err(error) => {
                return recover(
                    &campaign,
                    &task,
                    None,
                    &format!("The merge failed, so the lane must rebase on the feature branch: {error}"),
                )
                .await;
            }
        };
        let moved = update!(CampaignTask::query()
            .filter(CampaignTask::id.eq(task.id))
            .filter(CampaignTask::status.eq(CampaignTaskStatus::Qa)) {
            status: CampaignTaskStatus::Merged,
            merge_sha: Some(sha.clone()),
            owner_token: None::<String>,
            lease_until: None::<Timestamp>,
        })
        .await?;
        if moved == 0 {
            return Ok(());
        }
        record(
            campaign.id,
            Some(task.id),
            Member::Lead,
            Event::Merged {
                number: task.number,
                sha,
            },
        )
        .await?;
        settle(campaign.id).await
    }
}

/// Opens the umbrella pull request and hands it to Reviews for the branch review.
#[derive(Queueable)]
pub struct Finalize {
    pub campaign_id: u64,
}

#[job(tries = 1, timeout = 10.minutes())]
impl Finalize {
    async fn handle(self) -> laravel::Result<()> {
        let Some(campaign) = Campaign::find(self.campaign_id).await? else {
            return Ok(());
        };
        if campaign.status != CampaignStatus::Merging {
            return Ok(());
        }
        let repo = super::repository(&campaign).await?.full_name();
        let tasks = super::tasks(campaign.id).await?;
        let gh = laravel::resolve::<dyn Gh>().await?;
        let pull = gh
            .open_pull_request(
                &repo,
                &NewPull {
                    head: campaign.feature_branch.clone(),
                    base: campaign.base_branch.clone(),
                    title: clip(&campaign.issue_title, 250),
                    body: umbrella_body(&campaign, &tasks),
                    draft: false,
                },
            )
            .await;
        let pull = match pull {
            Ok(pull) => pull,
            Err(error) => {
                return super::planning::stage_failed(
                    &campaign,
                    &format!("GitHub refused the umbrella pull request: {error}"),
                )
                .await;
            }
        };
        update!(Campaign::query().filter(Campaign::id.eq(campaign.id)) {
            umbrella_pr_url: Some(pull.url.clone()),
            umbrella_pr_number: Some(pull.number as i32),
        })
        .await?;
        record(
            campaign.id,
            None,
            Member::Lead,
            Event::PullOpened { url: pull.url.clone() },
        )
        .await?;
        let Some(mut campaign) =
            transition(campaign.id, &[CampaignStatus::Merging], CampaignStatus::BranchReview).await?
        else {
            return Ok(());
        };
        match reviews::start_at(&pull.url, campaign.user_id, true, ReviewSource::Auto, None).await? {
            Ok(Started::Created(review) | Started::Existing(review)) => {
                update!(campaign {
                    review_id: Some(review.id)
                })
                .await?;
                record(
                    campaign.id,
                    None,
                    Member::Lead,
                    Event::ReviewStarted { review: review.id },
                )
                .await?;
            }
            Err(why) => {
                tracing::warn!(campaign = campaign.id, %why, "branch review couldn't start");
            }
        }
        review_done(campaign.id).await
    }
}

/// Moves a campaign whose branch review finished on to the owner.
pub async fn review_done(campaign_id: u64) -> laravel::Result<()> {
    let Some(campaign) = Campaign::find(campaign_id).await? else {
        return Ok(());
    };
    if campaign.status != CampaignStatus::BranchReview {
        return Ok(());
    }
    if let Some(review_id) = campaign.review_id
        && let Some(review) = crate::models::Review::find(review_id).await?
    {
        let finished = [
            ReviewStatus::Ready,
            ReviewStatus::Posted,
            ReviewStatus::Failed,
            ReviewStatus::Aborted,
            ReviewStatus::Discarded,
        ];
        if !finished.contains(&review.status) {
            return Ok(());
        }
        record(campaign.id, None, Member::Lead, Event::ReviewDone { review: review.id }).await?;
    }
    super::actions::ready(&campaign).await
}

fn umbrella_body(campaign: &Campaign, tasks: &[CampaignTask]) -> String {
    let mut body = String::new();
    if let Some(plan) = campaign.current_plan() {
        body.push_str(&clip(&plan.summary, 2000));
        body.push_str("\n\n");
    }
    body.push_str(&format!("For #{}.\n\n## Tasks\n\n", campaign.issue_number));
    for task in tasks {
        let state = match task.status {
            CampaignTaskStatus::Merged => "landed",
            CampaignTaskStatus::Concluded => "reported",
            _ if dropped(task) => "dropped",
            _ => "not delivered",
        };
        body.push_str(&format!("- {}. {} ({state})\n", task.number, clip(&task.title, 200)));
    }
    body.push_str("\n_Built by Anaya's mission team._");
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(list: &[&str]) -> Vec<String> {
        list.iter().map(|path| (*path).to_owned()).collect()
    }

    #[test]
    fn a_change_inside_its_scope_passes() {
        let scope = paths(&["src/orders/", "tests/orders_test.rs"]);
        assert_eq!(
            verify(&paths(&["src/orders/csv.rs", "tests/orders_test.rs"]), &scope),
            Verdict::Ok
        );
        assert_eq!(
            verify(&paths(&["src/orders/csv.rs", "Cargo.lock"]), &scope),
            Verdict::Ok
        );
    }

    #[test]
    fn empty_out_of_scope_and_denied_changes_are_refused() {
        let scope = paths(&["src/orders/"]);
        assert_eq!(verify(&[], &scope), Verdict::Reject("The lane changed nothing.".into()));
        assert!(
            matches!(verify(&paths(&["src/users/mod.rs"]), &scope), Verdict::Reject(why) if why.contains("outside"))
        );
        assert!(matches!(
            verify(&paths(&["src/orders/node_modules/x.js"]), &scope),
            Verdict::Reject(_)
        ));
        assert!(matches!(
            verify(&paths(&["vendor/lib.php"]), &scope),
            Verdict::Reject(_)
        ));
        assert!(
            matches!(verify(&paths(&[".anaya/compose.yml"]), &scope), Verdict::Reject(why) if why.contains("DevOps"))
        );
        let many: Vec<String> = (0..401).map(|n| format!("src/orders/{n}.rs")).collect();
        assert!(matches!(verify(&many, &scope), Verdict::Reject(_)));
    }

    #[test]
    fn ci_files_need_the_owner() {
        let scope = paths(&["src/orders/"]);
        assert_eq!(
            verify(&paths(&["src/orders/csv.rs", ".github/workflows/ci.yml"]), &scope),
            Verdict::NeedsCi(paths(&[".github/workflows/ci.yml"]))
        );
    }

    #[test]
    fn scope_entries_cover_folders_and_files() {
        let scope = paths(&["src/orders", "README.md"]);
        assert!(in_scope("src/orders/csv.rs", &scope));
        assert!(in_scope("README.md", &scope));
        assert!(!in_scope("src/ordersx/csv.rs", &scope));
        assert!(in_scope("anything", &paths(&["*"])));
    }

    #[test]
    fn the_gate_passes_full_or_related_tests_only() {
        let full = Tests {
            mode: TestMode::Full,
            ..Tests::default()
        };
        assert_eq!(gate(&full, false), Gate::Pass(TestMode::Full));
        let related = Tests {
            mode: TestMode::Related,
            ..Tests::default()
        };
        assert_eq!(gate(&related, false), Gate::Pass(TestMode::Related));
        let compiled = Tests {
            mode: TestMode::Compile,
            ..Tests::default()
        };
        assert_eq!(gate(&compiled, false), Gate::Untested);
        assert_eq!(gate(&Tests::default(), false), Gate::Untested);
        assert_eq!(
            gate(&compiled, true),
            Gate::Pass(TestMode::Compile),
            "a waiver for this head"
        );
    }

    #[test]
    fn failures_already_on_the_feature_branch_are_not_blamed() {
        let tests = Tests {
            mode: TestMode::Full,
            failed: paths(&["orders::flaky", "orders::csv"]),
            known: paths(&["orders::flaky"]),
        };
        assert_eq!(gate(&tests, false), Gate::Failing(paths(&["orders::csv"])));
        let known_only = Tests {
            mode: TestMode::Full,
            failed: paths(&["orders::flaky"]),
            known: paths(&["orders::flaky"]),
        };
        assert_eq!(gate(&known_only, false), Gate::Pass(TestMode::Full));
        let failing = Tests {
            mode: TestMode::Full,
            failed: paths(&["orders::csv"]),
            known: vec![],
        };
        assert_eq!(
            gate(&failing, true),
            Gate::Failing(paths(&["orders::csv"])),
            "a waiver never hides a failure"
        );
    }
}
