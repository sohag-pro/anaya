mod support;

use std::sync::Arc;

use app::claude::cli::{Cli, CliCall, CliRun, FakeCli, result_json};
use app::github::fake::FakeGh;
use app::github::{Gh, GhError, PullFile, PullRequest};
use app::models::{
    AgentKind, Review, ReviewFinding, ReviewRun, ReviewRunStatus, ReviewSource, ReviewStatus, Specialist,
};
use app::reviews::{self, Started};
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use support::*;

const REPO: &str = "example-org/example-app";
const URL: &str = "https://github.com/example-org/example-app/pull/12";

const DIFF: &str = "diff --git a/src/search.rs b/src/search.rs\n\
--- a/src/search.rs\n\
+++ b/src/search.rs\n\
@@ -1,3 +1,5 @@\n \
fn search(q: &str) {\n\
+    let sql = format!(\"SELECT * FROM notes WHERE body LIKE '%{q}%'\");\n\
+    run(&sql);\n \
}\n \
\n";

fn fakes(app: &Application) -> (Arc<FakeGh>, Arc<FakeCli>) {
    let gh = Arc::new(FakeGh::new());
    app.swap_as(Arc::clone(&gh) as Arc<dyn Gh>);
    let cli = Arc::new(FakeCli::new());
    app.swap_as(Arc::clone(&cli) as Arc<dyn Cli>);
    (gh, cli)
}

fn pull(number: u64) -> PullRequest {
    let at = Timestamp::from_second(1_700_000_000).unwrap();
    PullRequest {
        number,
        title: "Add note search".into(),
        body: "Adds a search box for notes.".into(),
        author: Some("octo-example".into()),
        head_ref: "search".into(),
        head_sha: "abc123def456".into(),
        base_ref: "main".into(),
        state: "OPEN".into(),
        draft: false,
        url: format!("https://github.com/{REPO}/pull/{number}"),
        additions: 2,
        deletions: 0,
        changed_files: 1,
        created_at: at,
        updated_at: at,
        merged_at: None,
    }
}

fn with_pull(gh: &FakeGh, number: u64, diff: &str) {
    gh.add_pull_request(REPO, pull(number));
    gh.set_diff(REPO, number, diff);
    gh.set_files(
        REPO,
        number,
        vec![PullFile {
            filename: "src/search.rs".into(),
            status: "modified".into(),
            additions: 2,
            deletions: 0,
            patch: None,
        }],
    );
}

fn answer(text: &str) -> Result<CliRun, String> {
    Ok(CliRun::ok(result_json(text, 0.25)))
}

fn triage(picks: &[&str]) -> Result<CliRun, String> {
    answer(
        &json!({
            "summary": "Adds a search box backed by a SQL query.",
            "selected": picks,
            "reasons": { "testing": "New behaviour in src/search.rs." },
            "confidence": "high",
        })
        .to_string(),
    )
}

fn found(list: Value) -> Result<CliRun, String> {
    answer(&json!({ "findings": list }).to_string())
}

fn sql_injection(severity: &str) -> Value {
    json!({
        "severity": severity,
        "file": "src/search.rs",
        "line_start": 2,
        "line_end": 2,
        "title": "SQL injection in  search",
        "message": "The query is built from user input. Bind it. cc @octo-example",
        "confidence": "high",
    })
}

fn prompt(call: &CliCall) -> &str {
    &call.args[1]
}

fn model(call: &CliCall) -> &str {
    let at = call.args.iter().position(|arg| arg == "--model").unwrap();
    &call.args[at + 1]
}

async fn runs(review_id: u64) -> laravel::Result<Vec<ReviewRun>> {
    let mut runs = ReviewRun::query()
        .filter(ReviewRun::review_id.eq(review_id))
        .get()
        .await?;
    runs.sort_by_key(|run| run.id);
    Ok(runs)
}

async fn only_review() -> laravel::Result<Review> {
    let mut all = Review::query().get().await?;
    assert_eq!(all.len(), 1);
    Ok(all.remove(0))
}

