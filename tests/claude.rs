mod support;

use std::sync::Arc;

use app::claude::cli::{Cli, CliRun, FakeCli, Route, error_json, result_json};
use app::claude::login::{self, Login};
use app::claude::{self, ClaudeError, Model, Purpose, billing, limits};
use laravel::db;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::json;
use support::*;

fn with_key() -> Application {
    app::testing::configure()
        .with_env("ANTHROPIC_API_KEY", "test-api-key")
        .with_env("CLAUDE_CODE_OAUTH_TOKEN", "test-sub-token")
        .create()
}

fn with_probe() -> Application {
    app::testing::configure()
        .with_env("CLAUDE_LIMITS_CONFIG_DIR", "/srv/claude-limits")
        .create()
}

fn fake(app: &Application) -> Arc<FakeCli> {
    let fake = Arc::new(FakeCli::new());
    app.swap_as(Arc::clone(&fake) as Arc<dyn Cli>);
    fake
}

fn env_has(call: &app::claude::cli::CliCall, name: &str) -> bool {
    call.env.iter().any(|(key, _)| key == name)
}

async fn usage() -> laravel::Result<Vec<(String, bool)>> {
    db::table("claude_usage_events")
        .select(("billing", "success"))
        .order_by("id")
        .get()
        .await
}

#[laravel::test(app = with_key)]
async fn calls_go_to_the_api_key_first(app: Application) -> laravel::Result<()> {
    let cli = fake(&app);
    cli.then(Ok(CliRun::ok(result_json("Looks good", 0.02))));

    let reply = claude::call(Purpose::Review)
        .model(Model::Haiku)
        .prompt("Review this.")
        .context("diff --git")
        .reference("review:1")
        .send()
        .await
        .unwrap();

    assert_eq!(reply.text, "Looks good");
    assert_eq!(reply.route, Route::Api);
    let calls = cli.calls();
    assert_eq!(calls.len(), 1);
    assert!(env_has(&calls[0], "ANTHROPIC_API_KEY"));
    assert!(
        !env_has(&calls[0], "CLAUDE_CODE_OAUTH_TOKEN"),
        "the other route's credential stays out"
    );
    assert!(calls[0].args.contains(&"--strict-mcp-config".to_owned()));
    assert_eq!(calls[0].input.as_deref(), Some("diff --git"));
    assert_eq!(usage().await?, vec![("api".into(), true)]);
    Ok(())
}

#[laravel::test(app = with_key)]
async fn out_of_credit_moves_calls_to_the_subscription_until_a_probe_works(app: Application) -> laravel::Result<()> {
    let cli = fake(&app);
    cli.then(Ok(CliRun::failed(error_json("Credit balance is too low"), "")));

    let reply = claude::call(Purpose::Review).prompt("One").send().await.unwrap();
    assert_eq!(reply.route, Route::Subscription);
    let config = claude::config();
    assert_eq!(billing::mode(&config, &billing::load().await?), billing::Mode::Fallback);
    assert!(!billing::api_carrying(&config).await?);

    // Inside the probe period every call stays on the subscription.
    let reply = claude::call(Purpose::Review).prompt("Two").send().await.unwrap();
    assert_eq!(reply.route, Route::Subscription);

    // Try the API now: the next call probes it, and a good answer ends the fallback.
    billing::probe_now().await?;
    let reply = claude::call(Purpose::Review).prompt("Three").send().await.unwrap();
    assert_eq!(reply.route, Route::Api);
    assert_eq!(billing::mode(&config, &billing::load().await?), billing::Mode::Api);
    assert_eq!(
        usage().await?,
        vec![
            ("api".into(), false),
            ("subscription".into(), true),
            ("subscription".into(), true),
            ("api".into(), true)
        ]
    );
    Ok(())
}

#[laravel::test(app = with_key)]
async fn busy_answers_retry_on_the_api_then_fall_back(app: Application) -> laravel::Result<()> {
    let cli = fake(&app);
    for _ in 0..3 {
        cli.then(Ok(CliRun::failed("", "API Error: 529 overloaded_error")));
    }
    let reply = claude::call(Purpose::Assistant).prompt("Hi").send().await.unwrap();
    assert_eq!(reply.route, Route::Subscription);
    let routes: Vec<Route> = cli.calls().iter().map(|call| call.route).collect();
    assert_eq!(routes, [Route::Api, Route::Api, Route::Api, Route::Subscription]);
    // Busy is not out of credit.
    assert_eq!(billing::load().await?.mode, billing::Mode::Api);
    Ok(())
}

#[laravel::test(app = with_key)]
async fn a_rejected_key_reroutes_calls_for_a_while(app: Application) -> laravel::Result<()> {
    let cli = fake(&app);
    cli.then(Ok(CliRun::failed(
        r#"{"is_error":true,"result":"API Error: 401 {\"error\":{\"type\":\"authentication_error\"}}"}"#,
        "",
    )));
    let reply = claude::call(Purpose::Review).prompt("Hi").send().await.unwrap();
    assert_eq!(reply.route, Route::Subscription);
    let reply = claude::call(Purpose::Review).prompt("Again").send().await.unwrap();
    assert_eq!(reply.route, Route::Subscription, "the fault holds for an hour");
    let summary = billing::summary(&claude::config()).await?;
    assert!(summary["authFault"].as_str().unwrap().contains("401"));
    assert_eq!(summary["mode"], "api");
    assert_eq!(summary["today"]["calls"]["subscription"], 2);
    Ok(())
}

