//! Security: vulnerable dependencies in the listed repositories, read from Dependabot.
//!
//! A scan reads each repository's open Dependabot alerts, keeps one row per advisory, package and
//! manifest, and tracks it as open, fixed or dismissed. Alerts that left the open list are looked
//! up one by one to learn whether they were fixed or dismissed on GitHub. A dismissal made in
//! Anaya sticks across scans; a GitHub-side fix or dismissal reopens when Dependabot reports the
//! alert again. CVEs on the CISA list of exploited vulnerabilities always page.

pub mod kev;
pub mod notify;
pub mod policy;

use std::collections::{HashMap, HashSet};

use laravel::db::Json;
use laravel::model::{create, update};
use laravel::queue::{Queueable, job};
use laravel::time::Timestamp;

use crate::config::security::Security;
use crate::github::{Coverage, DependabotAlert, Gh};
use crate::models::{AlertState, DependencyScope, KevEntry, Repository, SecurityAlert, Severity};
use crate::settings;
use policy::{Facts, Rules};

/// The live topic every Security page listens on.
pub const TOPIC: &str = "security";
/// The cadences the owner may pick, in minutes.
pub const CADENCES: [i64; 4] = [5, 15, 30, 60];
/// Repositories between two rate-limit checks.
const RATE_CHECK_EVERY: usize = 5;

pub fn config() -> Security {
    laravel::config().section::<Security>().clone()
}

pub async fn enabled() -> laravel::Result<bool> {
    settings::get_bool("vulnerabilities.enabled").await
}

/// The owner's paging rules, from Settings.
pub async fn rules() -> laravel::Result<Rules> {
    let severities = policy::parse_severities(&settings::get_str("vulnerabilities.severities").await?);
    let epss_threshold = settings::get_str("vulnerabilities.epss_threshold")
        .await?
        .parse()
        .unwrap_or(0.10);
    Ok(Rules {
        severities,
        epss_threshold,
    })
}

/// Minutes between two scheduled scans, snapped to a cadence on the menu.
pub async fn cadence() -> laravel::Result<i64> {
    let minutes: i64 = settings::get_str("vulnerabilities.scan_minutes")
        .await?
        .parse()
        .unwrap_or(15);
    Ok(snap(minutes))
}

pub fn snap(minutes: i64) -> i64 {
    CADENCES
        .iter()
        .copied()
        .min_by_key(|cadence| (cadence - minutes).abs())
        .unwrap_or(15)
}

/// The dedupe key: advisory, package and manifest, the first two without case as GitHub does.
pub fn identity(canonical_id: &str, package: &str, manifest_path: &str) -> (String, String, String) {
    (
        canonical_id.to_lowercase(),
        package.to_lowercase(),
        manifest_path.to_owned(),
    )
}

/// What one repository's scan did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScanOutcome {
    pub coverage: Option<Coverage>,
    pub new: usize,
    pub reopened: usize,
    pub fixed: usize,
    pub dismissed: usize,
    pub error: Option<String>,
}

