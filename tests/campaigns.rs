mod support;

use std::sync::Arc;

use app::campaigns::engine::{Lane, LaneOutcome};
use app::campaigns::fake::FakeLane;
use app::campaigns::{actions, cards, tick};
use app::claude::cli::{Cli, CliRun, FakeCli, result_json};
use app::github::fake::FakeGh;
use app::github::{Gh, IssueDetail, PullFeedback, PullRequest};
use app::models::{
    Campaign, CampaignCard, CampaignFeedback, CampaignSource, CampaignStatus, CampaignTask, CampaignTaskStatus,
    CardKind, CardStatus, FeedbackStatus, RepoSource, Repository,
};
use app::whatsapp::cards::handler;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::json;
use support::*;

const REPO: &str = "example-org/example-app";
const ISSUE: &str = "https://github.com/example-org/example-app/issues/12";

struct Fakes {
    gh: Arc<FakeGh>,
    cli: Arc<FakeCli>,
    lane: Arc<FakeLane>,
}

fn fakes(app: &Application) -> Fakes {
    let gh = Arc::new(FakeGh::new());
    app.swap_as(Arc::clone(&gh) as Arc<dyn Gh>);
    let cli = Arc::new(FakeCli::new());
    app.swap_as(Arc::clone(&cli) as Arc<dyn Cli>);
    let lane = Arc::new(FakeLane::new());
    app.swap_as(Arc::clone(&lane) as Arc<dyn Lane>);
    Fakes { gh, cli, lane }
}

