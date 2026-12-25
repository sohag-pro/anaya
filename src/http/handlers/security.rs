//! The Security screens: the board of vulnerable dependencies by repository and severity, one
//! repository's alerts with their advisories, and the Security settings with coverage.

use std::collections::BTreeMap;

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};

use crate::github;
use crate::models::{AlertState, DependencyScope, Repository, SecurityAlert, Severity};
use crate::security::{self, ScanSecurity, Scope};
use crate::settings;

/// Alerts per page on a repository's screen.
const PAGE: u64 = 20;
/// Repositories listed under "Also matching" while searching.
const ALSO_MAX: usize = 12;

/// Where an alert stands, as the screens show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Open,
    Acknowledged,
    Dismissed,
    Fixed,
}

impl Status {
    fn of(alert: &SecurityAlert) -> Status {
        if alert.state == AlertState::Fixed {
            Status::Fixed
        } else if alert.dismissed_at.is_some() || alert.state == AlertState::Dismissed {
            Status::Dismissed
        } else if alert.acknowledged_at.is_some() {
            Status::Acknowledged
        } else {
            Status::Open
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Status::Open => "open",
            Status::Acknowledged => "acknowledged",
            Status::Dismissed => "dismissed",
            Status::Fixed => "fixed",
        }
    }
}

#[laravel::query]
pub struct BoardQuery {
    state: Option<String>,
    severity: Option<String>,
    scope: Option<String>,
    kev: Option<String>,
    q: Option<String>,
    page: Option<u64>,
    alert: Option<u64>,
}

/// The filters a screen applies, read leniently from the URL.
#[derive(Debug, Clone)]
struct Filters {
    /// open (live, acknowledged included), acknowledged, dismissed or fixed.
    state: &'static str,
    severities: Vec<Severity>,
    scope: Option<DependencyScope>,
    kev: bool,
    search: String,
}

impl Filters {
    fn read(query: &BoardQuery) -> Filters {
        let state = match query.state.as_deref() {
            Some("acknowledged") => "acknowledged",
            Some("dismissed") => "dismissed",
            Some("fixed") => "fixed",
            _ => "open",
        };
        let severities = query
            .severity
            .as_deref()
            .map(security::policy::parse_severities)
            .unwrap_or_default();
        let scope = match query.scope.as_deref() {
            Some("runtime") => Some(DependencyScope::Runtime),
            Some("dev") => Some(DependencyScope::Dev),
            Some("ci") => Some(DependencyScope::Ci),
            Some("unknown") => Some(DependencyScope::Unknown),
            _ => None,
        };
        Filters {
            state,
            severities,
            scope,
            kev: matches!(query.kev.as_deref(), Some("1" | "true")),
            search: query
                .q
                .as_deref()
                .unwrap_or_default()
                .trim()
                .chars()
                .take(100)
                .collect(),
        }
    }

    fn matches(&self, alert: &SecurityAlert) -> bool {
        let status = Status::of(alert);
        let state = match self.state {
            "acknowledged" => status == Status::Acknowledged,
            "dismissed" => status == Status::Dismissed,
            "fixed" => status == Status::Fixed,
            _ => matches!(status, Status::Open | Status::Acknowledged),
        };
        state
            && (self.severities.is_empty() || self.severities.contains(&alert.severity))
            && self.scope.is_none_or(|scope| alert.scope == scope)
            && (!self.kev || alert.kev)
    }

    fn json(&self) -> Value {
        json!({
            "state": self.state,
            "severities": self.severities.iter().map(|severity| severity.as_str()).collect::<Vec<_>>(),
            "scope": self.scope,
            "kev": self.kev,
            "q": self.search,
        })
    }

    /// Whether the search matches the repository: a substring of the owner or the name, or with
    /// a `/`, each half on its side.
    fn finds(&self, repo: &Repository) -> bool {
        repo_matches(&self.search, &repo.owner, &repo.name)
    }
}

fn repo_matches(search: &str, owner: &str, name: &str) -> bool {
    let search = search.to_lowercase();
    if search.is_empty() {
        return true;
    }
    let (owner, name) = (owner.to_lowercase(), name.to_lowercase());
    match search.split_once('/') {
        Some((left, right)) => owner.contains(left.trim()) && name.contains(right.trim()),
        None => owner.contains(&search) || name.contains(&search),
    }
}

