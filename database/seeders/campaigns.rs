//! Sample Campaigns data for development and screenshots: `anaya db:seed campaigns`. Four
//! fictional campaigns on example-org/example-app: one building, one whose plan waits for the
//! owner, one proposed by the issue watch and one completed. Nothing here reaches GitHub or Claude.

use laravel::db::{Json, seeder};
use laravel::model::{create, update};
use laravel::time::{Timestamp, ToSpan};

use crate::campaigns::{Event, MAX_LANE_RUNS, record};
use crate::models::{
    Brief, Campaign, CampaignCard, CampaignSource, CampaignStatus, CampaignTask, CampaignTaskStatus, CardKind,
    CardOption, CardStatus, LaneResult, Member, Plan, PlannedTask, RepoSource, Repository, TestMode, Tests, User,
};

async fn repository() -> laravel::Result<Repository> {
    if let Some(repo) = crate::repositories::find("example-org", "example-app").await? {
        return Ok(repo);
    }
    create!(Repository {
        owner: "example-org",
        name: "example-app",
        default_branch: "main",
        archived: false,
        disabled: false,
        can_push: true,
        enabled: true,
        auto_review: false,
        source: RepoSource::Github,
    })
    .await
}

fn planned(title: &str, what: &str, scope: &str, depends_on: Vec<u32>) -> PlannedTask {
    PlannedTask {
        title: title.into(),
        what: what.into(),
        why: "The issue asks for it.".into(),
        how: format!("Change the files under {scope} and add tests."),
        scope: vec![scope.into()],
        depends_on,
        ..PlannedTask::default()
    }
}

async fn campaign(
    repo: &Repository,
    user: Option<u64>,
    number: i32,
    title: &str,
    status: CampaignStatus,
    source: CampaignSource,
) -> laravel::Result<Campaign> {
    create!(Campaign {
        repository_id: repo.id,
        user_id: user,
        source: source,
        issue_url: format!("https://github.com/example-org/example-app/issues/{number}"),
        issue_number: number,
        issue_title: title,
        issue_body: Some(format!("{title}. Sample issue text.")),
        base_branch: "main",
        feature_branch: crate::campaigns::feature_branch(number as u64, title),
        status: status,
        calls_cap: 50,
    })
    .await
}

async fn message(campaign: &Campaign, author: Member, body: &str) -> laravel::Result<CampaignCard> {
    create!(CampaignCard {
        campaign_id: campaign.id,
        kind: CardKind::Message,
        author: author,
        body: body,
        status: CardStatus::Info,
    })
    .await
}

async fn card(
    campaign: &Campaign,
    kind: CardKind,
    body: &str,
    options: Vec<CardOption>,
    pinned: bool,
) -> laravel::Result<CampaignCard> {
    create!(CampaignCard {
        campaign_id: campaign.id,
        kind: kind,
        author: Member::Pm,
        body: body,
        options: Some(Json(options)),
        status: CardStatus::Open,
        pinned: pinned,
        pushed: true,
    })
    .await
}

async fn tasks(campaign: &Campaign, plan: &Plan, states: &[CampaignTaskStatus]) -> laravel::Result<()> {
    for (index, (task, status)) in plan.tasks.iter().zip(states).enumerate() {
        let number = index as i32 + 1;
        let shipped = *status == CampaignTaskStatus::Merged;
        create!(CampaignTask {
            campaign_id: campaign.id,
            number: number,
            title: task.title.clone(),
            stack: "app",
            brief: Json(Brief {
                what: task.what.clone(),
                why: task.why.clone(),
                how: task.how.clone(),
            }),
            scope: Json(task.scope.clone()),
            depends_on: Json(task.depends_on.iter().map(|dep| *dep as i32).collect::<Vec<_>>()),
            status: *status,
            attempts: if *status == CampaignTaskStatus::Queued { 0 } else { 1 },
            max_attempts: MAX_LANE_RUNS,
            cost_usd: if shipped { 1.2 } else { 0.4 },
            engineer_branch: Some(format!("{}-t{number}", campaign.feature_branch)),
            engineer_pr_number: shipped.then_some(200 + number),
            merge_sha: shipped.then(|| format!("{:0>40}", number)),
            result: shipped.then(|| {
                Json(LaneResult {
                    files: vec![format!("{}example_{number}.rs", task.scope[0])],
                    tests: Tests {
                        mode: TestMode::Full,
                        ..Tests::default()
                    },
                    summary: format!("Did {}.", task.title.to_lowercase()),
                })
            }),
        })
        .await?;
        if shipped {
            record(
                campaign.id,
                None,
                Member::Engineer,
                Event::LaneStarted { number, attempt: 1 },
            )
            .await?;
            record(
                campaign.id,
                None,
                Member::Lead,
                Event::Merged {
                    number,
                    sha: format!("{:0>7}", number),
                },
            )
            .await?;
        }
    }
    Ok(())
}

