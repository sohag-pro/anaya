//! Dependabot alerts: the typed answer, the parsers for `gh api -i` output and the coverage rules
//! that decide what a refusal means. A refusal on the first page says whether the repository has
//! Dependabot on and whether the token may read it; rate limits and other failures are errors,
//! never a coverage downgrade.

use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{GhError, GhResult, unreadable};

/// The most pages one scan reads, at 100 alerts a page.
pub const MAX_PAGES: usize = 50;
/// The API version the Dependabot endpoints are called with.
pub const API_VERSION: &str = "X-GitHub-Api-Version: 2022-11-28";
const MAX_REFERENCES: usize = 15;
const MAX_DESCRIPTION: usize = 6_000;

/// Whether Anaya can read a repository's Dependabot alerts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Coverage {
    /// Alerts are on and readable.
    Github,
    /// Dependabot alerts are turned off on the repository.
    Disabled,
    /// The token can't read the alerts.
    NoPermission,
    /// A classic token without the scope the endpoint needs.
    TokenUnscoped,
}

/// One Dependabot alert, read into the shape Security stores.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DependabotAlert {
    pub number: u64,
    /// open, fixed, dismissed or auto_dismissed.
    pub state: String,
    /// The first CVE id, else the GHSA id, else the alert number.
    pub canonical_id: String,
    pub cve_id: Option<String>,
    pub ghsa_id: Option<String>,
    pub summary: String,
    pub description: String,
    /// critical, high, medium, low or unknown.
    pub severity: String,
    pub cvss: Option<f64>,
    pub cvss_vector: Option<String>,
    /// The chance of exploitation in the next 30 days, 0 to 1.
    pub epss: Option<f64>,
    pub epss_percentile: Option<f64>,
    /// Lower case, such as npm, composer or actions.
    pub ecosystem: String,
    pub package: String,
    pub manifest_path: String,
    /// runtime, dev, ci or unknown.
    pub scope: String,
    pub vulnerable_range: Option<String>,
    pub fixed_version: Option<String>,
    /// The alert on GitHub. https only.
    pub url: Option<String>,
    /// The advisory's references. https only.
    pub references: Vec<String>,
    pub dismissed_reason: Option<String>,
    pub published_at: Option<Timestamp>,
}

/// Every open alert of a repository, or why there are none to read.
#[derive(Debug, Clone, PartialEq)]
pub struct DependabotAlerts {
    pub coverage: Coverage,
    pub alerts: Vec<DependabotAlert>,
}

impl DependabotAlerts {
    pub fn open(alerts: Vec<DependabotAlert>) -> Self {
        Self {
            coverage: Coverage::Github,
            alerts,
        }
    }

    pub fn unreadable(coverage: Coverage) -> Self {
        Self {
            coverage,
            alerts: Vec::new(),
        }
    }
}

/// An HTTP answer as `gh api -i` prints it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    fn message(&self) -> String {
        serde_json::from_str::<Value>(&self.body)
            .ok()
            .and_then(|json| json.get("message").and_then(Value::as_str).map(str::to_owned))
            .unwrap_or_else(|| self.body.clone())
    }
}

/// Reads `gh api -i` output: the status line, the headers, a blank line, then the body. A
/// redirect or `100 Continue` block before the final answer is skipped.
pub fn parse_response(text: &str) -> GhResult<Response> {
    let mut text = text.replace("\r\n", "\n");
    loop {
        let (head, body) = text
            .split_once("\n\n")
            .map(|(head, body)| (head.to_owned(), body.to_owned()))
            .unwrap_or_else(|| (text.clone(), String::new()));
        let mut lines = head.lines();
        let status = lines
            .next()
            .filter(|line| line.starts_with("HTTP/"))
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|code| code.parse::<u16>().ok())
            .ok_or_else(|| unreadable("no HTTP status line"))?;
        if body.starts_with("HTTP/") && (status == 100 || (300..400).contains(&status)) {
            text = body;
            continue;
        }
        let headers = lines
            .filter_map(|line| {
                let (name, value) = line.split_once(':')?;
                Some((name.trim().to_owned(), value.trim().to_owned()))
            })
            .collect();
        return Ok(Response {
            status,
            headers,
            body: body.trim().to_owned(),
        });
    }
}

