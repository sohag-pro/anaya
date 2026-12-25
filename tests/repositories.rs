mod support;

use std::path::PathBuf;
use std::sync::Arc;

use app::github::fake::{FakeGh, repo};
use app::github::{Gh, GhError};
use app::models::{CliTrust, IssueComments, RepoLesson, RepoSource, Repository, Visibility};
use app::repositories::{self, lessons};
use laravel::model::{create, update};
use laravel::process;
use laravel::testing::prelude::*;
use serde_json::json;
use support::*;

fn fake(app: &Application) -> Arc<FakeGh> {
    let fake = Arc::new(FakeGh::new());
    app.swap_as(Arc::clone(&fake) as Arc<dyn Gh>);
    fake
}

async fn listed(full_name: &str) -> laravel::Result<Repository> {
    let (owner, name) = full_name.split_once('/').unwrap();
    Ok(repositories::find(owner, name).await?.expect("listed"))
}

async fn stored(full_name: &str) -> laravel::Result<Repository> {
    let (owner, name) = full_name.split_once('/').unwrap();
    create!(Repository {
        owner: owner,
        name: name,
        default_branch: "main",
        visibility: Some(Visibility::Private),
        archived: false,
        disabled: false,
        can_push: true,
        enabled: true,
        auto_review: false,
        source: RepoSource::Github,
    })
    .await
}

/// A folder under the system temp dir to act as an allowed root.
fn root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("anaya-repositories-{name}-{}", std::process::id()));
    std::fs::create_dir_all(root.join("example-app")).unwrap();
    std::fs::canonicalize(root).unwrap()
}

#[laravel::test]
async fn the_screens_need_a_sign_in(app: Application) -> laravel::Result<()> {
    app.get("/repositories").await.assert_redirect_to("/login");
    app.post("/repositories/sync").await.assert_redirect_to("/login");
    Ok(())
}

#[laravel::test]
async fn a_sync_adds_what_the_account_can_push_to_and_keeps_the_owners_choices(
    app: Application,
) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let gh = fake(&app);
    let mut existing = stored("example-org/example-app").await?;
    update!(existing {
        enabled: false,
        local_path: Some("/somewhere/example-app".to_owned()),
        cli_trust: Some(CliTrust::Off),
    })
    .await?;
    let mut changed = repo("Example-Org/example-app", "public");
    changed.default_branch = "develop".into();
    let mut read_only = repo("example-org/docs", "public");
    read_only.can_push = false;
    let mut archived = repo("example-org/old-site", "private");
    archived.archived = true;
    gh.set_repos(Ok(vec![
        changed,
        repo("example-org/api", "internal"),
        read_only,
        archived,
    ]));

    app.post("/repositories/sync")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect()
        .assert_session_has(
            "status",
            "Syncing with GitHub. New repositories show up here in a moment.",
        );

    assert_eq!(
        Repository::query().count().await?,
        3,
        "the read-only repository isn't added"
    );
    let refreshed = Repository::find(existing.id).await?.unwrap();
    assert_eq!(refreshed.owner, "Example-Org");
    assert_eq!(refreshed.default_branch, "develop");
    assert_eq!(refreshed.visibility, Some(Visibility::Public));
    assert!(!refreshed.enabled);
    assert_eq!(refreshed.local_path.as_deref(), Some("/somewhere/example-app"));
    assert_eq!(refreshed.cli_trust, Some(CliTrust::Off));
    assert!(refreshed.synced_at.is_some());

    let api = listed("example-org/api").await?;
    assert!(api.enabled && !api.auto_review);
    assert_eq!(api.source, RepoSource::Github);
    assert!(
        !listed("example-org/old-site").await?.enabled,
        "archived ones start off"
    );

    let last = repositories::last_sync().await.unwrap();
    assert_eq!((last.added, last.updated, last.error), (2, 1, None));

    app.get("/repositories")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Repositories/Index")
        .has_count("repositories", 3)
        .equals("repositories.0.fullName", "example-org/api")
        .equals("repositories.1.fullName", "Example-Org/example-app")
        .equals("lastSync.added", 2);
    Ok(())
}

#[laravel::test]
async fn a_failed_sync_is_remembered(app: Application) -> laravel::Result<()> {
    let gh = fake(&app);
    gh.set_repos(Err(GhError::Unauthenticated("Run gh auth login.".into())));
    let report = repositories::sync(&*gh).await?;
    assert!(report.error.unwrap().contains("isn't signed in"));
    assert_eq!(Repository::query().count().await?, 0);
    assert!(repositories::last_sync().await.unwrap().error.is_some());
    Ok(())
}

#[laravel::test]
async fn a_repository_is_added_by_name_or_link(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let gh = fake(&app);
    gh.set_repos(Ok(vec![repo("example-org/example-app", "private")]));
    let post = |value: &str| {
        app.post("/repositories")
            .acting_as(&user)
            .with_session(passed_session())
            .form([("repo", value.to_owned())])
    };

    post("not a repo").await.assert_invalid(&["repo"]);
    post("example-org/missing").await.assert_invalid(&["repo"]);

    let response = post("https://github.com/example-org/example-app/pull/4").await;
    let added = listed("example-org/example-app").await?;
    response.assert_redirect_to(format!("/repositories/{}", added.id));
    assert_eq!(added.source, RepoSource::Manual);
    assert_eq!(added.visibility, Some(Visibility::Private));

    post("EXAMPLE-ORG/example-app").await.assert_invalid(&["repo"]);
    assert_eq!(Repository::query().count().await?, 1);
    Ok(())
}

