mod support;

use std::sync::Arc;

use app::claude::cli::{Cli, CliRun, FakeCli, result_json};
use app::github::Gh;
use app::github::fake::FakeGh;
use app::models::{
    PromptEvent, PromptSource, PromptVersion, Review, ReviewRun, ReviewSource, ReviewStatus, Specialist,
};
use app::reviews::{self, Started, prompts, roster};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::json;
use support::*;

async fn agent(key: &str) -> laravel::Result<Specialist> {
    Ok(prompts::find(key).await?.expect("seeded"))
}

#[laravel::test]
async fn the_migration_seeds_every_agent_with_an_active_prompt(_app: Application) -> laravel::Result<()> {
    let agents = prompts::all().await?;
    assert_eq!(agents.len(), roster::ROSTER.len());
    assert_eq!(agents[0].key, "_triage");
    for agent in &agents {
        let versions = prompts::versions(agent.id).await?;
        assert_eq!(versions.len(), 1, "{}", agent.key);
        assert!(versions[0].active && versions[0].version == 1);
        assert_eq!(versions[0].source, PromptSource::Shipped);
    }
    let security = agent("security").await?;
    assert!(security.always_run && security.enabled);
    assert_eq!(security.default_model, "opus");
    assert!(!agent("ledger").await?.enabled, "domain packs start off");
    assert!(agent("ledger").await?.whole_pr);
    Ok(())
}

#[laravel::test]
async fn the_screen_saves_activates_and_overrides(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let session = passed_session();

    app.get("/reviews/prompts")
        .acting_as(&user)
        .with_session(session.clone())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Reviews/Prompts")
        .equals("selected", "_triage")
        .has_count("agents", roster::ROSTER.len())
        .has_count("versions", 1);
    app.get("/reviews/prompts/nope")
        .acting_as(&user)
        .with_session(session.clone())
        .await
        .assert_not_found();

    let body = "Review tests like a careful senior engineer. Report only missing coverage that matters.";
    app.post("/reviews/prompts/testing/versions")
        .acting_as(&user)
        .with_session(session.clone())
        .form([("body", body.to_owned()), ("notes", "Shorter".to_owned())])
        .await
        .assert_redirect()
        .assert_session_has("status", "Version 2 saved.");
    let testing = agent("testing").await?;
    let versions = prompts::versions(testing.id).await?;
    assert_eq!(versions[0].version, 2);
    assert!(!versions[0].active, "a saved version waits to be activated");
    assert_eq!(
        prompts::resolve("testing").await?.unwrap().version_id,
        Some(versions[1].id)
    );

    app.post(format!("/reviews/prompts/testing/versions/{}/activate", versions[0].id))
        .acting_as(&user)
        .with_session(session.clone())
        .await
        .assert_redirect()
        .assert_session_has("status", "Version 2 is active.");
    let resolved = prompts::resolve("testing").await?.unwrap();
    assert_eq!(resolved.prompt, body);
    assert_eq!(resolved.version_id, Some(versions[0].id));
    let active = PromptVersion::query()
        .filter(PromptVersion::specialist_id.eq(testing.id))
        .filter(PromptVersion::active.eq(true))
        .count()
        .await?;
    assert_eq!(active, 1, "one active version");

    let put = |key: &str, body: serde_json::Value| {
        app.put(format!("/reviews/prompts/{key}"))
            .acting_as(&user)
            .with_session(session.clone())
            .json(body)
    };
    put("testing", json!({ "model": "haiku" })).await.assert_redirect();
    assert_eq!(agent("testing").await?.model_override.as_deref(), Some("haiku"));
    put("testing", json!({ "model": "gpt" }))
        .await
        .assert_invalid(&["model"]);
    put("testing", json!({ "model": "sonnet" })).await.assert_redirect();
    assert_eq!(
        agent("testing").await?.model_override,
        None,
        "the default clears the override"
    );
    put("testing", json!({ "enabled": false })).await.assert_redirect();
    assert!(!agent("testing").await?.enabled);
    put("security", json!({ "enabled": false }))
        .await
        .assert_redirect()
        .assert_session_has("error", "Security always runs, so it can't be turned off.");
    assert!(agent("security").await?.enabled);

    let events: Vec<String> = PromptEvent::query()
        .filter(PromptEvent::specialist_id.eq(testing.id))
        .get()
        .await?
        .into_iter()
        .map(|event| event.event)
        .collect();
    assert_eq!(events, vec!["created", "activated", "model", "model", "disabled"]);

    app.post("/reviews/prompts/testing/versions")
        .acting_as(&user)
        .with_session(session)
        .form([("body", "Too short".to_owned())])
        .await
        .assert_invalid(&["body"]);
    Ok(())
}