fn trimmed(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// The CVEs in `cves` on the CISA list, with the day each was added.
async fn kev_dates(cves: Vec<String>) -> laravel::Result<HashMap<String, Option<Timestamp>>> {
    if cves.is_empty() {
        return Ok(HashMap::new());
    }
    Ok(KevEntry::query()
        .filter(KevEntry::cve_id.is_in(cves))
        .get()
        .await?
        .into_iter()
        .map(|entry| (entry.cve_id.to_uppercase(), entry.added_at))
        .collect())
}

/// Scans one repository. A GitHub failure is recorded on the repository and returned in the
/// outcome; only database errors fail the call.
pub async fn scan_repo(gh: &dyn Gh, repo: &mut Repository) -> laravel::Result<ScanOutcome> {
    let mut outcome = ScanOutcome::default();
    let now = laravel::now().timestamp();
    let baseline = repo.security_scanned_at.is_none();
    let answer = match gh.dependabot_alerts(&repo.full_name()).await {
        Ok(answer) => answer,
        Err(error) => {
            let message = trimmed(&error.to_string(), 500);
            update!(repo {
                security_error_count: repo.security_error_count + 1,
                security_error: Some(message.clone()),
            })
            .await?;
            outcome.error = Some(message);
            return Ok(outcome);
        }
    };
    outcome.coverage = Some(answer.coverage);
    if answer.coverage != Coverage::Github {
        update!(repo {
            security_coverage: Some(answer.coverage),
            security_scanned_at: Some(now),
            security_error_count: 0,
            security_error: None::<String>,
        })
        .await?;
        crate::live::touch(&[TOPIC]).await;
        return Ok(outcome);
    }

    let mut existing: HashMap<(String, String, String), SecurityAlert> = SecurityAlert::query()
        .filter(SecurityAlert::repository_id.eq(repo.id))
        .get()
        .await?
        .into_iter()
        .map(|alert| {
            (
                identity(&alert.canonical_id, &alert.package_name, &alert.manifest_path),
                alert,
            )
        })
        .collect();
    let cves: Vec<String> = answer
        .alerts
        .iter()
        .filter_map(|alert| alert.cve_id.clone())
        .chain(existing.values().filter_map(|alert| alert.cve_id.clone()))
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let kev = kev_dates(cves).await?;

    let mut seen: HashSet<(String, String, String)> = HashSet::new();
    for finding in &answer.alerts {
        let key = identity(&finding.canonical_id, &finding.package, &finding.manifest_path);
        if !seen.insert(key.clone()) {
            continue;
        }
        let listed = finding
            .cve_id
            .as_ref()
            .and_then(|cve| kev.get(&cve.to_uppercase()).copied());
        match existing.get_mut(&key) {
            None => {
                insert(repo.id, finding, listed, now).await?;
                outcome.new += 1;
            }
            Some(row) => {
                if sight(row, finding, listed, now).await? {
                    outcome.reopened += 1;
                }
            }
        }
    }

    // Open here but gone from GitHub's open list: fixed or dismissed there.
    for (key, row) in existing.iter_mut() {
        if seen.contains(key) || row.state != AlertState::Open {
            continue;
        }
        let Some(number) = row.number else {
            continue;
        };
        match gh.dependabot_alert(&repo.full_name(), number as u64).await {
            Ok(None) => {
                resolve_fixed(row, now).await?;
                outcome.fixed += 1;
            }
            Ok(Some(alert)) if alert.state == "fixed" => {
                resolve_fixed(row, now).await?;
                outcome.fixed += 1;
            }
            Ok(Some(alert)) if matches!(alert.state.as_str(), "dismissed" | "auto_dismissed") => {
                let reason = alert.dismissed_reason.unwrap_or(alert.state);
                update!(row {
                    state: AlertState::Dismissed,
                    dismissed_at: Some(row.dismissed_at.unwrap_or(now)),
                    dismiss_reason: Some(trimmed(
                        &format!("Dismissed on GitHub: {}", reason.replace('_', " ")),
                        300
                    )),
                    digest_pending: false,
                })
                .await?;
                outcome.dismissed += 1;
            }
            Ok(Some(_)) => {}
            Err(error) => tracing::warn!(%error, alert = row.id, "couldn't look up a Dependabot alert"),
        }
    }

    update!(repo {
        security_coverage: Some(Coverage::Github),
        security_scanned_at: Some(now),
        security_error_count: 0,
        security_error: None::<String>,
    })
    .await?;
    notify::after_scan(repo, baseline).await?;
    crate::live::touch(&[TOPIC]).await;
    Ok(outcome)
}

async fn insert(
    repository_id: u64,
    finding: &DependabotAlert,
    kev: Option<Option<Timestamp>>,
    now: Timestamp,
) -> laravel::Result<SecurityAlert> {
    let severity = Severity::parse(&finding.severity);
    let references = Json(finding.references.clone());
    create!(SecurityAlert {
        repository_id: repository_id,
        number: Some(finding.number as i32),
        canonical_id: trimmed(&finding.canonical_id, 100),
        cve_id: finding.cve_id.clone(),
        ghsa_id: finding.ghsa_id.clone(),
        ecosystem: trimmed(&finding.ecosystem, 40),
        package_name: finding.package.clone(),
        manifest_path: finding.manifest_path.clone(),
        scope: DependencyScope::parse(&finding.scope),
        severity: severity,
        severity_rank: severity.rank(),
        cvss: finding.cvss,
        cvss_vector: finding.cvss_vector.clone(),
        epss: finding.epss,
        epss_percentile: finding.epss_percentile,
        kev: kev.is_some(),
        kev_added_at: kev.flatten(),
        summary: finding.summary.clone(),
        description: Some(finding.description.clone()).filter(|text| !text.is_empty()),
        vulnerable_range: finding.vulnerable_range.clone(),
        fixed_version: finding.fixed_version.clone(),
        url: finding.url.clone(),
        references: Some(references),
        state: AlertState::Open,
        published_at: finding.published_at,
        first_seen_at: Some(now),
        last_seen_at: Some(now),
    })
    .await
}

/// Refreshes a row Dependabot still reports. Returns whether it reopened.
async fn sight(
    row: &mut SecurityAlert,
    finding: &DependabotAlert,
    kev: Option<Option<Timestamp>>,
    now: Timestamp,
) -> laravel::Result<bool> {
    let severity = Severity::parse(&finding.severity);
    let reopened = row.state != AlertState::Open;
    let mut changes = row
        .update()
        .number(Some(finding.number as i32))
        .cve_id(finding.cve_id.clone())
        .ghsa_id(finding.ghsa_id.clone())
        .scope(DependencyScope::parse(&finding.scope))
        .severity(severity)
        .severity_rank(severity.rank())
        .cvss(finding.cvss)
        .cvss_vector(finding.cvss_vector.clone())
        .epss(finding.epss)
        .epss_percentile(finding.epss_percentile)
        .kev(kev.is_some())
        .kev_added_at(kev.flatten())
        .summary(finding.summary.clone())
        .description(Some(finding.description.clone()).filter(|text| !text.is_empty()))
        .vulnerable_range(finding.vulnerable_range.clone())
        .fixed_version(finding.fixed_version.clone())
        .url(finding.url.clone())
        .references(Some(Json(finding.references.clone())))
        .published_at(finding.published_at)
        .last_seen_at(Some(now));
    if reopened {
        changes = changes
            .state(AlertState::Open)
            .dismissed_at(None::<Timestamp>)
            .dismiss_reason(None::<String>)
            .acknowledged_at(None::<Timestamp>)
            .fixed_at(None::<Timestamp>)
            .notified_level(None::<String>)
            .notified_at(None::<Timestamp>)
            .digest_pending(false);
    }
    changes.await?;
    Ok(reopened)
}

async fn resolve_fixed(row: &mut SecurityAlert, now: Timestamp) -> laravel::Result<()> {
    update!(row {
        state: AlertState::Fixed,
        fixed_at: Some(now),
        digest_pending: false,
    })
    .await
}

/// Which repositories a scan reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Scope {
    /// The stalest few, for the scheduled scan.
    Due,
    /// Every usable repository, for the nightly scan and "Scan all".
    All,
    /// One repository, for "Scan now".
    One(u64),
}