/// Alerts in the state the filter asks for. Open and acknowledged come from the live index.
async fn load(state: &str, repository_id: Option<u64>) -> laravel::Result<Vec<SecurityAlert>> {
    let mut query = SecurityAlert::query();
    if let Some(id) = repository_id {
        query = query.filter(SecurityAlert::repository_id.eq(id));
    }
    query = match state {
        "fixed" => query.filter(SecurityAlert::state.eq(AlertState::Fixed)),
        "dismissed" => query.filter(
            SecurityAlert::state.eq(AlertState::Dismissed)
                | (SecurityAlert::state.eq(AlertState::Open) & SecurityAlert::dismissed_at.is_not_null()),
        ),
        _ => query
            .filter(SecurityAlert::state.eq(AlertState::Open))
            .filter(SecurityAlert::dismissed_at.is_null()),
    };
    query.get().await
}

fn counts<'a>(alerts: impl IntoIterator<Item = &'a SecurityAlert>) -> Value {
    let mut by: BTreeMap<&'static str, u64> = Severity::ALL.iter().map(|severity| (severity.as_str(), 0)).collect();
    let mut kev = 0;
    let mut total = 0;
    for alert in alerts {
        *by.entry(alert.severity.as_str()).or_default() += 1;
        kev += u64::from(alert.kev);
        total += 1;
    }
    json!({
        "critical": by["critical"],
        "high": by["high"],
        "medium": by["medium"],
        "low": by["low"],
        "unknown": by["unknown"],
        "kev": kev,
        "total": total,
    })
}

fn repo_json(repo: &Repository) -> Value {
    json!({
        "id": repo.id,
        "owner": repo.owner,
        "name": repo.name,
        "fullName": repo.full_name(),
        "url": format!("https://github.com/{}", repo.full_name()),
        "coverage": repo.security_coverage,
        "coverageLabel": security::coverage_label(repo.security_coverage),
        "scannedAt": repo.security_scanned_at,
        "errorCount": repo.security_error_count,
        "error": repo.security_error,
    })
}

/// The links an alert's sheet offers: the GitHub alert, the advisory, the CVE record and the
/// advisory's own references. https only.
fn links(alert: &SecurityAlert) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let mut push = |label: &str, href: String| {
        if href.starts_with("https://") && !out.iter().any(|link| link["href"] == href) {
            out.push(json!({ "label": label, "href": href }));
        }
    };
    if let Some(url) = &alert.url {
        push("Dependabot alert", url.clone());
    }
    if let Some(ghsa) = &alert.ghsa_id {
        push("GitHub advisory", format!("https://github.com/advisories/{ghsa}"));
    }
    if let Some(cve) = &alert.cve_id {
        push("CVE record", format!("https://nvd.nist.gov/vuln/detail/{cve}"));
    }
    if let Some(references) = &alert.references {
        for url in references.iter() {
            push("Reference", url.clone());
        }
    }
    out
}

fn alert_json(alert: &SecurityAlert) -> Value {
    json!({
        "id": alert.id,
        "repositoryId": alert.repository_id,
        "canonicalId": alert.canonical_id,
        "cveId": alert.cve_id,
        "ghsaId": alert.ghsa_id,
        "package": alert.package_name,
        "ecosystem": alert.ecosystem,
        "manifestPath": alert.manifest_path,
        "scope": alert.scope,
        "severity": alert.severity,
        "cvss": alert.cvss,
        "cvssVector": alert.cvss_vector,
        "epss": alert.epss,
        "epssPercentile": alert.epss_percentile,
        "kev": alert.kev,
        "kevAddedAt": alert.kev_added_at,
        "summary": alert.summary,
        "description": alert.description,
        "vulnerableRange": alert.vulnerable_range,
        "fixedVersion": alert.fixed_version,
        "status": Status::of(alert).as_str(),
        "dismissReason": alert.dismiss_reason,
        "acknowledgedAt": alert.acknowledged_at,
        "dismissedAt": alert.dismissed_at,
        "fixedAt": alert.fixed_at,
        "firstSeenAt": alert.first_seen_at,
        "lastSeenAt": alert.last_seen_at,
        "publishedAt": alert.published_at,
        "links": links(alert),
    })
}

/// Exploited first, then the most severe, then the newest.
fn sort(alerts: &mut [SecurityAlert]) {
    alerts.sort_by(|a, b| {
        b.kev
            .cmp(&a.kev)
            .then(b.severity_rank.cmp(&a.severity_rank))
            .then(b.cvss.unwrap_or(0.0).total_cmp(&a.cvss.unwrap_or(0.0)))
            .then(b.first_seen_at.cmp(&a.first_seen_at))
            .then(b.id.cmp(&a.id))
    });
}

/// What the screens say about `gh`, from the last probe only.
async fn github_problem() -> laravel::Result<Option<String>> {
    github::refresh_if_stale().await?;
    Ok(github::status().await.and_then(|status| status.error))
}