/// The audit's bug: an activated version or a model override must reach the specialists.
#[laravel::test]
async fn a_review_uses_the_active_version_and_the_model_override(app: Application) -> laravel::Result<()> {
    let gh = Arc::new(FakeGh::new());
    app.swap_as(Arc::clone(&gh) as Arc<dyn Gh>);
    let cli = Arc::new(FakeCli::new());
    app.swap_as(Arc::clone(&cli) as Arc<dyn Cli>);
    let at = Timestamp::from_second(1_700_000_000).unwrap();
    gh.add_pull_request(
        "example-org/example-app",
        app::github::PullRequest {
            number: 3,
            title: "Tidy".into(),
            body: String::new(),
            author: None,
            head_ref: "tidy".into(),
            head_sha: "f00d".into(),
            base_ref: "main".into(),
            state: "OPEN".into(),
            draft: false,
            url: "https://github.com/example-org/example-app/pull/3".into(),
            additions: 1,
            deletions: 1,
            changed_files: 1,
            created_at: at,
            updated_at: at,
            merged_at: None,
        },
    );

    let mut security = agent("security").await?;
    let version = prompts::add_version(
        &security,
        "You are a strict security reviewer for example-app. Flag every unsafe query.",
        None,
    )
    .await?;
    prompts::activate(&security, &version).await?;
    prompts::set_model(&mut security, Some("haiku")).await?;
    // Triage off: every enabled specialist runs without a triage call.
    let mut triage = agent("_triage").await?;
    prompts::set_enabled(&mut triage, false).await?;
    for agent in prompts::all().await? {
        if agent.key != "security" && agent.key != "_triage" && agent.key != "_summary" {
            let mut agent = agent;
            prompts::set_enabled(&mut agent, false).await?;
        }
    }
    cli.then(Ok(CliRun::ok(result_json(r#"{"findings": []}"#, 0.1))));
    cli.then(Ok(CliRun::ok(result_json("Nothing to change.", 0.1))));

    let Ok(Started::Created(review)) = reviews::start(
        "https://github.com/example-org/example-app/pull/3",
        None,
        true,
        ReviewSource::Manual,
    )
    .await?
    else {
        panic!("not started");
    };
    assert_eq!(Review::find(review.id).await?.unwrap().status, ReviewStatus::Ready);
    let calls = cli.calls();
    assert_eq!(calls.len(), 2);
    assert!(calls[0].args[1].starts_with("You are a strict security reviewer for example-app."));
    let model = calls[0].args.iter().position(|arg| arg == "--model").unwrap();
    assert_eq!(calls[0].args[model + 1], "claude-haiku-5-5");
    let run = ReviewRun::query()
        .filter(ReviewRun::review_id.eq(review.id))
        .filter(ReviewRun::specialist.eq("security"))
        .first()
        .await?
        .unwrap();
    assert_eq!(run.prompt_version_id, Some(version.id));
    assert_eq!(run.model.as_deref(), Some("haiku"));
    let triage = Review::find(review.id).await?.unwrap().triage.unwrap().0;
    assert!(triage.fallback);
    Ok(())
}