#[laravel::test]
async fn a_lost_subscription_login_is_confirmed_before_it_counts(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let cli = fake(&app);
    // The call fails, then the check call confirms it.
    cli.then(Ok(CliRun::failed(error_json("Not logged in · Please run /login"), "")));
    cli.then(Ok(CliRun::failed(error_json("Not logged in · Please run /login"), "")));

    let error = claude::call(Purpose::Review).prompt("Hi").send().await.unwrap_err();
    assert!(matches!(error, ClaudeError::LoggedOut(_)));
    let calls = cli.calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[1].args[1], "Reply with OK.");
    assert!(login::outage(Login::Agents).await?.is_some());

    app.get("/")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .equals("needs.0.id", "claude-login")
        .equals("needs.0.href", "/settings/claude");

    // A good subscription call brings it back.
    claude::call(Purpose::Review).prompt("Hi").send().await.unwrap();
    assert!(login::outage(Login::Agents).await?.is_none());
    Ok(())
}

#[laravel::test]
async fn a_failed_spawn_is_logged_and_not_retried(app: Application) -> laravel::Result<()> {
    let cli = fake(&app);
    cli.then(Err("timed out".into()));
    let error = claude::call(Purpose::Review).prompt("Hi").send().await.unwrap_err();
    assert!(matches!(error, ClaudeError::Spawn(_)));
    assert_eq!(cli.calls().len(), 1);
    assert_eq!(usage().await?, vec![("subscription".into(), false)]);
    let invalid = claude::call(Purpose::Review).send().await.unwrap_err();
    assert!(matches!(invalid, ClaudeError::Invalid(_)));
    Ok(())
}

fn probe_output(session: f64, weekly: f64) -> String {
    let now = laravel::now().timestamp();
    json!({
        "ok": true,
        "subscription_type": "max",
        "rate_limits_available": true,
        "rate_limits": {
            "five_hour": { "utilization": session, "resets_at": (now + 2.hours()).to_string() },
            "seven_day": { "utilization": weekly, "resets_at": (now + 72.hours()).to_string() },
        }
    })
    .to_string()
}

#[laravel::test(app = with_probe)]
async fn the_probe_logs_hits_and_the_guard_holds_background_work(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let cli = fake(&app);
    cli.then_probe(Ok(probe_output(88.0, 40.0)));
    cli.then_probe(Ok(probe_output(100.0, 41.0)));
    cli.then_probe(Ok(probe_output(5.0, 41.5)));

    let snap = limits::probe().await?;
    assert!(snap.ok);
    assert_eq!(snap.windows.len(), 2);
    assert!(
        !limits::allow(Purpose::Review).await?.allowed(),
        "88% is past the session level"
    );
    assert!(limits::allow(Purpose::Assistant).await?.allowed());

    limits::probe().await?;
    assert!(
        !limits::allow(Purpose::Assistant).await?.allowed(),
        "a used-up window holds everything"
    );
    app.get("/")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .equals("needs.0.id", "claude-limits");

    limits::probe().await?;
    assert!(limits::allow(Purpose::Review).await?.allowed());
    let hits: Vec<(String, Option<laravel::time::Timestamp>)> = db::table("claude_limit_hits")
        .select(("window_id", "recovered_at"))
        .get()
        .await?;
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].0, "session");
    assert!(hits[0].1.is_some(), "the hit closed when the window dropped");
    let samples = db::table("claude_limit_samples").count().await?;
    assert_eq!(samples, 6);
    Ok(())
}

#[laravel::test(app = with_probe)]
async fn a_probe_without_limits_asks_whether_its_login_is_gone(app: Application) -> laravel::Result<()> {
    let cli = fake(&app);
    cli.then_probe(Ok(probe_output(10.0, 10.0)));
    cli.then_probe(Ok(json!({ "ok": true, "rate_limits_available": false }).to_string()));
    cli.then_status(Ok(r#"{"loggedIn": false}"#.into()));

    limits::probe().await?;
    let snap = limits::probe().await?;
    assert_eq!(snap.reason.as_deref(), Some("logged_out"));
    assert!(snap.stale, "the last good windows stay");
    assert_eq!(snap.windows.len(), 2);
    assert!(login::outage(Login::Limits).await?.is_some());
    // A stale reading never holds work.
    assert!(limits::allow(Purpose::Review).await?.allowed());
    Ok(())
}

#[laravel::test]
async fn an_unset_probe_says_so(_app: Application) -> laravel::Result<()> {
    let snap = limits::probe().await?;
    assert_eq!(snap.reason.as_deref(), Some("not_configured"));
    assert!(!snap.ok);
    Ok(())
}

#[laravel::test(app = with_probe)]
async fn the_claude_screen_shows_logins_billing_and_limits(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let cli = fake(&app);
    cli.then_probe(Ok(probe_output(42.0, 10.0)));
    limits::probe().await?;

    app.get("/settings/claude")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Settings/Claude")
        .equals("logins.0.id", "agents")
        .equals("logins.0.down", false)
        .equals("logins.0.command", "claude setup-token")
        .equals("billing.mode", "off")
        .equals("limits.windows.0.id", "session")
        .equals("limits.windows.0.used", 42.0)
        .equals("limits.levels.session", 85.0)
        .equals("settings.session_level", 85);

    app.post("/settings/claude/logins/agents/recheck")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_session_has("status", "Checking the login.");
    app.post("/settings/claude/logins/agents/recheck")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_session_has("error", "Checked less than a minute ago. Try again shortly.");
    app.post("/settings/claude/logins/nobody/recheck")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_session_has("error", "There's no such login.");
    Ok(())
}

#[laravel::test]
async fn the_sample_data_fills_the_claude_screen(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    app::seeders::claude().await?;

    app.get("/settings/claude")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .equals("limits.windows.0.id", "session")
        .equals("limits.windows.0.forecast.state", "safe")
        .equals("hitStats.week", 1)
        .equals("billing.today.total", 6);
    Ok(())
}
