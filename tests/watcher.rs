mod support;

use std::sync::Arc;

use app::claude::cli::{Cli, FakeCli};
use app::github::fake::FakeGh;
use app::github::{Gh, GhError, PullRequest};
use app::models::{RepoSource, Repository, Review, ReviewSource, ReviewStatus, WatcherRun};
use app::watcher;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::json;
use support::*;

const REPO: &str = "example-org/example-app";
const OTHER: &str = "example-org/example-docs";

fn fakes(app: &Application) -> (Arc<FakeGh>, Arc<FakeCli>) {
    let gh = Arc::new(FakeGh::new());
    app.swap_as(Arc::clone(&gh) as Arc<dyn Gh>);
    let cli = Arc::new(FakeCli::new());
    app.swap_as(Arc::clone(&cli) as Arc<dyn Cli>);
    (gh, cli)
}

fn pull(repo: &str, number: u64, head: &str) -> PullRequest {
    let at = Timestamp::now() - 1.hours();
    PullRequest {
        number,
        title: format!("Change number {number}"),
        body: String::new(),
        author: Some("octo-example".into()),
        head_ref: format!("change-{number}"),
        head_sha: head.into(),
        base_ref: "main".into(),
        state: "OPEN".into(),
        draft: false,
        url: format!("https://github.com/{repo}/pull/{number}"),
        additions: 1,
        deletions: 0,
        changed_files: 1,
        created_at: at,
        updated_at: at,
        merged_at: None,
    }
}

async fn repository(full_name: &str, auto_review: bool) -> laravel::Result<Repository> {
    let (owner, name) = full_name.split_once('/').unwrap();
    create!(Repository {
        owner: owner,
        name: name,
        default_branch: "main",
        archived: false,
        disabled: false,
        can_push: true,
        enabled: true,
        auto_review: auto_review,
        source: RepoSource::Github,
    })
    .await
}

async fn set(key: &str, value: serde_json::Value) -> laravel::Result<()> {
    app::settings::put(key, &value, None).await
}

async fn reviews_of(number: i32) -> laravel::Result<Vec<Review>> {
    let mut list = Review::query().filter(Review::number.eq(number)).get().await?;
    list.sort_by_key(|review| review.id);
    Ok(list)
}

#[laravel::test]
async fn the_check_needs_a_sign_in(app: Application) -> laravel::Result<()> {
    app.post("/settings/reviews/check").await.assert_redirect_to("/login");
    Ok(())
}

#[laravel::test]
async fn new_pull_requests_of_watched_repositories_wait_at_the_gate(app: Application) -> laravel::Result<()> {
    let owner = enrolled_operator().await?;
    let (gh, cli) = fakes(&app);
    repository(REPO, true).await?;
    repository(OTHER, false).await?;
    gh.add_pull_request(REPO, pull(REPO, 12, "aaa111"));
    let mut draft = pull(REPO, 13, "bbb222");
    draft.draft = true;
    gh.add_pull_request(REPO, draft);
    let mut old = pull(REPO, 14, "ccc333");
    old.created_at = Timestamp::now() - (5 * 24).hours();
    gh.add_pull_request(REPO, old);
    gh.add_pull_request(OTHER, pull(OTHER, 3, "ddd444"));

    let run = watcher::tick(&*gh).await?;
    assert_eq!(run.repos_scanned, 1, "only repositories set to auto review are read");
    assert_eq!(run.prs_seen, 3);
    assert_eq!(run.started, 1);
    assert_eq!(run.skipped_draft, 1);
    assert_eq!(run.skipped_age, 1);
    assert!(run.finished_at.is_some() && run.note.is_none());

    let all = Review::query().get().await?;
    assert_eq!(all.len(), 1);
    let review = &all[0];
    assert_eq!(review.number, 12);
    assert_eq!(review.source, ReviewSource::Auto);
    assert_eq!(review.status, ReviewStatus::AwaitingApproval, "the gate holds it");
    assert_eq!(review.user_id, Some(owner.id), "the gate's push reaches the owner");
    assert_eq!(review.head_sha.as_deref(), Some("aaa111"));
    assert!(cli.calls().is_empty(), "nothing goes to Claude before approval");

    let again = watcher::tick(&*gh).await?;
    assert_eq!(again.started, 0);
    assert_eq!(again.skipped_seen, 1, "the same head isn't picked twice");
    assert_eq!(Review::query().count().await?, 1);
    Ok(())
}