/// `GET /security`.
pub async fn index(Query(query): Query<BoardQuery>) -> laravel::Result<Page> {
    let filters = Filters::read(&query);
    let repos = security::watched().await?;
    let live = load("open", None).await?;
    let alerts = if filters.state == "open" || filters.state == "acknowledged" {
        live.clone()
    } else {
        load(filters.state, None).await?
    };
    let mut by_repo: BTreeMap<u64, Vec<&SecurityAlert>> = BTreeMap::new();
    for alert in alerts.iter().filter(|alert| filters.matches(alert)) {
        by_repo.entry(alert.repository_id).or_default().push(alert);
    }

    let mut cards: Vec<(u64, u64, Value)> = Vec::new();
    let mut also: Vec<Value> = Vec::new();
    for repo in repos.iter().filter(|repo| filters.finds(repo)) {
        match by_repo.get(&repo.id) {
            Some(found) => {
                let kev = found.iter().filter(|alert| alert.kev).count() as u64;
                let last_seen = found.iter().filter_map(|alert| alert.last_seen_at).max();
                let mut card = repo_json(repo);
                card["counts"] = counts(found.iter().copied());
                card["lastSeenAt"] = json!(last_seen);
                cards.push((kev, found.len() as u64, card));
            }
            None if !filters.search.is_empty() && also.len() < ALSO_MAX => also.push(repo_json(repo)),
            None => {}
        }
    }
    cards.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then(b.1.cmp(&a.1))
            .then(a.2["fullName"].as_str().cmp(&b.2["fullName"].as_str()))
    });

    let mut coverage: BTreeMap<&'static str, u64> = BTreeMap::new();
    for repo in &repos {
        let key = match repo.security_coverage {
            Some(coverage) => match coverage {
                github::Coverage::Github => "github",
                github::Coverage::Disabled => "disabled",
                github::Coverage::NoPermission => "no_permission",
                github::Coverage::TokenUnscoped => "token_unscoped",
            },
            None => "unscanned",
        };
        *coverage.entry(key).or_default() += 1;
    }

    Ok(inertia::render(
        "Security/Index",
        props! {
            enabled => security::enabled().await?,
            filters => filters.json(),
            strip => counts(&live),
            coverage => coverage,
            watched => repos.len(),
            repositories => cards.into_iter().map(|(_, _, card)| card).collect::<Vec<_>>(),
            alsoMatching => also,
            lastScanAt => repos.iter().filter_map(|repo| repo.security_scanned_at).max(),
            githubError => github_problem().await?,
        },
    ))
}

async fn found_repo(id: u64) -> laravel::Result<Repository> {
    match Repository::find(id).await? {
        Some(repo) => Ok(repo),
        None => laravel::abort!(404),
    }
}

async fn found_alert(id: u64) -> laravel::Result<SecurityAlert> {
    match SecurityAlert::find(id).await? {
        Some(alert) => Ok(alert),
        None => laravel::abort!(404),
    }
}

/// `GET /security/{id}`: one repository's alerts.
pub async fn show(Params(id): Params<u64>, Query(query): Query<BoardQuery>) -> laravel::Result<Page> {
    let repo = found_repo(id).await?;
    let filters = Filters::read(&query);
    let live = load("open", Some(repo.id)).await?;
    let mut alerts: Vec<SecurityAlert> = if filters.state == "open" || filters.state == "acknowledged" {
        live.clone()
    } else {
        load(filters.state, Some(repo.id)).await?
    };
    alerts.retain(|alert| filters.matches(alert));
    sort(&mut alerts);
    let total = alerts.len() as u64;
    let pages = total.div_ceil(PAGE).max(1);
    let page = query.page.unwrap_or(1).clamp(1, pages);
    let shown: Vec<Value> = alerts
        .iter()
        .skip(((page - 1) * PAGE) as usize)
        .take(PAGE as usize)
        .map(alert_json)
        .collect();
    let opened = match query.alert {
        Some(alert_id) => SecurityAlert::find(alert_id)
            .await?
            .filter(|alert| alert.repository_id == repo.id)
            .map(|alert| alert_json(&alert)),
        None => None,
    };
    Ok(inertia::render(
        "Security/Show",
        props! {
            repository => repo_json(&repo),
            filters => filters.json(),
            strip => counts(&live),
            alerts => shown,
            total => total,
            page => page,
            pages => pages,
            opened => opened,
            githubError => github_problem().await?,
        },
    ))
}

