mod support;

use std::io;
use std::sync::Arc;
use std::time::Duration;

use app::github::cli::Cli;
use app::github::fake::FakeGh;
use app::github::{self, Auth, Gh, GhError, MARKER};
use laravel::process::{self, Invocation};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use support::*;

fn cli(token: Option<&str>) -> Cli {
    Cli::new("gh", token.map(str::to_owned), Duration::from_secs(5))
}

#[laravel::test]
async fn a_probe_caches_the_login_scopes_and_rate_limit(_app: Application) -> laravel::Result<()> {
    let fake = FakeGh::new();
    assert_eq!(github::status().await, None);

    let status = github::probe(&fake).await;
    assert_eq!(status.version.as_deref(), Some("2.63.0"));
    assert_eq!(status.login.as_deref(), Some("octo-example"));
    assert!(status.missing_scopes.is_empty());
    assert_eq!(status.rate.as_ref().map(|rate| rate.core.remaining), Some(4_990));
    assert_eq!(status.error, None);
    assert!(!status.token_from_env);

    assert_eq!(github::status().await, Some(status));
    assert_eq!(github::login().await.as_deref(), Some("octo-example"));
    Ok(())
}

#[laravel::test]
async fn a_probe_names_the_scopes_the_token_lacks(_app: Application) -> laravel::Result<()> {
    let fake = FakeGh::new();
    fake.set_auth(Ok(Auth {
        login: "octo-example".into(),
        scopes: Some(vec!["repo".into(), "read:org".into()]),
    }));
    let status = github::probe(&fake).await;
    assert_eq!(status.missing_scopes, vec!["workflow", "security_events"]);
    Ok(())
}

#[laravel::test]
async fn a_probe_stops_when_gh_is_missing_or_signed_out(_app: Application) -> laravel::Result<()> {
    let fake = FakeGh::new();
    fake.set_version(Err(GhError::Missing));
    let status = github::probe(&fake).await;
    assert!(status.error.unwrap().contains("isn't installed"));
    assert_eq!(fake.calls(), vec!["version"]);

    let fake = FakeGh::new();
    fake.set_auth(Err(GhError::Unauthenticated("Run gh auth login.".into())));
    let status = github::probe(&fake).await;
    assert_eq!(status.login, None);
    assert!(status.error.unwrap().contains("isn't signed in"));
    assert_eq!(fake.calls(), vec!["version", "auth"], "no rate limit without a sign-in");
    Ok(())
}

#[laravel::test]
async fn the_cli_asks_gh_for_the_user_with_headers_and_the_token(_app: Application) -> laravel::Result<()> {
    let processes = process::fake()
        .with(
            "gh api -i user",
            "HTTP/2.0 200 OK\nX-Oauth-Scopes: repo, workflow, security_events\n\n{\"login\":\"octo-example\"}",
        )
        .prevent_stray_processes();

    let auth = cli(Some("token-from-config")).auth().await.unwrap();
    assert_eq!(auth.login, "octo-example");
    assert!(auth.missing_scopes().is_empty());
    processes.assert_ran_where(|invocation| {
        invocation.program() == "gh"
            && invocation.arguments() == ["api", "-i", "user"]
            && invocation.env("GH_TOKEN") == Some(std::ffi::OsStr::new("token-from-config"))
    });
    Ok(())
}

#[laravel::test]
async fn the_cli_sends_bodies_on_stdin_signed(_app: Application) -> laravel::Result<()> {
    let processes = process::fake()
        .with(
            "gh pr comment *",
            "https://github.com/example-org/example-app/pull/42#issuecomment-1\n",
        )
        .prevent_stray_processes();

    let url = cli(None)
        .comment("example-org/example-app", 42, "--delete-everything")
        .await
        .unwrap();
    assert_eq!(url, "https://github.com/example-org/example-app/pull/42#issuecomment-1");
    processes.assert_ran_where(|invocation: &Invocation| {
        let input = String::from_utf8_lossy(invocation.input().unwrap_or_default()).into_owned();
        invocation.arguments()
            == [
                "pr",
                "comment",
                "42",
                "-R",
                "example-org/example-app",
                "--body-file",
                "-",
            ]
            && input.starts_with("--delete-everything")
            && input.ends_with(MARKER)
            && invocation.timeout() == Some(5.seconds().into())
    });
    Ok(())
}