/// Repositories Security watches: enabled, not archived and not disabled on GitHub.
pub async fn watched() -> laravel::Result<Vec<Repository>> {
    let mut repos: Vec<Repository> = Repository::query()
        .filter(Repository::enabled.eq(true))
        .filter(Repository::archived.eq(false))
        .filter(Repository::disabled.eq(false))
        .get()
        .await?;
    // Never scanned first, then the oldest scan.
    repos.sort_by_key(|repo| (repo.security_scanned_at, repo.id));
    Ok(repos)
}

/// Runs a scan. Stops early when GitHub's rate limit runs low. Returns how many repositories
/// were read.
pub async fn scan(gh: &dyn Gh, scope: Scope) -> laravel::Result<usize> {
    if !enabled().await? {
        return Ok(0);
    }
    let config = config();
    let mut repos = watched().await?;
    match scope {
        Scope::Due => repos.truncate(config.repos_per_scan.max(1) as usize),
        Scope::All => {}
        Scope::One(id) => repos.retain(|repo| repo.id == id),
    }
    let mut scanned = 0;
    for (index, repo) in repos.iter_mut().enumerate() {
        if index % RATE_CHECK_EVERY == 0
            && index > 0
            && let Ok(rate) = gh.rate_limit().await
            && rate.core.remaining < config.min_rate_remaining
        {
            tracing::info!(remaining = rate.core.remaining, "security scan stopped: rate limit low");
            break;
        }
        scan_repo(gh, repo).await?;
        scanned += 1;
    }
    Ok(scanned)
}

/// Runs a scan off the request.
#[derive(Queueable)]
pub struct ScanSecurity {
    pub scope: Scope,
}

#[job(unique_for = 30.minutes(), tries = 1, timeout = 50.minutes())]
impl ScanSecurity {
    fn unique_id(&self) -> String {
        match self.scope {
            Scope::Due => "due".into(),
            Scope::All => "all".into(),
            Scope::One(id) => format!("repo-{id}"),
        }
    }