async fn findings(review_id: u64) -> laravel::Result<Vec<ReviewFinding>> {
    let mut list = ReviewFinding::query()
        .filter(ReviewFinding::review_id.eq(review_id))
        .get()
        .await?;
    list.sort_by_key(|finding| finding.id);
    Ok(list)
}

#[laravel::test]
async fn the_screens_need_a_sign_in(app: Application) -> laravel::Result<()> {
    app.get("/reviews").await.assert_redirect_to("/login");
    app.post("/reviews").await.assert_redirect_to("/login");
    app.get("/reviews/prompts").await.assert_redirect_to("/login");
    Ok(())
}

#[laravel::test]
async fn a_review_runs_the_picked_specialists_merges_and_posts_once(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let (gh, cli) = fakes(&app);
    with_pull(&gh, 12, DIFF);
    cli.then(triage(&["testing", "not_a_specialist"]));
    // Security runs whatever triage says. Both name the same problem in different spacing.
    cli.then(found(json!([sql_injection("critical")])));
    cli.then(found(json!([
        sql_injection("high"),
        { "severity": "low", "file": "src/search.rs", "line_start": 1, "title": "No test for search", "message": "Add one." },
    ])));
    cli.then(answer(
        "The search builds SQL from input. Bind the query before merging.",
    ));

    let response = app
        .post("/reviews")
        .acting_as(&user)
        .with_session(passed_session())
        .form([("url", URL.to_owned())])
        .await;
    let review = only_review().await?;
    response.assert_redirect_to(format!("/reviews/{}", review.id));

    assert_eq!(review.status, ReviewStatus::Ready);
    assert_eq!(review.title, "Add note search");
    assert_eq!(review.head_sha.as_deref(), Some("abc123def456"));
    assert_eq!(
        review.summary.as_deref(),
        Some("The search builds SQL from input. Bind the query before merging.")
    );
    let triage = review.triage.clone().unwrap().0;
    assert_eq!(
        triage.selected,
        vec!["security", "testing"],
        "unknown picks are dropped, security is added"
    );
    assert!(!triage.fallback);

    let calls = cli.calls();
    assert_eq!(calls.len(), 4);
    // Triage, then security on opus, then tests on sonnet, then the summary.
    assert!(prompt(&calls[0]).contains("## Specialists you may pick"));
    assert!(prompt(&calls[1]).contains("You are the Security specialist"));
    assert_eq!(model(&calls[1]), "claude-opus-5-6");
    assert_eq!(model(&calls[2]), "claude-sonnet-5-6");
    let input = calls[1].input.as_deref().unwrap();
    assert!(input.contains("<<<UNTRUSTED_PR_CONTEXT>>>") && input.contains("LIKE '%{q}%'"));
    assert!(prompt(&calls[3]).contains("SQL injection in search"));

    let list = findings(review.id).await?;
    assert_eq!(list.len(), 2, "the two SQL injection findings merge");
    let sql = &list[0];
    assert_eq!(sql.severity, app::reviews::findings::Severity::Critical);
    assert_eq!(sql.specialists.0, vec!["security", "testing"]);
    assert!(sql.nogo, "criticals start as change requests");
    assert!(sql.message.contains("@\u{200B}octo-example"), "mentions can't ping");

    let all = runs(review.id).await?;
    let kinds: Vec<AgentKind> = all.iter().map(|run| run.kind).collect();
    assert_eq!(
        kinds,
        vec![
            AgentKind::Triage,
            AgentKind::Specialist,
            AgentKind::Specialist,
            AgentKind::Summary
        ]
    );
    assert!(all.iter().all(|run| run.status == ReviewRunStatus::Succeeded));
    assert!(all.iter().all(|run| run.input_tokens == 10 && run.output_tokens == 4));
    let cost: f64 = all.iter().map(|run| run.cost_usd).sum();
    assert!((cost - 1.0).abs() < 1e-9);
    assert!(all[1].prompt_version_id.is_some());
    assert_eq!(reviews::badge().await?, 1);

    app.get(format!("/reviews/{}", review.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Reviews/Show")
        .equals("review.status", "ready")
        .has_count("findings", 2)
        .has_count("runs", 4)
        .equals("runs.1.name", "Security")
        .equals("preview.event", "REQUEST_CHANGES")
        .equals("preview.inline", 1);

    let post = || {
        app.post(format!("/reviews/{}/post", review.id))
            .acting_as(&user)
            .with_session(passed_session())
    };
    post()
        .await
        .assert_redirect()
        .assert_session_has("status", "Posting to GitHub.");
    let written = gh.written();
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].call, "review");
    let payload: Value = serde_json::from_str(&written[0].body).unwrap();
    assert_eq!(payload["event"], "REQUEST_CHANGES");
    assert_eq!(payload["commit_id"], "abc123def456");
    assert_eq!(payload["comments"][0]["path"], "src/search.rs");
    assert_eq!(payload["comments"][0]["line"], 2);
    assert!(
        payload["body"]
            .as_str()
            .unwrap()
            .contains("Bind the query before merging.")
    );
    assert!(payload["body"].as_str().unwrap().contains("Minor findings (1)"));

    let posted = Review::find(review.id).await?.unwrap();
    assert_eq!(posted.status, ReviewStatus::Posted);
    assert_eq!(posted.posted_review_id, Some(1));
    assert!(posted.posted_url.unwrap().ends_with("#pullrequestreview-1"));

    post().await.assert_redirect().assert_session_has(
        "error",
        "The review has moved on, so that no longer applies. Reload the page.",
    );
    assert_eq!(gh.written().len(), 1, "a review posts once");

    // Starting the same pull request again makes a new review now the last one is posted.
    assert!(matches!(
        reviews::start(URL, Some(user.id), true, ReviewSource::Manual).await?,
        Ok(Started::Created(_))
    ));
    Ok(())
}