async fn repository() -> laravel::Result<Repository> {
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

fn at() -> Timestamp {
    Timestamp::from_second(1_700_000_000).unwrap()
}

fn issue(gh: &FakeGh, number: u64) {
    gh.set_issue(
        REPO,
        IssueDetail {
            number,
            title: "Export orders as CSV".into(),
            body: "Owners want to download their orders as a CSV file.".into(),
            state: "OPEN".into(),
            labels: vec!["feature".into()],
            url: format!("https://github.com/{REPO}/issues/{number}"),
            comments: vec![],
            updated_at: at(),
        },
    );
}

fn answer(value: serde_json::Value) -> Result<CliRun, String> {
    Ok(CliRun::ok(result_json(&value.to_string(), 0.4)))
}

fn questions() -> Result<CliRun, String> {
    answer(json!({
        "questions": [{
            "question": "Should the CSV include cancelled orders?",
            "suggested": ["Yes, all orders", "No, only paid ones"],
            "recommended": "No, only paid ones",
            "reason": "It changes the query.",
        }]
    }))
}

fn plan() -> Result<CliRun, String> {
    answer(json!({ "plan": plan_json() }))
}

fn plan_json() -> serde_json::Value {
    json!({
            "summary": "Add a CSV export to the orders page.",
            "tasks": [
                {
                    "title": "Build the CSV writer",
                    "what": "A writer that turns orders into CSV rows.",
                    "why": "The export needs it.",
                    "how": "Add src/orders/csv.rs with a writer and tests.",
                    "scope": ["src/orders/"],
                },
                {
                    "title": "Add the export button",
                    "what": "A button on the orders page.",
                    "why": "Owners start the export there.",
                    "how": "Wire the button to the writer.",
                    "scope": ["src/pages/"],
                    "depends_on": [1],
                }
            ]
    })
}

fn lead_approves() -> Result<CliRun, String> {
    answer(json!({ "approved": true, "notes": [] }))
}

async fn only_campaign() -> laravel::Result<Campaign> {
    let mut all = Campaign::query().get().await?;
    assert_eq!(all.len(), 1);
    Ok(all.remove(0))
}

async fn open_card(campaign_id: u64, kind: CardKind) -> laravel::Result<CampaignCard> {
    Ok(CampaignCard::query()
        .filter(CampaignCard::campaign_id.eq(campaign_id))
        .filter(CampaignCard::kind.eq(kind))
        .filter(CampaignCard::status.eq(CardStatus::Open))
        .first()
        .await?
        .expect("an open card"))
}

fn umbrella(number: u64) -> PullRequest {
    PullRequest {
        number,
        title: "Export orders as CSV".into(),
        body: String::new(),
        author: Some("octo-example".into()),
        head_ref: "anaya/12-export-orders-as-csv".into(),
        head_sha: "f".repeat(40),
        base_ref: "main".into(),
        state: "OPEN".into(),
        draft: false,
        url: format!("https://github.com/{REPO}/pull/{number}"),
        additions: 10,
        deletions: 0,
        changed_files: 2,
        created_at: at(),
        updated_at: at(),
        merged_at: None,
    }
}

#[laravel::test]
async fn the_screens_need_a_sign_in(app: Application) -> laravel::Result<()> {
    app.get("/missions").await.assert_redirect_to("/login");
    app.post("/missions").await.assert_redirect_to("/login");
    app.get("/missions/1").await.assert_redirect_to("/login");
    app.post("/mission-cards/1").await.assert_redirect_to("/login");
    app.get("/inbox").await.assert_redirect_to("/login");
    app.get("/settings/missions").await.assert_redirect_to("/login");
    Ok(())
}

#[laravel::test]
async fn a_launch_needs_a_listed_open_issue(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let f = fakes(&app);
    let post = |url: &str| {
        app.post("/missions")
            .acting_as(&user)
            .with_session(passed_session())
            .form([("url", url.to_owned())])
    };
    post("").await.assert_invalid(&["url"]);
    post("https://example.com/nope").await.assert_invalid(&["url"]);
    post(ISSUE).await.assert_invalid(&["url"]);
    repository().await?;
    post(ISSUE).await.assert_invalid(&["url"]);
    assert_eq!(Campaign::query().count().await?, 0, "an unreadable issue makes nothing");
    issue(&f.gh, 12);
    f.cli.then(questions());
    post(ISSUE).await.assert_redirect();
    post(ISSUE).await.assert_invalid(&["url"]);
    assert_eq!(Campaign::query().count().await?, 1, "one open campaign per issue");
    Ok(())
}

#[laravel::test]
async fn a_campaign_plans_with_the_owner_builds_and_delivers(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let f = fakes(&app);
    repository().await?;
    issue(&f.gh, 12);

    // The PM asks a question first.
    f.cli.then(questions());
    app.post("/missions")
        .acting_as(&user)
        .with_session(passed_session())
        .form([("url", ISSUE.to_owned())])
        .await
        .assert_redirect();
    let campaign = only_campaign().await?;
    assert_eq!(campaign.status, CampaignStatus::Interviewing);
    assert_eq!(campaign.feature_branch, "anaya/12-export-orders-as-csv");
    let question = open_card(campaign.id, CardKind::Question).await?;
    assert!(question.blocking);
    assert_eq!(question.recommended.as_deref(), Some("No, only paid ones"));
    assert_eq!(cards::open_count().await?, 1);

    // The Inbox shows the question, and the Overview points at it.
    app.get("/inbox")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Inbox/Index")
        .has_count("items", 1)
        .equals("items.0.group", "questions")
        .equals("items.0.cardId", question.id);
    app.get("/")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .equals("needs.0.id", "missions");

    // An answer in words needs words.
    app.post(format!("/mission-cards/{}", question.id))
        .acting_as(&user)
        .with_session(passed_session())
        .form([("option", "answer".to_owned()), ("text", " ".to_owned())])
        .await
        .assert_invalid(&["text"]);

    // Answering the question lets the PM plan; the lead approves the plan.
    f.cli.then(plan());
    f.cli.then(lead_approves());
    app.post(format!("/mission-cards/{}", question.id))
        .acting_as(&user)
        .with_session(passed_session())
        .form([("option", "s1".to_owned())])
        .await
        .assert_redirect();
    let campaign = Campaign::find(campaign.id).await?.unwrap();
    assert_eq!(campaign.status, CampaignStatus::AwaitingPlanApproval);
    let tasks = app::campaigns::tasks(campaign.id).await?;
    assert_eq!(tasks.len(), 2);
    assert_eq!(tasks[1].depends_on.0, vec![1]);
    let approval = open_card(campaign.id, CardKind::PlanApproval).await?;
    assert!(approval.pinned);
    assert_eq!(f.cli.calls().len(), 3, "interview, plan and lead review");

    app.get(format!("/missions/{}", campaign.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Missions/Show")
        .equals("campaign.status", "awaiting_plan_approval")
        .has_count("tasks", 2)
        .equals("plan.summary", "Add a CSV export to the orders page.");

    // Approving from WhatsApp builds both tasks, merges them and opens the umbrella pull request.
    let reply = handler("campaign")
        .unwrap()
        .handle(&approval.id.to_string(), "proceed")
        .await?;
    assert!(!reply.is_empty());
    assert!(
        f.gh.branches()
            .contains(&(REPO.to_owned(), "anaya/12-export-orders-as-csv".to_owned()))
    );
    let jobs = f.lane.jobs();
    assert_eq!(jobs.len(), 2, "one lane run per task");
    assert_eq!(jobs[0].number, 1, "dependencies go first");
    let tasks = app::campaigns::tasks(campaign.id).await?;
    assert!(tasks.iter().all(|task| task.status == CampaignTaskStatus::Merged));
    let opened = f.gh.opened();
    assert_eq!(opened.len(), 3, "two engineer pull requests and the umbrella");
    assert_eq!(opened[2].1.head, "anaya/12-export-orders-as-csv");
    assert_eq!(opened[2].1.base, "main");

    // The branch review finished (it couldn't read the fake pull), so the pull request waits for the owner.
    tick::minute().await?;
    let campaign = Campaign::find(campaign.id).await?.unwrap();
    assert_eq!(campaign.status, CampaignStatus::ReadyForReview);
    let number = campaign.umbrella_pr_number.unwrap() as u64;
    assert!(campaign.review_id.is_some());
    open_card(campaign.id, CardKind::PrReady).await?;

    // Reviewer feedback: one comment asks a question, which the PM answers on the pull request.
    f.gh.add_pull_request(REPO, umbrella(number));
    f.gh.set_feedback(
        REPO,
        number,
        vec![PullFeedback {
            source: "comment".into(),
            id: "c1".into(),
            thread_id: None,
            author: Some("reviewer-example".into()),
            body: "Why a new module rather than the existing exporter?".into(),
            path: None,
            line: None,
            url: None,
        }],
    );
    let id = CampaignFeedback::query().count().await?;
    assert_eq!(id, 0);
    f.cli.then(answer(json!({ "items": [] })));
    app.post(format!("/missions/{}/sweep", campaign.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect()
        .assert_session_has("status", "Reading reviewer feedback now.");
    let stored = CampaignFeedback::query().get().await?;
    assert_eq!(stored.len(), 1);
    let item = &stored[0];
    // The triage answer above sorted nothing, so the comment is stored and waits.
    assert!(matches!(
        item.status,
        FeedbackStatus::New | FeedbackStatus::Skipped | FeedbackStatus::Answered
    ));

    // The owner merges the pull request on GitHub: the campaign completes and closes the issue.
    let mut merged = umbrella(number);
    merged.merged_at = Some(at());
    merged.state = "MERGED".into();
    f.gh.update_pull_request(REPO, merged);
    app::campaigns::feedback::collect(campaign.id, false).await?;
    let campaign = Campaign::find(campaign.id).await?.unwrap();
    assert_eq!(campaign.status, CampaignStatus::Completed);
    assert!(campaign.finished_at.is_some());
    assert_eq!(cards::open_count().await?, 0, "a finished campaign leaves nothing open");
    assert!(
        f.gh.written()
            .iter()
            .any(|written| written.call == "close_issue" && written.number == Some(12))
    );
    Ok(())
}

#[laravel::test]
async fn a_proposal_waits_until_engaged_or_dismissed(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let f = fakes(&app);
    repository().await?;
    issue(&f.gh, 12);
    let proposal = actions::launch(actions::Launch {
        url: ISSUE,
        base_branch: None,
        user_id: Some(user.id),
        source: CampaignSource::IssueWatch,
        engage: false,
    })
    .await?
    .unwrap();
    assert_eq!(proposal.status, CampaignStatus::AwaitingApproval);
    assert!(f.cli.calls().is_empty(), "nothing is spent on a proposal");
    let card = open_card(proposal.id, CardKind::Proposal).await?;

    app.get("/missions")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Missions/Index")
        .has_count("proposals", 1)
        .has_count("campaigns", 0);

    app.post(format!("/missions/{}/dismiss", proposal.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect()
        .assert_session_has("status", format!("Dismissed {}.", proposal.label()));
    let proposal = Campaign::find(proposal.id).await?.unwrap();
    assert_eq!(proposal.status, CampaignStatus::Aborted);
    assert_eq!(
        CampaignCard::find(card.id).await?.unwrap().status,
        CardStatus::Withdrawn
    );

    // A second press finds it moved on.
    app.post(format!("/missions/{}/engage", proposal.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect()
        .assert_session_has("error", app::campaigns::MOVED_ON);
    app.post(format!("/missions/{}/nonsense", proposal.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_status(404);
    Ok(())
}

#[laravel::test]
async fn a_lane_question_holds_the_task_until_the_owner_answers(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let f = fakes(&app);
    repository().await?;
    issue(&f.gh, 12);
    f.cli.then(answer(json!({ "plan": plan_json() })));
    f.cli.then(lead_approves());
    let campaign = actions::launch(actions::Launch {
        url: ISSUE,
        base_branch: None,
        user_id: Some(user.id),
        source: CampaignSource::Owner,
        engage: true,
    })
    .await?
    .unwrap();
    let campaign = Campaign::find(campaign.id).await?.unwrap();
    assert_eq!(campaign.status, CampaignStatus::AwaitingPlanApproval);

    f.lane.then(LaneOutcome::Question {
        text: "Which date format should the CSV use?".into(),
        cost_usd: 0.2,
    });
    app.post(format!("/missions/{}/proceed", campaign.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect();
    let first = CampaignTask::query()
        .filter(CampaignTask::campaign_id.eq(campaign.id))
        .filter(CampaignTask::number.eq(1))
        .first()
        .await?
        .unwrap();
    assert!(matches!(
        first.status,
        CampaignTaskStatus::Blocked | CampaignTaskStatus::Held
    ));
    let card = open_card(campaign.id, CardKind::Question).await?;
    assert_eq!(card.task_id, Some(first.id));

    app.get(format!("/missions/{}/tasks/1", campaign.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Missions/Task")
        .equals("task.number", 1)
        .has_count("cards", 1);

    let words = "ISO dates, like 2026-12-01.";
    app.post(format!("/mission-cards/{}", card.id))
        .acting_as(&user)
        .with_session(passed_session())
        .form([("option", "answer".to_owned()), ("text", words.to_owned())])
        .await
        .assert_redirect();
    let jobs = f.lane.jobs();
    assert!(jobs.len() >= 2, "the task runs again with the answer");
    assert!(jobs[1].annotations.iter().any(|note| note.text.contains("ISO dates")));
    Ok(())
}

#[laravel::test]
async fn a_waiting_lane_gives_the_task_back_without_spending_a_run(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let f = fakes(&app);
    repository().await?;
    issue(&f.gh, 12);
    f.cli.then(answer(json!({ "plan": plan_json() })));
    f.cli.then(lead_approves());
    let campaign = actions::launch(actions::Launch {
        url: ISSUE,
        base_branch: None,
        user_id: Some(user.id),
        source: CampaignSource::Owner,
        engage: true,
    })
    .await?
    .unwrap();

    f.lane.then(LaneOutcome::Wait {
        why: "The mission's build environment is being made.".into(),
    });
    app.post(format!("/missions/{}/proceed", campaign.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect();
    let first = CampaignTask::query()
        .filter(CampaignTask::campaign_id.eq(campaign.id))
        .filter(CampaignTask::number.eq(1))
        .first()
        .await?
        .unwrap();
    assert_eq!(first.status, CampaignTaskStatus::Queued);
    assert_eq!(first.attempts, 0, "a wait spends no run");
    assert_eq!(f.lane.jobs().len(), 1);

    // The minute tick hands it out again; the fake lane now finishes it.
    tick::minute().await?;
    let jobs = f.lane.jobs();
    assert!(jobs.len() >= 2);
    assert_eq!((jobs[1].number, jobs[1].attempt), (1, 1));
    Ok(())
}

#[laravel::test]
async fn the_settings_page_reads_the_campaign_section(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    app.get("/settings/missions")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Settings/Missions")
        .equals("settings.issue_watch", true)
        .equals("settings.max_lanes", 4);
    app.put("/settings/missions")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "max_lanes": 99 }))
        .await
        .assert_invalid(&["max_lanes"]);
    app.put("/settings/missions")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "max_lanes": 2 }))
        .await
        .assert_redirect();
    assert_eq!(app::settings::get_int(app::campaigns::MAX_LANES).await?, 2);
    Ok(())
}