fn scope_list(header: &str) -> Vec<String> {
    header
        .split(',')
        .map(str::trim)
        .filter(|scope| !scope.is_empty())
        .map(str::to_owned)
        .collect()
}

/// What a first-page answer says about coverage. A 2xx is [`Coverage::Github`]; a refusal that
/// names the repository setting or the token's reach is the matching coverage; rate limits and
/// any other status are errors so a busy hour never reads as "turned off".
pub fn classify(response: &Response) -> GhResult<Coverage> {
    if response.ok() {
        return Ok(Coverage::Github);
    }
    let status = response.status;
    if !matches!(status, 403 | 404 | 429) {
        return Err(GhError::Failed(format!("Dependabot alerts failed with HTTP {status}.")));
    }
    let message = response.message();
    let rate_limited = status == 429
        || (status == 403
            && (response.header("x-ratelimit-remaining") == Some("0")
                || response.header("retry-after").is_some()
                || message.to_lowercase().contains("rate limit")));
    if rate_limited {
        return Err(GhError::Failed(format!(
            "GitHub's rate limit stopped the Dependabot read (HTTP {status})."
        )));
    }
    if message.to_lowercase().contains("disabled") {
        return Ok(Coverage::Disabled);
    }
    if status == 403
        && let Some(scopes) = response.header("x-oauth-scopes")
    {
        let token = scope_list(scopes);
        let lacks = match response.header("x-accepted-oauth-scopes") {
            Some(accepted) => !scope_list(accepted).iter().any(|scope| token.contains(scope)),
            None => !token.iter().any(|scope| scope == "security_events" || scope == "repo"),
        };
        if lacks {
            return Ok(Coverage::TokenUnscoped);
        }
    }
    Ok(Coverage::NoPermission)
}

/// The `rel="next"` page from a Link header, as a path `gh api` takes.
pub fn next_page(link: Option<&str>) -> Option<String> {
    link?.split(',').find_map(|part| {
        let (target, params) = part.split_once(';')?;
        let is_next = params
            .split(';')
            .any(|param| matches!(param.trim(), "rel=\"next\"" | "rel=next"));
        if !is_next {
            return None;
        }
        let url = target.trim().strip_prefix('<')?.strip_suffix('>')?;
        let path = url.strip_prefix("https://api.github.com/").unwrap_or(url);
        (!path.is_empty() && !path.starts_with("http")).then(|| path.to_owned())
    })
}

/// One page of alerts: the coverage on page one, the alerts and the next page.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub coverage: Coverage,
    pub alerts: Vec<DependabotAlert>,
    pub next: Option<String>,
}

/// Reads one `gh api -i repos/{repo}/dependabot/alerts` page. Only the first page may decide
/// coverage; a refusal on a later page fails the scan.
pub fn parse_alerts_page(text: &str, first: bool) -> GhResult<Page> {
    let response = parse_response(text)?;
    if !response.ok() {
        if !first {
            return Err(GhError::Failed(format!(
                "A later page of Dependabot alerts failed with HTTP {}.",
                response.status
            )));
        }
        return Ok(Page {
            coverage: classify(&response)?,
            alerts: Vec::new(),
            next: None,
        });
    }
    let raw: Vec<RawAlert> = serde_json::from_str(&response.body).map_err(unreadable)?;
    Ok(Page {
        coverage: Coverage::Github,
        alerts: raw.into_iter().map(DependabotAlert::from).collect(),
        next: next_page(response.header("link")),
    })
}

