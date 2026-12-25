mod support;

use std::sync::Arc;

use app::github::fake::{FakeGh, dependabot_alert};
use app::github::{Coverage, DependabotAlerts, Gh, GhError};
use app::models::{AlertState, DependencyScope, PushSubscription, RepoSource, Repository, SecurityAlert, Visibility};
use app::push;
use app::security::{self, Scope, kev, notify};
use app::settings;
use base64ct::{Base64UrlUnpadded, Encoding as _};
use laravel::Application;
use laravel::http::client;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;
use support::*;
use web_push_native::p256::SecretKey;
use web_push_native::p256::elliptic_curve::Generate as _;
use web_push_native::p256::elliptic_curve::sec1::ToSec1Point as _;

const REPO: &str = "example-org/example-app";

fn app_with_push() -> Application {
    let (public, private) = push::generate_keys();
    app::testing::configure()
        .with_env("WEBPUSH_VAPID_PUBLIC_KEY", public)
        .with_env("WEBPUSH_VAPID_PRIVATE_KEY", private)
        .create()
}

fn fake(app: &Application) -> Arc<FakeGh> {
    let fake = Arc::new(FakeGh::new());
    app.swap_as(Arc::clone(&fake) as Arc<dyn Gh>);
    fake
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

async fn browser(user_id: u64) -> laravel::Result<()> {
    let public = SecretKey::generate().public_key().to_sec1_point(false);
    create!(PushSubscription {
        user_id: user_id,
        endpoint: "https://push.example.test/send/1".to_owned(),
        p256dh: Base64UrlUnpadded::encode_string(public.as_bytes()),
        auth: Base64UrlUnpadded::encode_string(&[1u8; 16]),
        label: "Test browser".to_owned(),
    })
    .await?;
    Ok(())
}

async fn alerts(repo: &Repository) -> laravel::Result<Vec<SecurityAlert>> {
    SecurityAlert::query()
        .filter(SecurityAlert::repository_id.eq(repo.id))
        .order_by(SecurityAlert::id)
        .get()
        .await
}

async fn by_id(repo: &Repository, canonical: &str) -> laravel::Result<SecurityAlert> {
    Ok(alerts(repo)
        .await?
        .into_iter()
        .find(|alert| alert.canonical_id == canonical)
        .expect("stored"))
}

#[laravel::test]
async fn the_screens_need_a_sign_in(app: Application) -> laravel::Result<()> {
    app.get("/security").await.assert_redirect_to("/login");
    app.get("/settings/vulnerabilities").await.assert_redirect_to("/login");
    app.post("/security/alerts/1/dismiss")
        .await
        .assert_redirect_to("/login");
    Ok(())
}

#[laravel::test]
async fn a_scan_keeps_one_row_per_advisory_and_tracks_where_each_went(app: Application) -> laravel::Result<()> {
    let gh = fake(&app);
    let repo = stored(REPO).await?;
    let mut twin = dependabot_alert(4, "CVE-2026-0001", "Example-Lib", "high");
    twin.number = 5;
    gh.set_dependabot(
        REPO,
        Ok(DependabotAlerts::open(vec![
            dependabot_alert(1, "CVE-2026-0001", "example-lib", "high"),
            twin,
            dependabot_alert(2, "CVE-2026-0002", "left-pad", "medium"),
            dependabot_alert(3, "CVE-2026-0003", "is-even", "low"),
        ])),
    );
    assert_eq!(security::scan(&*gh, Scope::All).await?, 1);
    let rows = alerts(&repo).await?;
    assert_eq!(rows.len(), 3, "package names compare without case");
    assert!(
        rows.iter()
            .all(|row| row.state == AlertState::Open && row.first_seen_at.is_some())
    );
    let repo = Repository::find(repo.id).await?.unwrap();
    assert_eq!(repo.security_coverage, Some(Coverage::Github));
    assert!(repo.security_scanned_at.is_some());

    // #2 is gone from GitHub, #3 was dismissed there.
    let mut dismissed = dependabot_alert(3, "CVE-2026-0003", "is-even", "low");
    dismissed.state = "dismissed".into();
    dismissed.dismissed_reason = Some("tolerable_risk".into());
    gh.set_dependabot_alert(REPO, dismissed);
    gh.set_dependabot(
        REPO,
        Ok(DependabotAlerts::open(vec![dependabot_alert(
            1,
            "CVE-2026-0001",
            "example-lib",
            "critical",
        )])),
    );
    security::scan(&*gh, Scope::One(repo.id)).await?;
    let fixed = by_id(&repo, "CVE-2026-0002").await?;
    assert_eq!(fixed.state, AlertState::Fixed);
    assert!(fixed.fixed_at.is_some());
    let gone = by_id(&repo, "CVE-2026-0003").await?;
    assert_eq!(gone.state, AlertState::Dismissed);
    assert_eq!(
        gone.dismiss_reason.as_deref(),
        Some("Dismissed on GitHub: tolerable risk")
    );
    let raised = by_id(&repo, "CVE-2026-0001").await?;
    assert_eq!(raised.severity_rank, 5, "the severity follows GitHub");

    // Dependabot reports #2 again: it reopens.
    gh.set_dependabot(
        REPO,
        Ok(DependabotAlerts::open(vec![
            dependabot_alert(1, "CVE-2026-0001", "example-lib", "critical"),
            dependabot_alert(2, "CVE-2026-0002", "left-pad", "medium"),
        ])),
    );
    security::scan(&*gh, Scope::All).await?;
    let reopened = by_id(&repo, "CVE-2026-0002").await?;
    assert_eq!(reopened.state, AlertState::Open);
    assert!(reopened.fixed_at.is_none());
    Ok(())
}

#[laravel::test]
async fn a_dismissal_here_survives_the_next_scan(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let gh = fake(&app);
    let repo = stored(REPO).await?;
    gh.set_dependabot(
        REPO,
        Ok(DependabotAlerts::open(vec![dependabot_alert(
            1,
            "CVE-2026-0001",
            "example-lib",
            "high",
        )])),
    );
    security::scan(&*gh, Scope::All).await?;
    let alert = by_id(&repo, "CVE-2026-0001").await?;
    let dismiss = |reason: &str| {
        app.post(format!("/security/alerts/{}/dismiss", alert.id))
            .acting_as(&user)
            .with_session(passed_session())
            .form([("reason", reason.to_owned())])
    };
    dismiss("").await.assert_invalid(&["reason"]);
    dismiss(&"x".repeat(201)).await.assert_invalid(&["reason"]);
    dismiss("Only reachable from the admin console")
        .await
        .assert_redirect()
        .assert_session_has("status", "CVE-2026-0001 dismissed.");

    security::scan(&*gh, Scope::All).await?;
    let kept = by_id(&repo, "CVE-2026-0001").await?;
    assert_eq!(kept.state, AlertState::Open);
    assert!(kept.dismissed_at.is_some(), "a local dismissal sticks");
    assert_eq!(
        kept.dismiss_reason.as_deref(),
        Some("Only reachable from the admin console")
    );
    assert_eq!(security::badge().await?, 0);

    app.post(format!("/security/alerts/{}/restore", alert.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect();
    assert!(by_id(&repo, "CVE-2026-0001").await?.dismissed_at.is_none());
    assert_eq!(security::badge().await?, 1);

    app.post(format!("/security/alerts/{}/acknowledge", alert.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect();
    assert_eq!(security::badge().await?, 0, "acknowledged alerts leave the badge");
    Ok(())
}

#[laravel::test]
async fn coverage_follows_what_github_says(app: Application) -> laravel::Result<()> {
    let gh = fake(&app);
    let repo = stored(REPO).await?;
    gh.set_dependabot(REPO, Ok(DependabotAlerts::unreadable(Coverage::Disabled)));
    security::scan(&*gh, Scope::All).await?;
    let found = Repository::find(repo.id).await?.unwrap();
    assert_eq!(found.security_coverage, Some(Coverage::Disabled));
    assert_eq!(SecurityAlert::query().count().await?, 0);

    gh.set_dependabot(
        REPO,
        Err(GhError::Failed(
            "GitHub's rate limit stopped the Dependabot read.".into(),
        )),
    );
    security::scan(&*gh, Scope::All).await?;
    let found = Repository::find(repo.id).await?.unwrap();
    assert_eq!(
        found.security_coverage,
        Some(Coverage::Disabled),
        "an error never changes coverage"
    );
    assert_eq!(found.security_error_count, 1);
    assert!(found.security_error.unwrap().contains("rate limit"));
    Ok(())
}

#[laravel::test]
async fn archived_and_disabled_repositories_are_not_scanned(app: Application) -> laravel::Result<()> {
    let gh = fake(&app);
    let mut archived = stored("example-org/old-site").await?;
    laravel::model::update!(archived { archived: true }).await?;
    stored(REPO).await?;
    assert_eq!(security::scan(&*gh, Scope::All).await?, 1);

    settings::put("vulnerabilities.enabled", &json!(false), None).await?;
    assert_eq!(security::scan(&*gh, Scope::All).await?, 0, "scans are off");
    Ok(())
}

#[laravel::test(app = app_with_push)]
async fn a_first_scan_pushes_only_urgent_alerts_and_later_ones_wait_for_the_digest(
    app: Application,
) -> laravel::Result<()> {
    let user = operator().await?;
    browser(user.id).await?;
    let http = client::fake().with("push.example.test/*", 201);
    let gh = fake(&app);
    let repo = stored(REPO).await?;
    let mut dev = dependabot_alert(3, "CVE-2026-0003", "test-runner", "critical");
    dev.scope = "dev".into();
    gh.set_dependabot(
        REPO,
        Ok(DependabotAlerts::open(vec![
            dependabot_alert(1, "CVE-2026-0001", "example-lib", "critical"),
            dependabot_alert(2, "CVE-2026-0002", "left-pad", "high"),
            dev,
        ])),
    );
    security::scan(&*gh, Scope::All).await?;
    let critical = by_id(&repo, "CVE-2026-0001").await?;
    assert_eq!(critical.notified_level.as_deref(), Some("critical"));
    assert!(!critical.digest_pending);
    let high = by_id(&repo, "CVE-2026-0002").await?;
    assert_eq!(
        high.notified_level.as_deref(),
        Some("high"),
        "recorded quietly on the first scan"
    );
    assert!(!high.digest_pending);
    assert_eq!(
        by_id(&repo, "CVE-2026-0003").await?.notified_level,
        None,
        "development dependencies never page"
    );
    http.assert_sent_count(1);

    // A second scan finds a new high alert: it waits for the digest.
    gh.set_dependabot(
        REPO,
        Ok(DependabotAlerts::open(vec![
            dependabot_alert(1, "CVE-2026-0001", "example-lib", "critical"),
            dependabot_alert(2, "CVE-2026-0002", "left-pad", "high"),
            dependabot_alert(4, "CVE-2026-0004", "is-odd", "high"),
        ])),
    );
    security::scan(&*gh, Scope::All).await?;
    let new = by_id(&repo, "CVE-2026-0004").await?;
    assert!(new.digest_pending);
    assert_eq!(new.notified_level.as_deref(), Some("high"));
    http.assert_sent_count(1);

    assert!(notify::digest(true).await?);
    http.assert_sent_count(2);
    assert!(!by_id(&repo, "CVE-2026-0004").await?.digest_pending);
    assert!(!notify::digest(true).await?, "each alert goes out once");
    Ok(())
}

#[laravel::test(app = app_with_push)]
async fn an_alert_dismissed_while_waiting_leaves_the_digest(app: Application) -> laravel::Result<()> {
    let user = operator().await?;
    browser(user.id).await?;
    let http = client::fake().with("push.example.test/*", 201);
    let gh = fake(&app);
    let repo = stored(REPO).await?;
    security::scan(&*gh, Scope::All).await?;
    gh.set_dependabot(
        REPO,
        Ok(DependabotAlerts::open(vec![dependabot_alert(
            1,
            "CVE-2026-0001",
            "example-lib",
            "high",
        )])),
    );
    security::scan(&*gh, Scope::All).await?;
    let mut alert = by_id(&repo, "CVE-2026-0001").await?;
    assert!(alert.digest_pending);
    security::dismiss(&mut alert, "Not reachable").await?;
    assert!(!notify::digest(true).await?);
    http.assert_nothing_sent();
    Ok(())
}

#[laravel::test(app = app_with_push)]
async fn a_fresh_listing_on_the_cisa_catalog_pages_at_once(app: Application) -> laravel::Result<()> {
    let user = operator().await?;
    browser(user.id).await?;
    let http = client::fake().with("push.example.test/*", 201);
    let gh = fake(&app);
    let repo = stored(REPO).await?;
    let mut dev = dependabot_alert(1, "CVE-2021-44228", "logger", "medium");
    dev.scope = "dev".into();
    gh.set_dependabot(REPO, Ok(DependabotAlerts::open(vec![dev])));
    security::scan(&*gh, Scope::All).await?;
    http.assert_nothing_sent();

    let entries = kev::parse(
        r#"{"vulnerabilities":[{"cveID":"CVE-2021-44228","dateAdded":"2021-12-10","knownRansomwareCampaignUse":"Known"}]}"#,
    )?;
    let refresh = kev::flag(&entries).await?;
    assert_eq!(refresh.listed, 1);
    let alert = by_id(&repo, "CVE-2021-44228").await?;
    assert!(alert.kev);
    assert_eq!(alert.scope, DependencyScope::Dev);
    assert_eq!(
        alert.notified_level.as_deref(),
        Some("kev"),
        "exploited CVEs page whatever the scope"
    );
    http.assert_sent_count(1);

    let refresh = kev::flag(&[]).await?;
    assert_eq!(refresh.delisted, 1);
    assert!(!by_id(&repo, "CVE-2021-44228").await?.kev);
    http.assert_sent_count(1);
    Ok(())
}

#[laravel::test]
async fn the_board_groups_by_repository_and_filters(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let gh = fake(&app);
    let repo = stored(REPO).await?;
    stored("example-org/docs").await?;
    gh.set_dependabot(
        REPO,
        Ok(DependabotAlerts::open(vec![
            dependabot_alert(1, "CVE-2026-0001", "example-lib", "critical"),
            dependabot_alert(2, "CVE-2026-0002", "left-pad", "high"),
            dependabot_alert(3, "CVE-2026-0003", "is-even", "low"),
        ])),
    );
    security::scan(&*gh, Scope::All).await?;

    app.get("/security")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Security/Index")
        .has_count("repositories", 1)
        .equals("repositories.0.fullName", REPO)
        .equals("repositories.0.counts.critical", 1)
        .equals("repositories.0.counts.total", 3)
        .equals("strip.high", 1)
        .equals("watched", 2);

    app.get("/security?severity=low&q=docs")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .has_count("repositories", 0)
        .has_count("alsoMatching", 1)
        .equals("filters.severities.0", "low");

    let low = by_id(&repo, "CVE-2026-0003").await?;
    app.get(format!("/security/{}?alert={}", repo.id, low.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Security/Show")
        .has_count("alerts", 3)
        .equals("alerts.0.canonicalId", "CVE-2026-0001")
        .equals("opened.canonicalId", "CVE-2026-0003")
        .equals("opened.links.0.label", "Dependabot alert")
        .equals("opened.links.1.label", "CVE record")
        .equals("opened.fixedVersion", "2.0.0");

    app.get("/security/9999")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn needs_you_lists_open_critical_and_high_alerts(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let gh = fake(&app);
    stored(REPO).await?;
    gh.set_dependabot(
        REPO,
        Ok(DependabotAlerts::open(vec![
            dependabot_alert(1, "CVE-2026-0001", "example-lib", "critical"),
            dependabot_alert(2, "CVE-2026-0002", "left-pad", "medium"),
        ])),
    );
    security::scan(&*gh, Scope::All).await?;
    app.get("/")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .equals("needs.0.id", "security")
        .equals("needs.0.title", "1 critical or high security alert open")
        .equals("badges.security", 2);
    Ok(())
}

#[laravel::test]
async fn settings_show_coverage_and_save_the_paging_rules(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let gh = fake(&app);
    stored(REPO).await?;
    security::scan(&*gh, Scope::All).await?;
    app.get("/settings/vulnerabilities")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Settings/Vulnerabilities")
        .equals("values.scan_minutes", "15")
        .equals("repositories.0.coverageLabel", "Dependabot");

    app.put("/settings/vulnerabilities")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "scan_minutes": "60", "severities": "critical" }))
        .await
        .assert_redirect();
    assert_eq!(security::cadence().await?, 60);
    assert_eq!(
        security::rules().await?.severities,
        vec![app::models::Severity::Critical]
    );
    app.put("/settings/vulnerabilities")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "epss_threshold": "0.3" }))
        .await
        .assert_invalid(&["epss_threshold"]);

    app.post("/settings/vulnerabilities/scan")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect()
        .assert_session_has("status", "Scanning every watched repository. New alerts page as usual.");
    assert!(gh.calls().iter().filter(|call| *call == "dependabot_alerts").count() >= 2);
    Ok(())
}

#[laravel::test]
async fn the_seeder_fills_every_state(_app: Application) -> laravel::Result<()> {
    app::seeders::repositories().await?;
    app::seeders::security().await?;
    assert_eq!(SecurityAlert::query().count().await?, 7);
    assert!(
        SecurityAlert::query()
            .filter(SecurityAlert::kev.eq(true))
            .count()
            .await?
            >= 1
    );
    assert!(security::badge().await? >= 2);
    Ok(())
}