    async fn handle(self) -> laravel::Result<()> {
        let gh = laravel::resolve::<dyn Gh>().await?;
        scan(&*gh, self.scope).await?;
        Ok(())
    }
}

/// The scheduled scan: runs on the cadence from Settings.
pub async fn tick() -> laravel::Result<()> {
    if !enabled().await? {
        return Ok(());
    }
    let minute = i64::from(
        laravel::now()
            .timestamp()
            .to_zoned_datetime(laravel::time::tz::TimeZone::UTC)
            .minute(),
    );
    if minute % cadence().await? != 0 {
        return Ok(());
    }
    ScanSecurity { scope: Scope::Due }.dispatch().await.map(|_| ())
}

/// Live alerts that page and that the owner hasn't acknowledged: the sidebar count.
pub async fn badge() -> laravel::Result<u64> {
    let rules = rules().await?;
    let alerts = SecurityAlert::query()
        .filter(SecurityAlert::state.eq(AlertState::Open))
        .filter(SecurityAlert::dismissed_at.is_null())
        .filter(SecurityAlert::acknowledged_at.is_null())
        .get()
        .await?;
    Ok(alerts
        .iter()
        .filter(|alert| policy::reason(&Facts::from(*alert), &rules).is_some())
        .count() as u64)
}

/// Live, unacknowledged critical and high alerts, and how many are actively exploited, for the
/// Overview.
pub async fn urgent() -> laravel::Result<(u64, u64)> {
    let alerts = SecurityAlert::query()
        .filter(SecurityAlert::state.eq(AlertState::Open))
        .filter(SecurityAlert::dismissed_at.is_null())
        .filter(SecurityAlert::acknowledged_at.is_null())
        .filter(SecurityAlert::scope.ne(DependencyScope::Dev) | SecurityAlert::kev.eq(true))
        .get()
        .await?;
    let urgent = alerts
        .iter()
        .filter(|alert| alert.kev || matches!(alert.severity, Severity::Critical | Severity::High))
        .count() as u64;
    let kev = alerts.iter().filter(|alert| alert.kev).count() as u64;
    Ok((urgent, kev))
}

/// Acknowledges an alert: seen, still open until fixed or dismissed.
pub async fn acknowledge(alert: &mut SecurityAlert) -> laravel::Result<()> {
    update!(alert {
        acknowledged_at: Some(laravel::now().timestamp()),
        digest_pending: false,
    })
    .await
}

/// Dismisses an alert here. It stays dismissed across scans until GitHub fixes or reopens it.
pub async fn dismiss(alert: &mut SecurityAlert, reason: &str) -> laravel::Result<()> {
    update!(alert {
        dismissed_at: Some(laravel::now().timestamp()),
        dismiss_reason: Some(trimmed(reason.trim(), 300)),
        digest_pending: false,
    })
    .await
}

/// Puts a dismissed alert back on the board. It won't page again for a level already announced.
pub async fn restore(alert: &mut SecurityAlert) -> laravel::Result<()> {
    update!(alert {
        dismissed_at: None::<Timestamp>,
        dismiss_reason: None::<String>,
        state: if alert.state == AlertState::Dismissed {
            AlertState::Open
        } else {
            alert.state
        },
    })
    .await
}

/// A repository's coverage in words, for Settings and the board.
pub fn coverage_label(coverage: Option<Coverage>) -> &'static str {
    match coverage {
        Some(Coverage::Github) => "Dependabot",
        Some(Coverage::Disabled) => "Dependabot off",
        Some(Coverage::NoPermission) => "No access",
        Some(Coverage::TokenUnscoped) => "Token lacks a scope",
        None => "Not scanned",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cadences_snap_to_the_menu() {
        assert_eq!(snap(1), 5);
        assert_eq!(snap(15), 15);
        assert_eq!(snap(20), 15);
        assert_eq!(snap(45), 30);
        assert_eq!(snap(500), 60);
    }

    #[test]
    fn identity_ignores_case_but_not_the_manifest() {
        assert_eq!(
            identity("CVE-2025-1", "Lodash", "package-lock.json"),
            identity("cve-2025-1", "lodash", "package-lock.json")
        );
        assert_ne!(
            identity("CVE-2025-1", "lodash", "a/package-lock.json"),
            identity("CVE-2025-1", "lodash", "package-lock.json")
        );
    }
}