/// Reads `gh api -i repos/{repo}/dependabot/alerts/{n}`. `None` when GitHub no longer has it.
pub fn parse_alert(text: &str) -> GhResult<Option<DependabotAlert>> {
    let response = parse_response(text)?;
    if response.status == 404 {
        return Ok(None);
    }
    if !response.ok() {
        return Err(GhError::Failed(format!(
            "The Dependabot alert couldn't be read (HTTP {}).",
            response.status
        )));
    }
    let raw: RawAlert = serde_json::from_str(&response.body).map_err(unreadable)?;
    Ok(Some(raw.into()))
}

fn is_cve(id: &str) -> bool {
    let Some(rest) = id.strip_prefix("CVE-") else {
        return false;
    };
    let Some((year, number)) = rest.split_once('-') else {
        return false;
    };
    year.len() == 4
        && year.chars().all(|c| c.is_ascii_digit())
        && !number.is_empty()
        && number.chars().all(|c| c.is_ascii_digit())
}

fn is_ghsa(id: &str) -> bool {
    id.strip_prefix("GHSA-").is_some_and(|rest| {
        let parts: Vec<&str> = rest.split('-').collect();
        parts.len() == 3
            && parts
                .iter()
                .all(|part| part.len() == 4 && part.chars().all(|c| c.is_ascii_alphanumeric()))
    })
}

/// The id an alert is known by: the first CVE, else the first GHSA id, else `fallback`.
pub fn canonical_id(ids: &[&str], fallback: &str) -> (String, Option<String>, Option<String>) {
    let cve = ids.iter().find(|id| is_cve(id)).map(|id| (*id).to_owned());
    let ghsa = ids.iter().find(|id| is_ghsa(id)).map(|id| (*id).to_owned());
    let canonical = cve
        .clone()
        .or_else(|| ghsa.clone())
        .unwrap_or_else(|| fallback.to_owned());
    (canonical, cve, ghsa)
}

fn https(url: Option<String>) -> Option<String> {
    url.filter(|url| url.starts_with("https://"))
}

fn number(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

/// GitHub sends EPSS as an object or as a one-item list, and the percentile as a number or text.
fn epss(value: Option<&Value>) -> (Option<f64>, Option<f64>) {
    let entry = match value {
        Some(Value::Array(items)) => items.first(),
        Some(object @ Value::Object(_)) => Some(object),
        _ => None,
    };
    match entry {
        Some(entry) => (
            number(entry.get("percentage")).filter(|n| (0.0..=1.0).contains(n)),
            number(entry.get("percentile")).filter(|n| (0.0..=1.0).contains(n)),
        ),
        None => (None, None),
    }
}

fn scope(ecosystem: &str, scope: Option<&str>) -> &'static str {
    if ecosystem == "actions" {
        return "ci";
    }
    match scope {
        Some("development") => "dev",
        Some("runtime") => "runtime",
        _ => "unknown",
    }
}

#[derive(Deserialize, Default)]
struct RawPackage {
    #[serde(default)]
    ecosystem: String,
    #[serde(default)]
    name: String,
}

#[derive(Deserialize, Default)]
struct RawDependency {
    #[serde(default)]
    package: RawPackage,
    #[serde(default)]
    manifest_path: String,
    scope: Option<String>,
}

#[derive(Deserialize, Default)]
struct RawCvss {
    score: Option<f64>,
    vector_string: Option<String>,
}

#[derive(Deserialize)]
struct RawReference {
    url: Option<String>,
}

#[derive(Deserialize)]
struct RawIdentifier {
    value: Option<String>,
}

#[derive(Deserialize, Default)]
struct RawAdvisory {
    ghsa_id: Option<String>,
    cve_id: Option<String>,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    description: String,
    severity: Option<String>,
    #[serde(default)]
    cvss: RawCvss,
    epss: Option<Value>,
    #[serde(default)]
    identifiers: Vec<RawIdentifier>,
    #[serde(default)]
    references: Vec<RawReference>,
    published_at: Option<Timestamp>,
}

#[derive(Deserialize)]
struct RawPatched {
    identifier: Option<String>,
}

#[derive(Deserialize, Default)]
struct RawVulnerability {
    vulnerable_version_range: Option<String>,
    first_patched_version: Option<RawPatched>,
}

