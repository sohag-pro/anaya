//! Sample Security data for development and screenshots: `anaya db:seed security`.
//! Fictional repositories and advisories in every state. Nothing here reaches GitHub; run the
//! repositories seeder first to share its repositories, or this one adds its own.

use laravel::db::Json;
use laravel::db::seeder;
use laravel::model::create;
use laravel::time::{Timestamp, ToSpan};

use crate::github::Coverage;
use crate::models::{
    AlertState, DependencyScope, KevEntry, RepoSource, Repository, SecurityAlert, Severity, Visibility,
};

struct Sample {
    repo: &'static str,
    id: &'static str,
    ghsa: Option<&'static str>,
    package: &'static str,
    ecosystem: &'static str,
    manifest: &'static str,
    scope: DependencyScope,
    severity: Severity,
    cvss: Option<f64>,
    epss: Option<f64>,
    kev: bool,
    summary: &'static str,
    range: &'static str,
    fix: Option<&'static str>,
    state: AlertState,
    acknowledged: bool,
    dismissed: Option<&'static str>,
    days_ago: i64,
}

const REPOS: &[(&str, Coverage)] = &[
    ("example-app", Coverage::Github),
    ("example-api", Coverage::Github),
    ("design-tokens", Coverage::Github),
    ("docs", Coverage::Disabled),
    ("field-notes", Coverage::NoPermission),
];

const SAMPLES: &[Sample] = &[
    Sample {
        repo: "example-app",
        id: "CVE-2026-41001",
        ghsa: Some("GHSA-ex4m-pl3a-0001"),
        package: "example-template-engine",
        ecosystem: "npm",
        manifest: "package-lock.json",
        scope: DependencyScope::Runtime,
        severity: Severity::Critical,
        cvss: Some(9.8),
        epss: Some(0.61),
        kev: true,
        summary: "Template injection lets a crafted string run code on the server",
        range: "< 4.2.1",
        fix: Some("4.2.1"),
        state: AlertState::Open,
        acknowledged: false,
        dismissed: None,
        days_ago: 1,
    },
    Sample {
        repo: "example-app",
        id: "CVE-2026-38820",
        ghsa: Some("GHSA-ex4m-pl3a-0002"),
        package: "example-http-client",
        ecosystem: "npm",
        manifest: "package-lock.json",
        scope: DependencyScope::Runtime,
        severity: Severity::High,
        cvss: Some(7.5),
        epss: Some(0.04),
        kev: false,
        summary: "Redirects can forward the authorization header to another host",
        range: ">= 1.0.0, < 1.7.4",
        fix: Some("1.7.4"),
        state: AlertState::Open,
        acknowledged: false,
        dismissed: None,
        days_ago: 3,
    },
    Sample {
        repo: "example-app",
        id: "CVE-2026-30115",
        ghsa: None,
        package: "example-markdown",
        ecosystem: "npm",
        manifest: "package-lock.json",
        scope: DependencyScope::Dev,
        severity: Severity::Medium,
        cvss: Some(5.3),
        epss: None,
        kev: false,
        summary: "Deeply nested lists slow the parser to a crawl",
        range: "< 3.0.2",
        fix: Some("3.0.2"),
        state: AlertState::Open,
        acknowledged: false,
        dismissed: Some("Only used by the docs build"),
        days_ago: 12,
    },
    Sample {
        repo: "example-api",
        id: "CVE-2026-27741",
        ghsa: Some("GHSA-ex4m-pl3a-0004"),
        package: "example/http-kernel",
        ecosystem: "composer",
        manifest: "composer.lock",
        scope: DependencyScope::Runtime,
        severity: Severity::High,
        cvss: Some(8.1),
        epss: Some(0.12),
        kev: false,
        summary: "Request smuggling through a malformed header",
        range: "< 6.4.14",
        fix: Some("6.4.14"),
        state: AlertState::Open,
        acknowledged: true,
        dismissed: None,
        days_ago: 5,
    },
    Sample {
        repo: "example-api",
        id: "GHSA-ex4m-pl3a-0005",
        ghsa: Some("GHSA-ex4m-pl3a-0005"),
        package: "example/changed-files",
        ecosystem: "actions",
        manifest: ".github/workflows/ci.yml",
        scope: DependencyScope::Ci,
        severity: Severity::Unknown,
        cvss: None,
        epss: None,
        kev: false,
        summary: "The action can print secrets to the build log",
        range: "< 46.0.1",
        fix: None,
        state: AlertState::Open,
        acknowledged: false,
        dismissed: None,
        days_ago: 8,
    },
    Sample {
        repo: "example-api",
        id: "CVE-2026-11002",
        ghsa: None,
        package: "example/yaml",
        ecosystem: "composer",
        manifest: "composer.lock",
        scope: DependencyScope::Runtime,
        severity: Severity::Low,
        cvss: Some(3.1),
        epss: None,
        kev: false,
        summary: "Anchors can make a small file expand in memory",
        range: "< 7.1.0",
        fix: Some("7.1.0"),
        state: AlertState::Fixed,
        acknowledged: false,
        dismissed: None,
        days_ago: 30,
    },
    Sample {
        repo: "design-tokens",
        id: "CVE-2026-22310",
        ghsa: None,
        package: "example-color-utils",
        ecosystem: "npm",
        manifest: "packages/tokens/package-lock.json",
        scope: DependencyScope::Runtime,
        severity: Severity::Medium,
        cvss: Some(6.1),
        epss: None,
        kev: false,
        summary: "A long color string blocks the event loop",
        range: "< 2.3.0",
        fix: Some("2.3.0"),
        state: AlertState::Open,
        acknowledged: false,
        dismissed: None,
        days_ago: 2,
    },
];