#[laravel::test]
async fn settings_save_only_what_is_sent(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    fake(&app);
    let found = stored("example-org/example-app").await?;
    let put = |body: serde_json::Value| {
        app.put(format!("/repositories/{}", found.id))
            .acting_as(&user)
            .with_session(passed_session())
            .json(body)
    };

    put(json!({ "auto_review": true, "issue_comments": "off" }))
        .await
        .assert_redirect();
    let saved = Repository::find(found.id).await?.unwrap();
    assert!(saved.auto_review && saved.enabled);
    assert_eq!(saved.issue_comment_mode(), IssueComments::Off);
    assert_eq!(saved.command_trust(), CliTrust::Auto, "private, so automatic trusts it");

    put(json!({ "issue_comments": null, "cli_trust": "approval" }))
        .await
        .assert_redirect();
    let saved = Repository::find(found.id).await?.unwrap();
    assert_eq!(saved.issue_comments, None);
    assert_eq!(saved.cli_trust, Some(CliTrust::Approval));
    assert!(saved.auto_review, "untouched");

    put(json!({ "cli_trust": "always" }))
        .await
        .assert_invalid(&["cli_trust"]);
    put(json!({ "local_path": "relative/path" }))
        .await
        .assert_invalid(&["local_path"]);
    Ok(())
}

fn app_with_root() -> Application {
    app::testing::configure()
        .with_env("REPOSITORY_ROOTS", root("allowed").to_string_lossy().into_owned())
        .create()
}

#[laravel::test(app = app_with_root)]
async fn a_checkout_must_be_a_git_folder_under_an_allowed_root(app: Application) -> laravel::Result<()> {
    let allowed = root("allowed");
    let user = enrolled_operator().await?;
    fake(&app);
    let found = stored("example-org/example-app").await?;
    let checkout = allowed.join("example-app");
    let outside = std::env::temp_dir();
    let put = |path: String| {
        app.put(format!("/repositories/{}", found.id))
            .acting_as(&user)
            .with_session(passed_session())
            .json(json!({ "local_path": path }))
    };

    let processes = process::fake().with("git *", process::result().output("fatal\n").exit_code(128));
    put(checkout.to_string_lossy().into_owned())
        .await
        .assert_invalid(&["local_path"]);
    drop(processes);

    let processes = process::fake().with("git *", "true\n");
    put(outside.to_string_lossy().into_owned())
        .await
        .assert_invalid(&["local_path"]);
    put(format!(
        "{}/../{}/example-app",
        allowed.display(),
        allowed.file_name().unwrap().to_string_lossy()
    ))
    .await
    .assert_redirect();
    processes.assert_ran_where(|invocation| invocation.program() == "git" && invocation.arguments()[2] == "rev-parse");
    let saved = Repository::find(found.id).await?.unwrap();
    assert_eq!(
        saved.local_path,
        Some(checkout.to_string_lossy().into_owned()),
        "saved resolved"
    );
    Ok(())
}

#[laravel::test]
async fn the_detail_shows_behaviour_and_lessons_and_removes_them(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    fake(&app);
    let found = stored("example-org/example-app").await?;
    lessons::learn(
        found.id,
        &["Run the migrations before the test suite".into()],
        "campaign 12",
    )
    .await?;
    let lesson = RepoLesson::query().first().await?.unwrap();

    app.get(format!("/repositories/{}", found.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Repositories/Show")
        .equals("repository.effectiveIssueComments", "milestones")
        .equals("repository.effectiveCliTrust", "auto")
        .has_count("lessons", 1);

    app.delete(format!("/repositories/{}/lessons/{}", found.id + 1, lesson.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_not_found();
    app.delete(format!("/repositories/{}/lessons/{}", found.id, lesson.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect();
    assert_eq!(RepoLesson::query().count().await?, 0);

    lessons::learn(
        found.id,
        &["Run the migrations before the test suite".into()],
        "campaign 13",
    )
    .await?;
    app.delete(format!("/repositories/{}", found.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect_to("/repositories");
    assert_eq!(Repository::query().count().await?, 0);
    assert_eq!(RepoLesson::query().count().await?, 0, "lessons go with it");
    Ok(())
}

#[laravel::test]
async fn lessons_merge_repeats_and_keep_the_most_used(_app: Application) -> laravel::Result<()> {
    let found = stored("example-org/example-app").await?;

    let added = lessons::learn(
        found.id,
        &[
            "Run `npm test` before pushing.".into(),
            "short".into(),
            "The API needs Redis running locally".into(),
            "A third lesson from the same reply".into(),
        ],
        "campaign 1",
    )
    .await?;
    assert_eq!(added, 2, "short ones are skipped and at most two are taken");

    assert_eq!(
        lessons::learn(found.id, &["run npm test".into()], "campaign 2").await?,
        0
    );
    let top = lessons::for_prompt(found.id).await?;
    assert_eq!(top[0], "Run `npm test` before pushing.");
    assert_eq!(lessons::list(found.id).await?[0].hits, 2);

    for index in 0..60 {
        lessons::learn(
            found.id,
            &[format!("Generated lesson number {index:03} about the build")],
            "campaign 3",
        )
        .await?;
    }
    let kept = lessons::list(found.id).await?;
    assert_eq!(kept.len(), lessons::MAX_PER_REPO);
    assert!(
        kept.iter().any(|lesson| lesson.text.starts_with("Run `npm test`")),
        "the most used one stays"
    );
    assert_eq!(lessons::for_prompt(found.id).await?.len(), lessons::FOR_PROMPT as usize);
    Ok(())
}

#[laravel::test]
async fn the_sample_data_seeds(_app: Application) -> laravel::Result<()> {
    app::seeders::repositories().await?;
    assert_eq!(Repository::query().count().await?, 6);
    assert_eq!(RepoLesson::query().count().await?, 3);
    Ok(())
}