#[laravel::test]
async fn a_new_push_replaces_the_review_waiting_at_the_gate(app: Application) -> laravel::Result<()> {
    enrolled_operator().await?;
    let (gh, _) = fakes(&app);
    repository(REPO, true).await?;
    gh.add_pull_request(REPO, pull(REPO, 12, "aaa111"));
    watcher::tick(&*gh).await?;

    gh.update_pull_request(REPO, pull(REPO, 12, "bbb222"));
    let held = watcher::tick(&*gh).await?;
    assert_eq!(held.started, 0, "the debounce holds a quick second push");

    set("watcher.debounce_minutes", json!(0)).await?;
    let run = watcher::tick(&*gh).await?;
    assert_eq!(run.started, 1);
    let list = reviews_of(12).await?;
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].status, ReviewStatus::Discarded);
    let note = list[0].timeline.clone().unwrap().0.last().unwrap().note.clone();
    assert_eq!(note.as_deref(), Some("A newer push replaced it."));
    assert_eq!(list[1].status, ReviewStatus::AwaitingApproval);
    assert_eq!(list[1].head_sha.as_deref(), Some("bbb222"));
    Ok(())
}

#[laravel::test]
async fn with_the_gate_off_the_daily_cap_bounds_pickups(app: Application) -> laravel::Result<()> {
    enrolled_operator().await?;
    let (gh, _) = fakes(&app);
    set(app::reviews::GATE, json!(false)).await?;
    set("watcher.daily_cap", json!(1)).await?;
    repository(REPO, true).await?;
    gh.add_pull_request(REPO, pull(REPO, 12, "aaa111"));
    gh.add_pull_request(REPO, pull(REPO, 13, "bbb222"));

    let run = watcher::tick(&*gh).await?;
    assert_eq!(run.started, 1);
    assert_eq!(run.skipped_cap, 1);
    assert_eq!(Review::query().count().await?, 1);
    let review = Review::query().first().await?.unwrap();
    assert_eq!(review.number, 12, "the oldest pull request goes first");
    assert_ne!(review.status, ReviewStatus::AwaitingApproval);
    Ok(())
}

#[laravel::test]
async fn a_repository_github_refuses_is_noted_and_the_rest_go_on(app: Application) -> laravel::Result<()> {
    enrolled_operator().await?;
    let (gh, _) = fakes(&app);
    repository(REPO, true).await?;
    repository(OTHER, true).await?;
    gh.refuse_pull_requests(OTHER, Some(GhError::Failed("HTTP 404: Not Found".into())));
    gh.add_pull_request(REPO, pull(REPO, 12, "aaa111"));

    let run = watcher::tick(&*gh).await?;
    assert_eq!(run.errors, 1);
    assert_eq!(run.repos_scanned, 1);
    assert_eq!(run.started, 1);
    assert_eq!(
        run.note.as_deref(),
        Some("example-org/example-docs: HTTP 404: Not Found")
    );
    Ok(())
}

#[laravel::test]
async fn settings_show_the_watcher_and_check_now_runs_a_look(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let (gh, _) = fakes(&app);
    let watched = repository(REPO, true).await?;
    repository(OTHER, false).await?;
    gh.add_pull_request(REPO, pull(REPO, 12, "aaa111"));

    app.post("/settings/reviews/check")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect()
        .assert_session_has("status", "Looking at the watched repositories now.");
    assert_eq!(WatcherRun::query().count().await?, 1);
    assert_eq!(Review::query().count().await?, 1);

    app.get("/settings/reviews")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Settings/Reviews")
        .equals("settings.approval_gate", true)
        .equals("watcher.enabled", true)
        .equals("watcher.max_age_days", 3)
        .has_count("watched", 1)
        .equals("watched.0.id", watched.id)
        .has_count("runs", 1)
        .equals("runs.0.started", 1);

    app.get("/reviews")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .equals("watching", 1)
        .equals("reviews.0.source", "auto");
    Ok(())
}

#[laravel::test]
async fn a_watcher_turned_off_does_nothing(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let (gh, _) = fakes(&app);
    repository(REPO, true).await?;
    gh.add_pull_request(REPO, pull(REPO, 12, "aaa111"));
    app.put("/settings/watcher")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "enabled": false }))
        .await
        .assert_redirect();

    watcher::scheduled().await?;
    app.post("/settings/reviews/check")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect()
        .assert_session_has("error", "Turn the watcher on first.");
    assert_eq!(WatcherRun::query().count().await?, 0);
    assert!(gh.calls().is_empty());

    app.get("/reviews")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .equals("watching", serde_json::Value::Null);
    Ok(())
}

#[laravel::test]
async fn the_seeder_adds_looks_and_an_automatic_review(_app: Application) -> laravel::Result<()> {
    app::seeders::reviews().await?;
    assert_eq!(WatcherRun::query().count().await?, 4);
    let auto = Review::query()
        .filter(Review::source.eq(ReviewSource::Auto))
        .get()
        .await?;
    assert!(!auto.is_empty());
    assert!(
        auto.iter()
            .all(|review| review.status == ReviewStatus::AwaitingApproval)
    );
    Ok(())
}