async fn repository(name: &str, coverage: Coverage, now: Timestamp) -> laravel::Result<Repository> {
    let repo = match crate::repositories::find("example-org", name).await? {
        Some(repo) => repo,
        None => {
            create!(Repository {
                owner: "example-org",
                name: name,
                default_branch: "main",
                visibility: Some(Visibility::Private),
                archived: false,
                disabled: false,
                can_push: true,
                enabled: true,
                auto_review: false,
                source: RepoSource::Github,
                synced_at: Some(now - 10.minutes()),
            })
            .await?
        }
    };
    let mut repo = repo;
    laravel::model::update!(repo {
        security_coverage: Some(coverage),
        security_scanned_at: Some(now - 7.minutes()),
    })
    .await?;
    Ok(repo)
}

#[seeder]
pub async fn security() -> laravel::Result<()> {
    let now = Timestamp::now();
    for (name, coverage) in REPOS {
        repository(name, *coverage, now).await?;
    }
    for sample in SAMPLES {
        let repo = repository(sample.repo, Coverage::Github, now).await?;
        let seen = now - (sample.days_ago * 24).hours();
        let cve = sample.id.starts_with("CVE-").then(|| sample.id.to_owned());
        if sample.kev {
            create!(KevEntry {
                cve_id: sample.id,
                added_at: Some(seen),
                known_ransomware: false,
                vendor: Some("Example"),
                product: Some(sample.package),
            })
            .await?;
        }
        let references = Json(vec![format!("https://example.com/advisories/{}", sample.id)]);
        create!(SecurityAlert {
            repository_id: repo.id,
            number: None::<i32>,
            canonical_id: sample.id,
            cve_id: cve,
            ghsa_id: sample.ghsa,
            ecosystem: sample.ecosystem,
            package_name: sample.package,
            manifest_path: sample.manifest,
            scope: sample.scope,
            severity: sample.severity,
            severity_rank: sample.severity.rank(),
            cvss: sample.cvss,
            epss: sample.epss,
            epss_percentile: sample.epss.map(|epss| (epss * 1.4).min(0.99)),
            kev: sample.kev,
            kev_added_at: sample.kev.then_some(seen),
            summary: sample.summary,
            description: Some(format!(
                "{}. Versions {} are affected. Upgrade the package, or keep untrusted input away from it until you can.",
                sample.summary, sample.range
            )),
            vulnerable_range: Some(sample.range),
            fixed_version: sample.fix,
            references: Some(references),
            state: sample.state,
            dismissed_at: sample.dismissed.map(|_| now - 1.hours()),
            dismiss_reason: sample.dismissed,
            acknowledged_at: sample.acknowledged.then(|| now - 2.hours()),
            fixed_at: (sample.state == AlertState::Fixed).then(|| now - 24.hours()),
            published_at: Some(seen - 48.hours()),
            first_seen_at: Some(seen),
            last_seen_at: Some(now - 7.minutes()),
            notified_level: Some(sample.severity.as_str()),
        })
        .await?;
    }
    Ok(())
}