#[derive(Deserialize)]
struct RawAlert {
    number: u64,
    state: String,
    #[serde(default)]
    dependency: RawDependency,
    #[serde(default)]
    security_advisory: RawAdvisory,
    #[serde(default)]
    security_vulnerability: RawVulnerability,
    html_url: Option<String>,
    dismissed_reason: Option<String>,
}

fn clip(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect()
}

impl From<RawAlert> for DependabotAlert {
    fn from(raw: RawAlert) -> Self {
        let advisory = raw.security_advisory;
        let ecosystem = raw.dependency.package.ecosystem.to_lowercase();
        let mut ids: Vec<String> = advisory.cve_id.iter().chain(advisory.ghsa_id.iter()).cloned().collect();
        ids.extend(
            advisory
                .identifiers
                .into_iter()
                .filter_map(|identifier| identifier.value),
        );
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        let (canonical_id, cve_id, ghsa_id) = canonical_id(&ids, &format!("DEPENDABOT-{}", raw.number));
        let severity = advisory.severity.unwrap_or_default().to_lowercase();
        let severity = match severity.as_str() {
            "critical" | "high" | "medium" | "low" => severity,
            "moderate" => "medium".to_owned(),
            _ => "unknown".to_owned(),
        };
        let (epss, epss_percentile) = epss(advisory.epss.as_ref());
        let mut references: Vec<String> = Vec::new();
        for url in advisory
            .references
            .into_iter()
            .filter_map(|reference| https(reference.url))
        {
            if !references.contains(&url) && references.len() < MAX_REFERENCES {
                references.push(url);
            }
        }
        DependabotAlert {
            number: raw.number,
            state: raw.state,
            canonical_id,
            cve_id,
            ghsa_id,
            summary: clip(&advisory.summary, 500),
            description: clip(&advisory.description, MAX_DESCRIPTION),
            severity,
            cvss: advisory.cvss.score.filter(|score| *score > 0.0),
            cvss_vector: advisory.cvss.vector_string.filter(|vector| !vector.is_empty()),
            epss,
            epss_percentile,
            scope: scope(&ecosystem, raw.dependency.scope.as_deref()).to_owned(),
            ecosystem,
            package: clip(&raw.dependency.package.name, 200),
            manifest_path: clip(&raw.dependency.manifest_path, 300),
            vulnerable_range: raw
                .security_vulnerability
                .vulnerable_version_range
                .filter(|range| !range.is_empty()),
            fixed_version: raw
                .security_vulnerability
                .first_patched_version
                .and_then(|patched| patched.identifier)
                .filter(|version| !version.is_empty()),
            url: https(raw.html_url),
            references,
            dismissed_reason: raw.dismissed_reason.filter(|reason| !reason.is_empty()),
            published_at: advisory.published_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALERTS: &str = r#"[
      {"number":12,"state":"open",
       "dependency":{"package":{"ecosystem":"composer","name":"example/http-kernel"},
         "manifest_path":"composer.lock","scope":"runtime"},
       "security_advisory":{"ghsa_id":"GHSA-aaaa-bbbb-cccc","cve_id":"CVE-2024-50340",
         "summary":"Request smuggling in the kernel","description":"Long text.","severity":"high",
         "cvss":{"score":8.8,"vector_string":"CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:H"},
         "epss":[{"percentage":0.1234,"percentile":"0.97"}],
         "references":[{"url":"https://example.com/advisory"},{"url":"http://insecure.example.com"},
           {"url":"https://example.com/advisory"}],
         "published_at":"2026-11-02T10:00:00Z"},
       "security_vulnerability":{"vulnerable_version_range":"< 6.4.14",
         "first_patched_version":{"identifier":"6.4.14"}},
       "html_url":"https://github.com/example-org/example-app/security/dependabot/12",
       "dismissed_reason":null},
      {"number":7,"state":"open",
       "dependency":{"package":{"ecosystem":"actions","name":"example/changed-files"},
         "manifest_path":".github/workflows/ci.yml","scope":"runtime"},
       "security_advisory":{"ghsa_id":"GHSA-mrrh-fwg8-r2c3","cve_id":null,"summary":"Leaks secrets",
         "severity":"moderate","cvss":{"score":0},"epss":{"percentage":0.002,"percentile":0.4}},
       "security_vulnerability":{"vulnerable_version_range":"< 46.0.1","first_patched_version":null},
       "html_url":"http://example.com/not-https"},
      {"number":3,"state":"open",
       "dependency":{"package":{"ecosystem":"npm","name":"left-pad"},"manifest_path":"package-lock.json",
         "scope":"development"},
       "security_advisory":{"severity":"weird"}}
    ]"#;

    fn page(status: &str, headers: &str, body: &str) -> String {
        format!("HTTP/2.0 {status}\r\n{headers}\r\n\r\n{body}")
    }

    #[test]
    fn an_alert_reads_its_advisory_package_and_fix() {
        let text = page(
            "200 OK",
            "Content-Type: application/json\r\nLink: <https://api.github.com/repositories/1/dependabot/alerts?per_page=100&after=abc>; rel=\"next\"",
            ALERTS,
        );
        let page = parse_alerts_page(&text, true).unwrap();
        assert_eq!(page.coverage, Coverage::Github);
        assert_eq!(
            page.next.as_deref(),
            Some("repositories/1/dependabot/alerts?per_page=100&after=abc")
        );
        let first = &page.alerts[0];
        assert_eq!(first.canonical_id, "CVE-2024-50340");
        assert_eq!(first.ghsa_id.as_deref(), Some("GHSA-aaaa-bbbb-cccc"));
        assert_eq!(first.severity, "high");
        assert_eq!(first.cvss, Some(8.8));
        assert_eq!(first.epss, Some(0.1234));
        assert_eq!(first.epss_percentile, Some(0.97));
        assert_eq!(first.scope, "runtime");
        assert_eq!(first.ecosystem, "composer");
        assert_eq!(first.fixed_version.as_deref(), Some("6.4.14"));
        assert_eq!(first.vulnerable_range.as_deref(), Some("< 6.4.14"));
        assert_eq!(first.references, vec!["https://example.com/advisory".to_owned()]);
        assert!(first.url.as_deref().unwrap().starts_with("https://github.com/"));
        assert_eq!(first.published_at.unwrap().to_string(), "2026-11-02T10:00:00Z");
    }

    #[test]
    fn odd_values_fall_back_to_safe_defaults() {
        let page = parse_alerts_page(&page("200 OK", "X: y", ALERTS), true).unwrap();
        let action = &page.alerts[1];
        assert_eq!(action.canonical_id, "GHSA-mrrh-fwg8-r2c3");
        assert_eq!(action.cve_id, None);
        assert_eq!(action.severity, "medium", "moderate reads as medium");
        assert_eq!(action.scope, "ci", "actions always run in CI");
        assert_eq!(action.cvss, None, "a zero score is no score");
        assert_eq!(action.epss, Some(0.002));
        assert_eq!(action.fixed_version, None);
        assert_eq!(action.url, None, "only https links are kept");
        let bare = &page.alerts[2];
        assert_eq!(bare.canonical_id, "DEPENDABOT-3");
        assert_eq!(bare.severity, "unknown");
        assert_eq!(bare.scope, "dev");
        assert_eq!(page.next, None);
    }

    #[test]
    fn the_canonical_id_prefers_a_cve() {
        let (id, cve, ghsa) = canonical_id(&["GHSA-aaaa-bbbb-cccc", "CVE-2025-1234"], "x");
        assert_eq!(
            (id.as_str(), cve.as_deref(), ghsa.as_deref()),
            ("CVE-2025-1234", Some("CVE-2025-1234"), Some("GHSA-aaaa-bbbb-cccc"))
        );
        assert_eq!(canonical_id(&["CVE-25-1", "GHSA-bad"], "x").0, "x");
    }

    fn refused(status: &str, headers: &str, message: &str) -> GhResult<Coverage> {
        classify(&parse_response(&page(status, headers, &format!("{{\"message\":\"{message}\"}}"))).unwrap())
    }

    #[test]
    fn refusals_map_to_coverage() {
        assert_eq!(
            refused(
                "403 Forbidden",
                "X-OAuth-Scopes: repo",
                "Dependabot alerts are disabled for this repository."
            ),
            Ok(Coverage::Disabled)
        );
        assert_eq!(
            refused(
                "403 Forbidden",
                "X-OAuth-Scopes: gist, read:org",
                "Resource not accessible"
            ),
            Ok(Coverage::TokenUnscoped)
        );
        assert_eq!(
            refused(
                "403 Forbidden",
                "X-OAuth-Scopes: public_repo\r\nX-Accepted-OAuth-Scopes: repo, security_events",
                "Resource not accessible"
            ),
            Ok(Coverage::TokenUnscoped)
        );
        assert_eq!(
            refused("403 Forbidden", "X-OAuth-Scopes: repo", "Resource not accessible"),
            Ok(Coverage::NoPermission)
        );
        assert_eq!(
            refused("403 Forbidden", "", "Resource not accessible by personal access token"),
            Ok(Coverage::NoPermission),
            "fine-grained tokens send no scopes"
        );
        assert_eq!(refused("404 Not Found", "", "Not Found"), Ok(Coverage::NoPermission));
    }

    #[test]
    fn rate_limits_and_server_errors_never_downgrade_coverage() {
        assert!(refused("429 Too Many Requests", "", "slow down").is_err());
        assert!(refused("403 Forbidden", "X-RateLimit-Remaining: 0", "Forbidden").is_err());
        assert!(refused("403 Forbidden", "Retry-After: 60", "Forbidden").is_err());
        assert!(refused("403 Forbidden", "", "API rate limit exceeded").is_err());
        assert!(refused("502 Bad Gateway", "", "oops").is_err());
    }

    #[test]
    fn a_later_page_refusal_fails_the_scan() {
        let text = page("403 Forbidden", "", "{\"message\":\"disabled\"}");
        assert_eq!(parse_alerts_page(&text, true).unwrap().coverage, Coverage::Disabled);
        assert!(parse_alerts_page(&text, false).is_err());
    }

    #[test]
    fn a_single_alert_that_is_gone_reads_as_none() {
        assert_eq!(parse_alert(&page("404 Not Found", "", "{}")).unwrap(), None);
        let one = r#"{"number":4,"state":"dismissed","dismissed_reason":"tolerable_risk",
            "security_advisory":{"cve_id":"CVE-2025-0001","severity":"low"}}"#;
        let alert = parse_alert(&page("200 OK", "", one)).unwrap().unwrap();
        assert_eq!(alert.state, "dismissed");
        assert_eq!(alert.dismissed_reason.as_deref(), Some("tolerable_risk"));
        assert!(parse_alert(&page("500 Internal Server Error", "", "{}")).is_err());
    }

    #[test]
    fn headers_after_a_redirect_are_the_final_ones() {
        let text = "HTTP/1.1 302 Found\nLocation: x\n\nHTTP/2.0 200 OK\nLink: <https://api.github.com/a?after=1>; rel=\"next\"\n\n[]";
        let page = parse_alerts_page(text, true).unwrap();
        assert_eq!(page.next.as_deref(), Some("a?after=1"));
        assert!(parse_response("not http").is_err());
    }

    #[test]
    fn only_the_next_link_is_followed() {
        let link =
            "<https://api.github.com/x?before=1>; rel=\"prev\", <https://api.github.com/x?after=2>; rel=\"next\"";
        assert_eq!(next_page(Some(link)).as_deref(), Some("x?after=2"));
        assert_eq!(next_page(Some("<https://evil.example.com/x>; rel=\"next\"")), None);
        assert_eq!(next_page(None), None);
    }
}