#[laravel::test]
async fn the_cli_never_runs_with_a_name_that_could_be_a_flag(_app: Application) -> laravel::Result<()> {
    let processes = process::fake();
    let error = cli(None).pull_requests("--help/x").await.unwrap_err();
    assert!(matches!(error, GhError::Failed(_)));
    processes.assert_nothing_ran();
    Ok(())
}

#[laravel::test]
async fn the_cli_says_when_gh_is_missing_slow_or_refused(_app: Application) -> laravel::Result<()> {
    let _processes = process::fake()
        .with(
            "gh --version",
            process::result().failed_to_start(io::ErrorKind::NotFound),
        )
        .with("gh api rate_limit", process::result().timed_out())
        .with(
            "gh api repos/example-org/gone",
            process::result()
                .error_output("gh: Not Found (HTTP 404)\n")
                .exit_code(1),
        )
        .with(
            "gh api -i user",
            process::result()
                .error_output("To get started with GitHub CLI, please run:  gh auth login\n")
                .exit_code(4),
        );
    let gh = cli(None);
    assert_eq!(gh.version().await, Err(GhError::Missing));
    assert_eq!(gh.rate_limit().await, Err(GhError::TimedOut));
    assert_eq!(
        gh.repo("example-org/gone").await,
        Err(GhError::Failed("gh: Not Found (HTTP 404)".into()))
    );
    assert!(matches!(gh.auth().await, Err(GhError::Unauthenticated(_))));
    Ok(())
}

#[laravel::test]
async fn the_cli_reads_every_page_of_repositories(_app: Application) -> laravel::Result<()> {
    let _processes = process::fake().with(
        "gh api --paginate *",
        "[{\"name\":\"example-app\",\"owner\":{\"login\":\"example-org\"},\"visibility\":\"private\",\"permissions\":{\"push\":true}}]\n[{\"name\":\"docs\",\"owner\":{\"login\":\"example-org\"},\"visibility\":\"public\"}]\n",
    );
    let repos = cli(None).repos().await.unwrap();
    assert_eq!(
        repos.iter().map(|repo| repo.full_name()).collect::<Vec<_>>(),
        vec!["example-org/example-app", "example-org/docs"]
    );
    assert!(repos[0].can_push && !repos[1].can_push);
    Ok(())
}

#[laravel::test]
async fn settings_need_a_sign_in(app: Application) -> laravel::Result<()> {
    app.get("/settings/github").await.assert_redirect_to("/login");
    Ok(())
}

#[laravel::test]
async fn settings_show_the_last_probe_and_check_again_in_the_background(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let fake = Arc::new(FakeGh::new());
    fake.set_auth(Ok(Auth {
        login: "octo-example".into(),
        scopes: Some(vec!["repo".into()]),
    }));
    app.swap_as(Arc::clone(&fake) as Arc<dyn Gh>);

    // The first visit has nothing cached; the probe it queues runs at once on the sync queue.
    app.get("/settings/github")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Settings/Github")
        .equals("probe", serde_json::Value::Null)
        .has_count("required", 3);

    app.get("/settings/github")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .equals("probe.login", "octo-example")
        .equals(
            "probe.missing_scopes",
            serde_json::json!(["workflow", "security_events"]),
        )
        .equals("probe.rate.core.remaining", 4_990);
    assert_eq!(
        fake.calls().iter().filter(|call| *call == "auth").count(),
        1,
        "fresh probes aren't repeated"
    );

    app.post("/settings/github/check")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect();
    assert_eq!(fake.calls().iter().filter(|call| *call == "auth").count(), 2);
    Ok(())
}