#[laravel::test]
async fn the_gate_holds_a_review_until_the_owner_approves(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let (gh, cli) = fakes(&app);
    with_pull(&gh, 12, DIFF);

    app.post("/reviews")
        .acting_as(&user)
        .with_session(passed_session())
        .form([("url", URL.to_owned()), ("approve", "false".to_owned())])
        .await
        .assert_redirect()
        .assert_session_has("status", "example-org/example-app#12 waits for your approval.");
    let review = only_review().await?;
    assert_eq!(review.status, ReviewStatus::AwaitingApproval);
    assert!(cli.calls().is_empty(), "nothing is spent before the approval");

    app.get("/")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .equals("needs.0.id", "reviews");

    // A second start of the same pull request opens the waiting one.
    app.post("/reviews")
        .acting_as(&user)
        .with_session(passed_session())
        .form([("url", format!("{URL}/"))])
        .await
        .assert_redirect_to(format!("/reviews/{}", review.id));
    assert_eq!(Review::query().count().await?, 1);

    cli.then(triage(&[]));
    cli.then(found(json!([])));
    app.post(format!("/reviews/{}/approve", review.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect();
    let review = Review::find(review.id).await?.unwrap();
    assert_eq!(review.status, ReviewStatus::Ready);
    assert!(review.approved_at.is_some());
    // No findings: the summary agent isn't needed to say so, but it still runs.
    assert_eq!(cli.calls().len(), 3);
    Ok(())
}

#[laravel::test]
async fn with_the_gate_off_a_review_starts_on_its_own(app: Application) -> laravel::Result<()> {
    let (gh, cli) = fakes(&app);
    with_pull(&gh, 12, DIFF);
    app::settings::put(reviews::GATE, &json!(false), None).await?;
    cli.then(triage(&[]));
    cli.then(found(json!([])));
    let Ok(Started::Created(review)) = reviews::start(URL, None, false, ReviewSource::Auto).await? else {
        panic!("not started");
    };
    assert_eq!(Review::find(review.id).await?.unwrap().status, ReviewStatus::Ready);
    Ok(())
}

#[laravel::test]
async fn bad_links_and_turned_off_repositories_are_refused(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    fakes(&app);
    app.post("/reviews")
        .acting_as(&user)
        .with_session(passed_session())
        .form([("url", "https://github.com/example-org/example-app/issues/3".to_owned())])
        .await
        .assert_invalid(&["url"]);
    laravel::model::create!(app::models::Repository {
        owner: "example-org",
        name: "example-app",
        default_branch: "main",
        archived: false,
        disabled: false,
        can_push: true,
        enabled: false,
        auto_review: false,
        source: app::models::RepoSource::Github,
    })
    .await?;
    app.post("/reviews")
        .acting_as(&user)
        .with_session(passed_session())
        .form([("url", URL.to_owned())])
        .await
        .assert_invalid(&["url"]);
    assert_eq!(Review::query().count().await?, 0);
    Ok(())
}

fn big_diff(files: &[&str], size: usize) -> String {
    files
        .iter()
        .map(|path| {
            format!(
                "diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n@@ -1 +1,2 @@\n line\n+{}\n",
                "x".repeat(size)
            )
        })
        .collect()
}

fn sharded() -> Application {
    app::testing::configure()
        .with_env("REVIEW_SHARD_BUDGET_CHARS", "20000")
        .with_env("REVIEW_MAX_SHARDS", "2")
        .create()
}

#[laravel::test(app = sharded)]
async fn a_big_diff_is_sharded_except_for_whole_pr_specialists(app: Application) -> laravel::Result<()> {
    let (gh, cli) = fakes(&app);
    let diff = big_diff(&["a/one.rs", "b/two.rs", "c/three.rs"], 9_000);
    gh.add_pull_request(REPO, pull(12));
    gh.set_diff(REPO, 12, &diff);

    let flagged = |file: &str| {
        found(
            json!([{ "severity": "medium", "file": file, "line_start": 2, "title": "Long line", "message": "Wrap it." },
                     { "severity": "medium", "file": "a/one.rs", "line_start": 2, "title": "Long line", "message": "Wrap it." }]),
        )
    };
    cli.then(triage(&["api_contract"]));
    cli.then(flagged("a/one.rs"));
    cli.then(flagged("b/two.rs"));
    cli.then(found(json!([])));
    cli.then(answer("Summary."));
    let Ok(Started::Created(review)) = reviews::start(URL, None, true, ReviewSource::Manual).await? else {
        panic!("not started");
    };
    let review = Review::find(review.id).await?.unwrap();
    assert_eq!(review.status, ReviewStatus::Ready);

    let calls = cli.calls();
    assert_eq!(calls.len(), 5);
    let shard_one = calls[1].input.as_deref().unwrap();
    assert!(shard_one.contains("Shard 1 of 2") && shard_one.contains("a/one.rs") && !shard_one.contains("b/two.rs"));
    assert!(calls[2].input.as_deref().unwrap().contains("Shard 2 of 2"));
    let whole = calls[3].input.as_deref().unwrap();
    assert!(
        !whole.contains("Shard") && whole.contains("c/three.rs"),
        "api contracts read the whole pull request"
    );

    let all = runs(review.id).await?;
    let security = all.iter().find(|run| run.specialist == "security").unwrap();
    assert_eq!(
        (security.shard_count, security.shards_done, security.shards_failed),
        (2, 2, 0)
    );
    assert_eq!(security.status, ReviewRunStatus::Succeeded);
    assert_eq!(security.input_tokens, 20, "both shards are charged");
    let api = all.iter().find(|run| run.specialist == "api_contract").unwrap();
    assert_eq!(api.shard_count, 1);

    let list = findings(review.id).await?;
    let titles: Vec<&str> = list.iter().map(|finding| finding.title.as_str()).collect();
    assert_eq!(list.len(), 3, "{titles:?}");
    let overflow = list
        .iter()
        .find(|finding| finding.file == "(context overflow)")
        .unwrap();
    assert_eq!(overflow.title, "1 file was not reviewed");
    assert!(overflow.message.contains("`c/three.rs`"));
    assert_eq!(list.iter().filter(|finding| finding.file == "a/one.rs").count(), 1);
    Ok(())
}

#[laravel::test]
async fn failed_specialists_can_run_again(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let (gh, cli) = fakes(&app);
    with_pull(&gh, 12, DIFF);
    cli.then(triage(&["testing"]));
    cli.then(found(json!([sql_injection("high")])));
    // Tests fails twice, which uses up its tries.
    cli.then(Ok(CliRun::failed("", "boom")));
    cli.then(Ok(CliRun::failed("", "boom")));
    cli.then(answer("Summary."));
    let Ok(Started::Created(review)) = reviews::start(URL, Some(user.id), true, ReviewSource::Manual).await? else {
        panic!("not started");
    };
    let review = Review::find(review.id).await?.unwrap();
    assert_eq!(review.status, ReviewStatus::Ready);
    let testing = runs(review.id)
        .await?
        .into_iter()
        .find(|run| run.specialist == "testing")
        .unwrap();
    assert_eq!(testing.status, ReviewRunStatus::Failed);
    assert_eq!(testing.attempts, 2);

    cli.then(found(json!([])));
    cli.then(answer("Summary again."));
    app.post(format!("/reviews/{}/runs/{}/retry", review.id, testing.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect()
        .assert_session_has("status", "Running it again.");
    let review = Review::find(review.id).await?.unwrap();
    assert_eq!(review.status, ReviewStatus::Ready);
    assert_eq!(review.summary.as_deref(), Some("Summary again."));
    let testing = ReviewRun::find(testing.id).await?.unwrap();
    assert_eq!(testing.status, ReviewRunStatus::Succeeded);
    Ok(())
}

#[laravel::test]
async fn when_every_specialist_fails_the_review_fails(app: Application) -> laravel::Result<()> {
    let (gh, cli) = fakes(&app);
    with_pull(&gh, 12, DIFF);
    cli.then(triage(&[]));
    cli.then(answer("not json"));
    cli.then(answer("still not json"));
    let Ok(Started::Created(review)) = reviews::start(URL, None, true, ReviewSource::Manual).await? else {
        panic!("not started");
    };
    let review = Review::find(review.id).await?.unwrap();
    assert_eq!(review.status, ReviewStatus::Failed);
    assert!(review.error.unwrap().contains("Every specialist failed"));
    let security = runs(review.id)
        .await?
        .into_iter()
        .find(|run| run.specialist == "security")
        .unwrap();
    assert_eq!(
        security.error.as_deref(),
        Some("The answer wasn't the JSON a review needs.")
    );
    assert_eq!(security.attempts, 2, "one more ask for raw JSON");
    assert!(prompt(&cli.calls()[2]).ends_with("Answer with raw JSON only. No prose and no code fences."));
    Ok(())
}

#[laravel::test]
async fn a_plan_limit_holds_the_specialist_until_resume(app: Application) -> laravel::Result<()> {
    let (gh, cli) = fakes(&app);
    with_pull(&gh, 12, DIFF);
    cli.then(triage(&[]));
    cli.then(Ok(CliRun::failed("", "Claude AI usage limit reached|1900000000")));
    let Ok(Started::Created(review)) = reviews::start(URL, None, true, ReviewSource::Manual).await? else {
        panic!("not started");
    };
    let review = Review::find(review.id).await?.unwrap();
    assert_eq!(review.status, ReviewStatus::Reviewing);
    let security = runs(review.id)
        .await?
        .into_iter()
        .find(|run| run.specialist == "security")
        .unwrap();
    assert_eq!(security.status, ReviewRunStatus::Held);

    cli.then(found(json!([])));
    cli.then(answer("Nothing to change."));
    reviews::resume().await?;
    assert_eq!(Review::find(review.id).await?.unwrap().status, ReviewStatus::Ready);
    Ok(())
}

#[laravel::test]
async fn a_refused_review_falls_back_to_a_plain_comment(app: Application) -> laravel::Result<()> {
    let (gh, cli) = fakes(&app);
    with_pull(&gh, 12, DIFF);
    cli.then(triage(&[]));
    cli.then(found(json!([sql_injection("critical")])));
    cli.then(answer("Summary."));
    let Ok(Started::Created(review)) = reviews::start(URL, None, true, ReviewSource::Manual).await? else {
        panic!("not started");
    };
    gh.refuse_reviews(Some(GhError::Failed("HTTP 422: Unprocessable Entity".into())));
    assert!(reviews::post(review.id).await?);
    let written = gh.written();
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].call, "comment");
    assert!(written[0].body.contains("### On specific lines"));
    let posted = Review::find(review.id).await?.unwrap();
    assert_eq!(posted.status, ReviewStatus::Posted);
    assert_eq!(posted.posted_review_id, None);
    assert!(posted.posted_url.unwrap().contains("#issuecomment-"));
    Ok(())
}

#[laravel::test]
async fn the_owner_flips_findings_aborts_and_discards(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let (gh, cli) = fakes(&app);
    with_pull(&gh, 12, DIFF);
    cli.then(triage(&[]));
    cli.then(found(json!([sql_injection("critical")])));
    cli.then(answer("Summary."));
    let Ok(Started::Created(review)) = reviews::start(URL, None, true, ReviewSource::Manual).await? else {
        panic!("not started");
    };
    let finding = findings(review.id).await?.remove(0);
    assert!(finding.nogo);
    app.post(format!("/reviews/{}/findings/{}/flip", review.id, finding.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect();
    let flipped = ReviewFinding::find(finding.id).await?.unwrap();
    assert!(!flipped.nogo && flipped.touched);
    let preview = app::reviews::jobs::preview(&Review::find(review.id).await?.unwrap()).await?;
    assert_eq!(preview.event, app::github::ReviewEvent::Comment);

    // A ready review can't be aborted, but it can be discarded.
    assert!(!reviews::abort(review.id).await?);
    assert!(reviews::discard(review.id).await?);
    assert_eq!(Review::find(review.id).await?.unwrap().status, ReviewStatus::Discarded);

    // A review waiting at the gate can be stopped.
    let Ok(Started::Created(waiting)) = reviews::start(URL, None, false, ReviewSource::Manual).await? else {
        panic!("not started");
    };
    assert!(reviews::abort(waiting.id).await?);
    assert_eq!(Review::find(waiting.id).await?.unwrap().status, ReviewStatus::Aborted);
    Ok(())
}

#[laravel::test]
async fn the_list_shows_reviews_and_the_picker_asks_github(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let (gh, _cli) = fakes(&app);
    with_pull(&gh, 12, DIFF);
    let repo = laravel::model::create!(app::models::Repository {
        owner: "example-org",
        name: "example-app",
        default_branch: "main",
        archived: false,
        disabled: false,
        can_push: true,
        enabled: true,
        auto_review: false,
        source: app::models::RepoSource::Github,
    })
    .await?;
    reviews::start(URL, Some(user.id), false, ReviewSource::Manual)
        .await?
        .unwrap();
    let mut review = only_review().await?;
    assert_eq!(review.repository_id, Some(repo.id));
    update!(review {
        summary: Some("Done.".to_owned())
    })
    .await?;

    app.get("/reviews")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Reviews/Index")
        .has_count("reviews", 1)
        .equals("reviews.0.status", "awaiting_approval")
        .equals("repositories.0.fullName", REPO)
        .equals("gate", true);
    assert!(
        !gh.calls().contains(&"pull_requests".to_owned()),
        "the list never waits on GitHub"
    );

    app.get(format!("/reviews?repo={}", repo.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .missing("pulls")
        .reload_only(&["pulls"])
        .await
        .equals("pulls.items.0.number", 12)
        .equals("pulls.items.0.title", "Add note search");
    Ok(())
}

#[laravel::test]
async fn every_specialist_job_reads_its_row_not_a_file(app: Application) -> laravel::Result<()> {
    // Turning a specialist off keeps it out even when triage picks it.
    let (gh, cli) = fakes(&app);
    with_pull(&gh, 12, DIFF);
    let mut testing = Specialist::query()
        .filter(Specialist::key.eq("testing"))
        .first()
        .await?
        .unwrap();
    app::reviews::prompts::set_enabled(&mut testing, false).await?;
    cli.then(triage(&["testing"]));
    cli.then(found(json!([])));
    cli.then(answer("Summary."));
    let Ok(Started::Created(review)) = reviews::start(URL, None, true, ReviewSource::Manual).await? else {
        panic!("not started");
    };
    let names: Vec<String> = runs(review.id).await?.into_iter().map(|run| run.specialist).collect();
    assert_eq!(names, vec!["_triage", "security", "_summary"]);
    assert!(
        !prompt(&cli.calls()[0]).contains("`testing`"),
        "triage isn't offered a specialist that is off"
    );
    Ok(())
}