#[seeder]
pub async fn campaigns() -> laravel::Result<()> {
    let repo = repository().await?;
    let user = User::query().order_by(User::id).first().await?.map(|user| user.id);
    let now = Timestamp::now();

    // Building: one task merged, one in a lane, one waiting for it.
    let plan = Plan {
        summary: "Add a CSV export to the orders page: a writer, a download route and a button.".into(),
        tasks: vec![
            planned(
                "Build the CSV writer",
                "Turn orders into CSV rows.",
                "src/orders/",
                vec![],
            ),
            planned("Add the download route", "Serve the CSV file.", "src/http/", vec![1]),
            planned(
                "Add the export button",
                "A button on the orders page.",
                "resources/js/",
                vec![2],
            ),
        ],
        decisions: vec!["Only paid orders go in the file.".into()],
        notes: vec![],
    };
    let building = campaign(
        &repo,
        user,
        12,
        "Export orders as CSV",
        CampaignStatus::Running,
        CampaignSource::Owner,
    )
    .await?;
    update!(Campaign::query().filter(Campaign::id.eq(building.id)) {
        plan: Some(Json(plan.clone())),
        forecast_usd: 19.5,
        calls_used: 9,
        engaged_at: Some(now - 5.hours()),
        approved_at: Some(now - 4.hours()),
    })
    .await?;
    record(building.id, None, Member::Owner, Event::Engaged).await?;
    message(
        &building,
        Member::Pm,
        "I'm reading the issue now. I'll ask here if I need anything before I plan.",
    )
    .await?;
    let asked = create!(CampaignCard {
        campaign_id: building.id,
        kind: CardKind::Question,
        author: Member::Pm,
        body: "Should the file include cancelled orders?",
        options: Some(Json(vec![
            CardOption::new("s0", "Yes, all orders"),
            CardOption::new("s1", "No, only paid ones"),
        ])),
        recommended: Some("No, only paid ones".to_owned()),
        status: CardStatus::Answered,
        answer: Some("No, only paid ones".to_owned()),
        answered_with: Some("s1".to_owned()),
        answered_at: Some(now - 5.hours()),
        pushed: true,
    })
    .await?;
    record(
        building.id,
        None,
        Member::Owner,
        Event::Answered {
            card: asked.id,
            by: "you".into(),
        },
    )
    .await?;
    record(building.id, None, Member::Pm, Event::PlanWritten { tasks: 3, round: 0 }).await?;
    record(building.id, None, Member::Owner, Event::PlanApproved).await?;
    tasks(
        &building,
        &plan,
        &[
            CampaignTaskStatus::Merged,
            CampaignTaskStatus::InProgress,
            CampaignTaskStatus::Queued,
        ],
    )
    .await?;
    message(&building, Member::Lead, "T1 is merged. T2 is being built now.").await?;

    // The plan waits for the owner.
    let waiting_plan = Plan {
        summary: "Show a clear message when a session expires, and send the person back where they were.".into(),
        tasks: vec![
            planned(
                "Keep the intended page",
                "Remember where the person was going.",
                "src/http/",
                vec![],
            ),
            planned(
                "Write the message",
                "Explain that the session ended.",
                "resources/js/",
                vec![1],
            ),
        ],
        decisions: vec![],
        notes: vec!["minor: Cover the redirect with a test.".into()],
    };
    let waiting = campaign(
        &repo,
        user,
        30,
        "Explain expired sessions",
        CampaignStatus::AwaitingPlanApproval,
        CampaignSource::Owner,
    )
    .await?;
    update!(Campaign::query().filter(Campaign::id.eq(waiting.id)) {
        plan: Some(Json(waiting_plan.clone())),
        forecast_usd: 13.0,
        calls_used: 3,
        engaged_at: Some(now - 1.hours()),
    })
    .await?;
    tasks(
        &waiting,
        &waiting_plan,
        &[CampaignTaskStatus::Queued, CampaignTaskStatus::Queued],
    )
    .await?;
    card(
        &waiting,
        CardKind::PlanApproval,
        "The plan has 2 tasks and should cost about $13.00. Proceed to start the build, or hold it.",
        vec![CardOption::new("proceed", "Proceed"), CardOption::new("hold", "Hold")],
        true,
    )
    .await?;

    // Proposed by the issue watch.
    let proposed = campaign(
        &repo,
        user,
        41,
        "Add a dark theme to the invoice print view",
        CampaignStatus::AwaitingApproval,
        CampaignSource::IssueWatch,
    )
    .await?;
    record(proposed.id, None, Member::System, Event::Proposed).await?;
    create!(CampaignCard {
        campaign_id: proposed.id,
        kind: CardKind::Proposal,
        author: Member::System,
        body: "#41 Add a dark theme to the invoice print view. Engage it to let the PM read it and plan, or dismiss it.",
        options: Some(Json(vec![
            CardOption::new("engage", "Engage"),
            CardOption::new("dismiss", "Dismiss").destructive(),
        ])),
        status: CardStatus::Open,
        pushed: true,
    })
    .await?;

    // Completed last week.
    let done = campaign(
        &repo,
        user,
        7,
        "Fix rounding in order totals",
        CampaignStatus::Completed,
        CampaignSource::Owner,
    )
    .await?;
    update!(Campaign::query().filter(Campaign::id.eq(done.id)) {
        forecast_usd: 7.5,
        calls_used: 6,
        umbrella_pr_url: Some("https://github.com/example-org/example-app/pull/188".to_owned()),
        umbrella_pr_number: Some(188),
        engaged_at: Some(now - 170.hours()),
        approved_at: Some(now - 169.hours()),
        finished_at: Some(now - 150.hours()),
    })
    .await?;
    record(
        done.id,
        None,
        Member::System,
        Event::Finished {
            status: "completed".into(),
        },
    )
    .await?;
    Ok(())
}