/// `POST /security/{id}/scan`: scans one repository now.
pub async fn scan(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let repo = found_repo(id).await?;
    if !security::enabled().await? {
        return Ok(Redirect::back().with("error", "Security scans are off. Turn them on in Settings."));
    }
    let message = match (ScanSecurity {
        scope: Scope::One(repo.id),
    })
    .dispatch()
    .await?
    {
        Some(_) => format!("Scanning {}. Alerts update when the scan lands.", repo.full_name()),
        None => format!("A scan of {} is already queued.", repo.full_name()),
    };
    Ok(Redirect::back().with("status", message))
}

/// `POST /settings/vulnerabilities/scan`: scans every watched repository.
pub async fn scan_all() -> laravel::Result<Redirect> {
    if !security::enabled().await? {
        return Ok(Redirect::back().with("error", "Security scans are off. Turn them on first."));
    }
    let message = match (ScanSecurity { scope: Scope::All }).dispatch().await? {
        Some(_) => "Scanning every watched repository. New alerts page as usual.",
        None => "A full scan is already queued.",
    };
    Ok(Redirect::back().with("status", message))
}

/// `POST /security/{id}/acknowledge`: acknowledges every open alert of a repository.
pub async fn acknowledge_all(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let repo = found_repo(id).await?;
    let mut count = 0;
    for mut alert in load("open", Some(repo.id)).await? {
        if alert.acknowledged_at.is_none() {
            security::acknowledge(&mut alert).await?;
            count += 1;
        }
    }
    let message = match count {
        0 => format!("Nothing open to acknowledge in {}.", repo.full_name()),
        1 => format!("Acknowledged 1 alert in {}.", repo.full_name()),
        n => format!("Acknowledged {n} alerts in {}.", repo.full_name()),
    };
    Ok(Redirect::back().with("status", message))
}

/// `POST /security/alerts/{id}/acknowledge`.
pub async fn acknowledge(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let mut alert = found_alert(id).await?;
    if !alert.is_live() {
        return Ok(Redirect::back().with("error", format!("{} isn't open.", alert.canonical_id)));
    }
    security::acknowledge(&mut alert).await?;
    Ok(Redirect::back().with("status", format!("{} acknowledged.", alert.canonical_id)))
}

#[laravel::input]
#[validate(authenticated)]
pub struct DismissForm {
    #[validate(
        required.message("Say why, such as \"only used in development tooling\"."),
        max_length(200).message("Keep it to 200 characters or fewer.")
    )]
    reason: String,
}

/// `POST /security/alerts/{id}/dismiss`: silences an alert everywhere, with a reason.
pub async fn dismiss(Params(id): Params<u64>, form: ValidRequest<DismissForm>) -> laravel::Result<Redirect> {
    let mut alert = found_alert(id).await?;
    if alert.state == AlertState::Fixed {
        return Ok(Redirect::back().with("error", format!("{} is already fixed.", alert.canonical_id)));
    }
    security::dismiss(&mut alert, &form.reason).await?;
    Ok(Redirect::back().with("status", format!("{} dismissed.", alert.canonical_id)))
}

/// `POST /security/alerts/{id}/restore`: puts a dismissed alert back on the board.
pub async fn restore(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let mut alert = found_alert(id).await?;
    if Status::of(&alert) != Status::Dismissed {
        return Ok(Redirect::back().with("error", format!("{} isn't dismissed.", alert.canonical_id)));
    }
    security::restore(&mut alert).await?;
    Ok(Redirect::back().with("status", format!("{} is back on the board.", alert.canonical_id)))
}

/// `GET /settings/vulnerabilities`.
pub async fn settings() -> laravel::Result<Page> {
    let repos = security::watched().await?;
    let live = load("open", None).await?;
    let mut open: BTreeMap<u64, u64> = BTreeMap::new();
    for alert in &live {
        *open.entry(alert.repository_id).or_default() += 1;
    }
    let mut rows: Vec<Value> = repos
        .iter()
        .map(|repo| {
            let mut row = repo_json(repo);
            row["open"] = json!(open.get(&repo.id).copied().unwrap_or(0));
            row
        })
        .collect();
    rows.sort_by(|a, b| a["fullName"].as_str().cmp(&b["fullName"].as_str()));
    Ok(inertia::render(
        "Settings/Vulnerabilities",
        props! {
            values => settings::section("vulnerabilities").await?,
            timezone => settings::get_str("general.timezone").await?,
            repositories => rows,
            githubError => github_problem().await?,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_matches_owner_name_or_both_halves() {
        assert!(repo_matches("", "example-org", "example-app"));
        assert!(repo_matches("APP", "example-org", "example-app"));
        assert!(repo_matches("org", "example-org", "example-app"));
        assert!(repo_matches("org/app", "example-org", "example-app"));
        assert!(!repo_matches("org/api", "example-org", "example-app"));
        assert!(!repo_matches("docs", "example-org", "example-app"));
    }
}
