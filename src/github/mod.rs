//! GitHub through the `gh` CLI, behind the [`Gh`] trait. [`cli::Cli`] runs the real binary with
//! argv arrays, never a shell, and sends bodies on stdin; [`fake::FakeGh`] answers from memory in
//! tests. Every result is a typed struct read from `gh`'s JSON by the `parse_*` functions here.
//!
//! The sign-in, scopes and rate limit are probed by a queued job and cached, so no page ever
//! waits on `gh`: pages read [`status`] and ask for a fresh probe with [`refresh_if_stale`].

pub mod cli;
pub mod dependabot;
pub mod fake;

pub use dependabot::{Coverage, DependabotAlert, DependabotAlerts};

use std::fmt;
use std::path::Path;

use async_trait::async_trait;
use laravel::cache;
use laravel::queue::{Queueable, job};
use laravel::time::{Timestamp, ToSpan};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// Scopes a classic token needs: repo for private repositories, workflow to push workflow files
/// and security_events for code scanning alerts.
pub const REQUIRED_SCOPES: &[&str] = &["repo", "workflow", "security_events"];

/// Closes every body Anaya writes, so a later sweep can skip Anaya's own comments.
pub const MARKER: &str = "<!-- anaya -->";

const STATUS_KEY: &str = "github.status";
/// A probe older than this is refreshed the next time a page shows it.
const FRESH_SECONDS: i64 = 300;

/// Why a `gh` call didn't give an answer, in words a page can show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "message", rename_all = "snake_case")]
pub enum GhError {
    /// The binary couldn't be started.
    Missing,
    /// It ran past its time limit.
    TimedOut,
    /// Not signed in, or the token was refused.
    Unauthenticated(String),
    /// GitHub or `gh` refused the call.
    Failed(String),
    /// The answer wasn't what Anaya expected.
    Unreadable(String),
}

impl fmt::Display for GhError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GhError::Missing => f.write_str("The gh CLI isn't installed, or GITHUB_CLI_PATH doesn't point at it."),
            GhError::TimedOut => f.write_str("gh didn't answer in time."),
            GhError::Unauthenticated(message) => write!(f, "gh isn't signed in. {message}"),
            GhError::Failed(message) => f.write_str(message),
            GhError::Unreadable(message) => write!(f, "gh's answer couldn't be read: {message}"),
        }
    }
}

impl std::error::Error for GhError {}

pub type GhResult<T> = Result<T, GhError>;

/// Who `gh` is signed in as. `scopes` is `None` for tokens that don't list scopes, such as
/// fine-grained tokens and GitHub App tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Auth {
    pub login: String,
    pub scopes: Option<Vec<String>>,
}

impl Auth {
    /// The required scopes the token lacks. Empty when the token doesn't list scopes.
    pub fn missing_scopes(&self) -> Vec<String> {
        match &self.scopes {
            Some(scopes) => missing_scopes(scopes),
            None => Vec::new(),
        }
    }
}

/// The required scopes not in `scopes`.
pub fn missing_scopes(scopes: &[String]) -> Vec<String> {
    REQUIRED_SCOPES
        .iter()
        .filter(|required| !scopes.iter().any(|scope| scope == *required))
        .map(|required| (*required).to_owned())
        .collect()
}

/// One rate-limit bucket. `reset` is when it fills again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bucket {
    pub limit: u64,
    pub remaining: u64,
    pub used: u64,
    pub reset: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RateLimit {
    pub core: Bucket,
    pub graphql: Option<Bucket>,
    pub search: Option<Bucket>,
}

/// A repository as GitHub describes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Repo {
    pub owner: String,
    pub name: String,
    pub description: Option<String>,
    pub default_branch: String,
    /// public, private or internal.
    pub visibility: String,
    pub clone_url: Option<String>,
    pub archived: bool,
    pub disabled: bool,
    /// Push, maintain or admin access. Read-only repositories can't take reviews or campaigns.
    pub can_push: bool,
    pub pushed_at: Option<Timestamp>,
}

impl Repo {
    pub fn full_name(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullSummary {
    pub number: u64,
    pub title: String,
    pub author: Option<String>,
    pub head_ref: String,
    /// The head commit, so a new push reads as a new head. Empty when `gh` didn't say.
    pub head_sha: String,
    pub base_ref: String,
    pub draft: bool,
    pub url: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequest {
    pub number: u64,
    pub title: String,
    pub body: String,
    pub author: Option<String>,
    pub head_ref: String,
    pub head_sha: String,
    pub base_ref: String,
    /// OPEN, CLOSED or MERGED.
    pub state: String,
    pub draft: bool,
    pub url: String,
    pub additions: u64,
    pub deletions: u64,
    pub changed_files: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub merged_at: Option<Timestamp>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullFile {
    pub filename: String,
    /// added, modified, removed, renamed and so on.
    pub status: String,
    pub additions: u64,
    pub deletions: u64,
    pub patch: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReviewEvent {
    Comment,
    Approve,
    RequestChanges,
}

/// A comment on one line of the new side of the diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineComment {
    pub path: String,
    pub line: u64,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewReview {
    /// The head the review is about. GitHub refuses the review when the PR has moved on.
    pub commit_id: Option<String>,
    pub event: ReviewEvent,
    pub body: String,
    pub comments: Vec<LineComment>,
}

impl NewReview {
    /// The JSON GitHub's review endpoint takes, with every body signed.
    pub fn payload(&self) -> serde_json::Value {
        let comments: Vec<serde_json::Value> = self
            .comments
            .iter()
            .map(|comment| {
                serde_json::json!({
                    "path": comment.path,
                    "line": comment.line,
                    "side": "RIGHT",
                    "body": signed(&comment.body),
                })
            })
            .collect();
        let mut payload = serde_json::json!({
            "event": self.event,
            "body": signed(&self.body),
            "comments": comments,
        });
        if let Some(sha) = &self.commit_id {
            payload["commit_id"] = serde_json::json!(sha);
        }
        payload
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Issue {
    pub number: u64,
    pub title: String,
    /// OPEN or CLOSED.
    pub state: String,
    pub author: Option<String>,
    pub labels: Vec<String>,
    pub url: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewIssue {
    pub title: String,
    pub body: String,
    pub labels: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowRun {
    pub id: u64,
    pub name: String,
    pub title: String,
    /// queued, in_progress, completed and so on.
    pub status: String,
    /// success, failure, cancelled and so on, once completed.
    pub conclusion: Option<String>,
    pub branch: String,
    pub head_sha: String,
    pub event: String,
    pub url: String,
    pub created_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeScanningAlert {
    pub number: u64,
    pub state: String,
    pub rule: String,
    /// critical, high, medium or low for security rules; error, warning or note otherwise.
    pub severity: Option<String>,
    pub description: String,
    pub path: Option<String>,
    pub line: Option<u64>,
    pub url: String,
    pub created_at: Timestamp,
}

/// Every GitHub call Anaya makes. `repo` is always `owner/name`.
#[async_trait]
pub trait Gh: Send + Sync {
    /// The `gh` version line, such as `2.63.0`.
    async fn version(&self) -> GhResult<String>;
    /// Who the token belongs to and the scopes it carries.
    async fn auth(&self) -> GhResult<Auth>;
    async fn rate_limit(&self) -> GhResult<RateLimit>;
    /// Repositories the account owns, collaborates on or reaches through an organization.
    async fn repos(&self) -> GhResult<Vec<Repo>>;
    async fn repo(&self, repo: &str) -> GhResult<Repo>;
    async fn pull_requests(&self, repo: &str) -> GhResult<Vec<PullSummary>>;
    async fn pull_request(&self, repo: &str, number: u64) -> GhResult<PullRequest>;
    async fn diff(&self, repo: &str, number: u64) -> GhResult<String>;
    async fn pull_files(&self, repo: &str, number: u64) -> GhResult<Vec<PullFile>>;
    /// Posts a comment on a pull request. Returns the comment's URL.
    async fn comment(&self, repo: &str, number: u64, body: &str) -> GhResult<String>;
    /// Posts a review. Returns the review's id.
    async fn review(&self, repo: &str, number: u64, review: &NewReview) -> GhResult<u64>;
    async fn issues(&self, repo: &str) -> GhResult<Vec<Issue>>;
    /// Opens an issue. Returns its URL.
    async fn create_issue(&self, repo: &str, issue: &NewIssue) -> GhResult<String>;
    /// Comments on an issue. Returns the comment's URL.
    async fn comment_on_issue(&self, repo: &str, number: u64, body: &str) -> GhResult<String>;
    async fn workflow_runs(&self, repo: &str) -> GhResult<Vec<WorkflowRun>>;
    async fn code_scanning_alerts(&self, repo: &str) -> GhResult<Vec<CodeScanningAlert>>;
    /// Every open Dependabot alert, or the coverage that explains why none can be read.
    async fn dependabot_alerts(&self, repo: &str) -> GhResult<DependabotAlerts>;
    /// One Dependabot alert by number. `None` when GitHub no longer has it.
    async fn dependabot_alert(&self, repo: &str, number: u64) -> GhResult<Option<DependabotAlert>>;
    /// One issue with its body and comments.
    async fn issue(&self, repo: &str, number: u64) -> GhResult<IssueDetail>;
    /// Open issues assigned to the signed-in account, in every repository.
    async fn assigned_issues(&self) -> GhResult<Vec<AssignedIssue>>;
    /// Closes an issue.
    async fn close_issue(&self, repo: &str, number: u64) -> GhResult<()>;
    /// Makes `branch` at the head of `from`. A branch that already exists is left as it is.
    async fn create_branch(&self, repo: &str, branch: &str, from: &str) -> GhResult<()>;
    /// Opens a pull request, or finds the open one for the same head.
    async fn open_pull_request(&self, repo: &str, pull: &NewPull) -> GhResult<PullRef>;
    /// Merges a pull request only while its head is still `head_sha`. Returns the merge commit.
    async fn merge_pull_request(&self, repo: &str, number: u64, head_sha: &str) -> GhResult<String>;
    /// Reviews, unresolved review threads and comments on a pull request.
    async fn pull_feedback(&self, repo: &str, number: u64) -> GhResult<Vec<PullFeedback>>;
    async fn resolve_thread(&self, thread_id: &str) -> GhResult<()>;
    /// Fetches `branch` from GitHub into the local checkout, under `refs/anaya/lanes/`, and
    /// returns its head. Git runs on Anaya's host with gh's credentials; hooks never run.
    async fn fetch_branch(&self, repo: &str, checkout: &Path, branch: &str) -> GhResult<String>;
    /// Pushes `sha` from the local checkout to `branch` on GitHub, replacing what is there.
    /// Only a mission task's own branch, never a default or feature branch, is pushed this way.
    async fn push_branch(&self, repo: &str, checkout: &Path, sha: &str, branch: &str) -> GhResult<()>;
}

/// The local ref a fetched lane branch lands on.
pub fn lane_ref(branch: &str) -> String {
    format!("refs/anaya/lanes/{branch}")
}

/// Whether a branch is one Anaya may force-push: a mission task's branch, `...-t{number}`.
pub fn is_task_branch(branch: &str) -> bool {
    branch.rsplit_once("-t").is_some_and(|(stem, number)| {
        !stem.is_empty() && !number.is_empty() && number.chars().all(|c| c.is_ascii_digit())
    })
}

/// The body with Anaya's marker at the end, once.
pub fn signed(body: &str) -> String {
    let body = body.trim_end();
    if body.ends_with(MARKER) {
        body.to_owned()
    } else {
        format!("{body}\n\n{MARKER}")
    }
}

/// Whether a body was written by Anaya.
pub fn is_ours(body: &str) -> bool {
    body.contains(MARKER)
}

/// Whether `text` is a safe `owner/name`: two parts of letters, digits, `.`, `_` and `-`, neither
/// starting with `-` or `.`, so it can never be read as a flag or a path.
pub fn is_repo_name(text: &str) -> bool {
    let Some((owner, name)) = text.split_once('/') else {
        return false;
    };
    [owner, name].iter().all(|part| {
        !part.is_empty()
            && part.len() <= 100
            && !part.starts_with(['-', '.'])
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    })
}

/// Reads `owner/name` from what the owner typed: `owner/name`, a GitHub URL, or a clone URL.
pub fn parse_repo_name(input: &str) -> Option<String> {
    let text = input.trim();
    let text = text
        .strip_prefix("https://github.com/")
        .or_else(|| text.strip_prefix("http://github.com/"))
        .or_else(|| text.strip_prefix("github.com/"))
        .or_else(|| text.strip_prefix("git@github.com:"))
        .unwrap_or(text);
    let mut parts = text.trim_end_matches('/').split('/');
    let owner = parts.next()?;
    let name = parts.next()?;
    let name = name.strip_suffix(".git").unwrap_or(name);
    let full = format!("{owner}/{name}");
    is_repo_name(&full).then_some(full)
}

/// A pull request or issue URL as `(owner/name, number)`.
pub fn parse_url(url: &str, kind: &str) -> Option<(String, u64)> {
    let rest = url
        .trim()
        .strip_prefix("https://github.com/")
        .or_else(|| url.trim().strip_prefix("http://github.com/"))?;
    let parts: Vec<&str> = rest.trim_end_matches('/').split('/').collect();
    let [owner, name, found, number] = parts.as_slice() else {
        return None;
    };
    let full = format!("{owner}/{name}");
    if *found != kind || !is_repo_name(&full) {
        return None;
    }
    Some((full, number.parse().ok()?))
}

fn unreadable(error: impl fmt::Display) -> GhError {
    GhError::Unreadable(error.to_string())
}

fn read<T: DeserializeOwned>(text: &str) -> GhResult<T> {
    serde_json::from_str(text.trim()).map_err(unreadable)
}

/// Reads `gh api --paginate` output: one JSON array per page, back to back.
fn read_pages<T: DeserializeOwned>(text: &str) -> GhResult<Vec<T>> {
    let mut all = Vec::new();
    for page in serde_json::Deserializer::from_str(text).into_iter::<Vec<T>>() {
        all.extend(page.map_err(unreadable)?);
    }
    Ok(all)
}

#[derive(Deserialize)]
struct Login {
    login: String,
}

/// Reads `gh api -i user`: the status line, the headers, a blank line, then the body.
pub fn parse_auth(text: &str) -> GhResult<Auth> {
    let text = text.replace("\r\n", "\n");
    let (head, body) = text.split_once("\n\n").unwrap_or(("", text.as_str()));
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok());
    if matches!(status, Some(401 | 403)) {
        return Err(GhError::Unauthenticated("GitHub refused the token.".into()));
    }
    let scopes = head.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.trim().eq_ignore_ascii_case("x-oauth-scopes").then(|| {
            value
                .split(',')
                .map(str::trim)
                .filter(|scope| !scope.is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
    });
    let login: Login = read(body)?;
    Ok(Auth {
        login: login.login,
        scopes,
    })
}

#[derive(Deserialize)]
struct RawBucket {
    limit: u64,
    remaining: u64,
    #[serde(default)]
    used: u64,
    reset: i64,
}

impl RawBucket {
    fn typed(self) -> GhResult<Bucket> {
        Ok(Bucket {
            limit: self.limit,
            remaining: self.remaining,
            used: self.used,
            reset: Timestamp::from_second(self.reset).map_err(unreadable)?,
        })
    }
}

#[derive(Deserialize)]
struct RawResources {
    core: RawBucket,
    graphql: Option<RawBucket>,
    search: Option<RawBucket>,
}

#[derive(Deserialize)]
struct RawRateLimit {
    resources: RawResources,
}

/// Reads `gh api rate_limit`.
pub fn parse_rate_limit(text: &str) -> GhResult<RateLimit> {
    let raw: RawRateLimit = read(text)?;
    Ok(RateLimit {
        core: raw.resources.core.typed()?,
        graphql: raw.resources.graphql.map(RawBucket::typed).transpose()?,
        search: raw.resources.search.map(RawBucket::typed).transpose()?,
    })
}

#[derive(Deserialize, Default)]
struct RawPermissions {
    #[serde(default)]
    admin: bool,
    #[serde(default)]
    maintain: bool,
    #[serde(default)]
    push: bool,
}

#[derive(Deserialize)]
struct RawRepo {
    owner: Login,
    name: String,
    description: Option<String>,
    default_branch: Option<String>,
    visibility: Option<String>,
    #[serde(default)]
    private: bool,
    clone_url: Option<String>,
    #[serde(default)]
    archived: bool,
    #[serde(default)]
    disabled: bool,
    permissions: Option<RawPermissions>,
    pushed_at: Option<Timestamp>,
}

impl From<RawRepo> for Repo {
    fn from(raw: RawRepo) -> Self {
        let permissions = raw.permissions.unwrap_or_default();
        let visibility = raw
            .visibility
            .unwrap_or_else(|| if raw.private { "private" } else { "public" }.to_owned());
        Repo {
            owner: raw.owner.login,
            name: raw.name,
            description: raw.description.filter(|text| !text.trim().is_empty()),
            default_branch: raw.default_branch.unwrap_or_else(|| "main".to_owned()),
            visibility,
            clone_url: raw.clone_url,
            archived: raw.archived,
            disabled: raw.disabled,
            can_push: permissions.push || permissions.maintain || permissions.admin,
            pushed_at: raw.pushed_at,
        }
    }
}

/// Reads `gh api repos/{owner}/{name}`.
pub fn parse_repo(text: &str) -> GhResult<Repo> {
    read::<RawRepo>(text).map(Repo::from)
}

/// Reads `gh api --paginate user/repos`.
pub fn parse_repos(text: &str) -> GhResult<Vec<Repo>> {
    Ok(read_pages::<RawRepo>(text)?.into_iter().map(Repo::from).collect())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPull {
    number: u64,
    title: String,
    #[serde(default)]
    body: String,
    author: Option<Login>,
    head_ref_name: String,
    #[serde(default)]
    head_ref_oid: String,
    base_ref_name: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    is_draft: bool,
    url: String,
    #[serde(default)]
    additions: u64,
    #[serde(default)]
    deletions: u64,
    #[serde(default)]
    changed_files: u64,
    created_at: Timestamp,
    updated_at: Timestamp,
    merged_at: Option<Timestamp>,
}

/// Reads `gh pr list --json`.
pub fn parse_pull_requests(text: &str) -> GhResult<Vec<PullSummary>> {
    Ok(read::<Vec<RawPull>>(text)?
        .into_iter()
        .map(|raw| PullSummary {
            number: raw.number,
            title: raw.title,
            author: raw.author.map(|author| author.login),
            head_ref: raw.head_ref_name,
            head_sha: raw.head_ref_oid,
            base_ref: raw.base_ref_name,
            draft: raw.is_draft,
            url: raw.url,
            created_at: raw.created_at,
            updated_at: raw.updated_at,
        })
        .collect())
}

/// Reads `gh pr view --json`.
pub fn parse_pull_request(text: &str) -> GhResult<PullRequest> {
    let raw: RawPull = read(text)?;
    Ok(PullRequest {
        number: raw.number,
        title: raw.title,
        body: raw.body,
        author: raw.author.map(|author| author.login),
        head_ref: raw.head_ref_name,
        head_sha: raw.head_ref_oid,
        base_ref: raw.base_ref_name,
        state: raw.state,
        draft: raw.is_draft,
        url: raw.url,
        additions: raw.additions,
        deletions: raw.deletions,
        changed_files: raw.changed_files,
        created_at: raw.created_at,
        updated_at: raw.updated_at,
        merged_at: raw.merged_at,
    })
}

/// Reads `gh api --paginate repos/{repo}/pulls/{n}/files`.
pub fn parse_pull_files(text: &str) -> GhResult<Vec<PullFile>> {
    read_pages(text)
}

#[derive(Deserialize)]
struct Id {
    id: u64,
}

/// Reads the id from a JSON answer, such as a posted review.
pub fn parse_id(text: &str) -> GhResult<u64> {
    read::<Id>(text).map(|id| id.id)
}

#[derive(Deserialize)]
struct RawLabel {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawIssue {
    number: u64,
    title: String,
    state: String,
    author: Option<Login>,
    #[serde(default)]
    labels: Vec<RawLabel>,
    url: String,
    created_at: Timestamp,
    updated_at: Timestamp,
}

/// Reads `gh issue list --json`.
pub fn parse_issues(text: &str) -> GhResult<Vec<Issue>> {
    Ok(read::<Vec<RawIssue>>(text)?
        .into_iter()
        .map(|raw| Issue {
            number: raw.number,
            title: raw.title,
            state: raw.state,
            author: raw.author.map(|author| author.login),
            labels: raw.labels.into_iter().map(|label| label.name).collect(),
            url: raw.url,
            created_at: raw.created_at,
            updated_at: raw.updated_at,
        })
        .collect())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRun {
    database_id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    display_title: String,
    status: String,
    conclusion: Option<String>,
    #[serde(default)]
    head_branch: String,
    #[serde(default)]
    head_sha: String,
    #[serde(default)]
    event: String,
    url: String,
    created_at: Timestamp,
}

/// Reads `gh run list --json`.
pub fn parse_workflow_runs(text: &str) -> GhResult<Vec<WorkflowRun>> {
    Ok(read::<Vec<RawRun>>(text)?
        .into_iter()
        .map(|raw| WorkflowRun {
            id: raw.database_id,
            name: raw.name,
            title: raw.display_title,
            status: raw.status,
            conclusion: raw.conclusion.filter(|conclusion| !conclusion.is_empty()),
            branch: raw.head_branch,
            head_sha: raw.head_sha,
            event: raw.event,
            url: raw.url,
            created_at: raw.created_at,
        })
        .collect())
}

#[derive(Deserialize)]
struct RawRule {
    id: Option<String>,
    severity: Option<String>,
    security_severity_level: Option<String>,
    #[serde(default)]
    description: String,
}

#[derive(Deserialize)]
struct RawLocation {
    path: Option<String>,
    start_line: Option<u64>,
}

#[derive(Deserialize)]
struct RawInstance {
    location: Option<RawLocation>,
}

#[derive(Deserialize)]
struct RawAlert {
    number: u64,
    state: String,
    rule: RawRule,
    most_recent_instance: Option<RawInstance>,
    html_url: String,
    created_at: Timestamp,
}

/// Reads `gh api --paginate repos/{repo}/code-scanning/alerts`.
pub fn parse_code_scanning_alerts(text: &str) -> GhResult<Vec<CodeScanningAlert>> {
    Ok(read_pages::<RawAlert>(text)?
        .into_iter()
        .map(|raw| {
            let location = raw.most_recent_instance.and_then(|instance| instance.location);
            CodeScanningAlert {
                number: raw.number,
                state: raw.state,
                rule: raw.rule.id.unwrap_or_default(),
                severity: raw.rule.security_severity_level.or(raw.rule.severity),
                description: raw.rule.description,
                path: location.as_ref().and_then(|location| location.path.clone()),
                line: location.and_then(|location| location.start_line),
                url: raw.html_url,
                created_at: raw.created_at,
            }
        })
        .collect())
}

/// Reads `gh --version`: `gh version 2.63.0 (2024-11-27)` reads as `2.63.0`.
pub fn parse_version(text: &str) -> GhResult<String> {
    text.lines()
        .next()
        .and_then(|line| line.strip_prefix("gh version "))
        .and_then(|rest| rest.split_whitespace().next())
        .map(str::to_owned)
        .ok_or_else(|| unreadable("no version line"))
}

/// What the last probe found. Cached, so pages never wait on `gh`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub checked_at: Timestamp,
    pub version: Option<String>,
    pub login: Option<String>,
    /// `None` when the token doesn't list scopes.
    pub scopes: Option<Vec<String>>,
    pub missing_scopes: Vec<String>,
    pub rate: Option<RateLimit>,
    pub error: Option<String>,
    /// Whether the token comes from `GITHUB_TOKEN` rather than `gh`'s own sign-in.
    pub token_from_env: bool,
}

impl Status {
    pub fn is_fresh(&self, now: Timestamp) -> bool {
        now.duration_since(self.checked_at).as_secs() < FRESH_SECONDS
    }
}

/// The last probe, if any.
pub async fn status() -> Option<Status> {
    cache::get::<Status>(STATUS_KEY).await.ok().flatten()
}

/// The signed-in login from the last probe.
pub async fn login() -> Option<String> {
    status().await.and_then(|status| status.login)
}

/// Asks `gh` who it is, which scopes it has and how much rate limit is left, and caches it.
pub async fn probe(gh: &dyn Gh) -> Status {
    let token_from_env = laravel::config()
        .section::<crate::config::github::Github>()
        .token()
        .is_some();
    let mut status = Status {
        checked_at: laravel::now().timestamp(),
        version: None,
        login: None,
        scopes: None,
        missing_scopes: Vec::new(),
        rate: None,
        error: None,
        token_from_env,
    };
    match gh.version().await {
        Ok(version) => status.version = Some(version),
        Err(error) => status.error = Some(error.to_string()),
    }
    if status.error.is_none() {
        match gh.auth().await {
            Ok(auth) => {
                status.missing_scopes = auth.missing_scopes();
                status.login = Some(auth.login);
                status.scopes = auth.scopes;
            }
            Err(error) => status.error = Some(error.to_string()),
        }
    }
    if status.login.is_some() {
        status.rate = gh.rate_limit().await.ok();
    }
    if let Err(error) = cache::put(STATUS_KEY, &status, 7.days()).await {
        tracing::warn!(%error, "couldn't cache the GitHub status");
    }
    status
}

/// Queues a probe when the cached one is missing or older than five minutes.
pub async fn refresh_if_stale() -> laravel::Result<()> {
    let fresh = status()
        .await
        .is_some_and(|status| status.is_fresh(laravel::now().timestamp()));
    if !fresh {
        ProbeGithub.dispatch().await?;
    }
    Ok(())
}

/// Probes `gh` off the request.
#[derive(Queueable)]
pub struct ProbeGithub;

#[job(unique_for = 2.minutes(), tries = 1, timeout = 3.minutes())]
impl ProbeGithub {
    async fn handle(self) -> laravel::Result<()> {
        let gh = laravel::resolve::<dyn Gh>().await?;
        probe(&*gh).await;
        Ok(())
    }
}

/// An issue as a campaign reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueDetail {
    pub number: u64,
    pub title: String,
    pub body: String,
    /// OPEN or CLOSED.
    pub state: String,
    pub labels: Vec<String>,
    pub url: String,
    pub comments: Vec<IssueComment>,
    pub updated_at: Timestamp,
}

impl IssueDetail {
    pub fn is_closed(&self) -> bool {
        self.state.eq_ignore_ascii_case("closed")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueComment {
    pub author: Option<String>,
    pub body: String,
}

/// An issue assigned to the account, with the repository it lives in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssignedIssue {
    pub repo: String,
    pub issue: Issue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPull {
    pub head: String,
    pub base: String,
    pub title: String,
    pub body: String,
    pub draft: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRef {
    pub number: u64,
    pub url: String,
}

/// One piece of reviewer feedback. `source` is review, thread or comment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullFeedback {
    pub source: String,
    pub id: String,
    pub thread_id: Option<String>,
    pub author: Option<String>,
    pub body: String,
    pub path: Option<String>,
    pub line: Option<u64>,
    pub url: Option<String>,
}

#[derive(Deserialize)]
struct RawComment {
    author: Option<Login>,
    #[serde(default)]
    body: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawIssueDetail {
    number: u64,
    title: String,
    #[serde(default)]
    body: String,
    state: String,
    #[serde(default)]
    labels: Vec<RawLabel>,
    url: String,
    #[serde(default)]
    comments: Vec<RawComment>,
    updated_at: Timestamp,
}

/// Reads `gh issue view --json`.
pub fn parse_issue_detail(text: &str) -> GhResult<IssueDetail> {
    let raw: RawIssueDetail = read(text)?;
    Ok(IssueDetail {
        number: raw.number,
        title: raw.title,
        body: raw.body,
        state: raw.state,
        labels: raw.labels.into_iter().map(|label| label.name).collect(),
        url: raw.url,
        comments: raw
            .comments
            .into_iter()
            .map(|comment| IssueComment {
                author: comment.author.map(|author| author.login),
                body: comment.body,
            })
            .collect(),
        updated_at: raw.updated_at,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRepoName {
    name_with_owner: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAssigned {
    #[serde(flatten)]
    issue: RawIssue,
    repository: RawRepoName,
}

/// Reads `gh search issues --json`.
pub fn parse_assigned_issues(text: &str) -> GhResult<Vec<AssignedIssue>> {
    Ok(read::<Vec<RawAssigned>>(text)?
        .into_iter()
        .filter(|raw| is_repo_name(&raw.repository.name_with_owner))
        .map(|raw| AssignedIssue {
            repo: raw.repository.name_with_owner,
            issue: Issue {
                number: raw.issue.number,
                title: raw.issue.title,
                state: raw.issue.state,
                author: raw.issue.author.map(|author| author.login),
                labels: raw.issue.labels.into_iter().map(|label| label.name).collect(),
                url: raw.issue.url,
                created_at: raw.issue.created_at,
                updated_at: raw.issue.updated_at,
            },
        })
        .collect())
}

/// Reads the number from a pull request URL.
pub fn pull_ref(url: &str) -> GhResult<PullRef> {
    let url = url.trim();
    let (_, number) = parse_url(url, "pull").ok_or_else(|| unreadable(format!("not a pull request URL: {url}")))?;
    Ok(PullRef {
        number,
        url: url.to_owned(),
    })
}

#[derive(Deserialize)]
struct RawUser {
    login: String,
}

#[derive(Deserialize)]
struct RawReview {
    id: u64,
    user: Option<RawUser>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
}

#[derive(Deserialize)]
struct RawIssueNote {
    id: u64,
    user: Option<RawUser>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
}

/// Reads `gh api --paginate repos/{repo}/pulls/{n}/reviews`: reviews with words in them.
pub fn parse_review_feedback(text: &str) -> GhResult<Vec<PullFeedback>> {
    Ok(read_pages::<RawReview>(text)?
        .into_iter()
        .filter_map(|raw| {
            let body = raw.body.unwrap_or_default();
            (!body.trim().is_empty()).then(|| PullFeedback {
                source: "review".into(),
                id: raw.id.to_string(),
                thread_id: None,
                author: raw.user.map(|user| user.login),
                body,
                path: None,
                line: None,
                url: raw.html_url,
            })
        })
        .collect())
}

/// Reads `gh api --paginate repos/{repo}/issues/{n}/comments`.
pub fn parse_comment_feedback(text: &str) -> GhResult<Vec<PullFeedback>> {
    Ok(read_pages::<RawIssueNote>(text)?
        .into_iter()
        .map(|raw| PullFeedback {
            source: "comment".into(),
            id: raw.id.to_string(),
            thread_id: None,
            author: raw.user.map(|user| user.login),
            body: raw.body.unwrap_or_default(),
            path: None,
            line: None,
            url: raw.html_url,
        })
        .collect())
}

/// Reads the review threads GraphQL answer: the first comment of each unresolved thread.
pub fn parse_thread_feedback(text: &str) -> GhResult<Vec<PullFeedback>> {
    let value: serde_json::Value = read(text)?;
    let threads = value
        .pointer("/data/repository/pullRequest/reviewThreads/nodes")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();
    Ok(threads
        .iter()
        .filter(|thread| thread.get("isResolved").and_then(serde_json::Value::as_bool) != Some(true))
        .filter_map(|thread| {
            let comment = thread.pointer("/comments/nodes/0")?;
            let text = |key: &str| comment.get(key).and_then(serde_json::Value::as_str).map(str::to_owned);
            Some(PullFeedback {
                source: "thread".into(),
                id: comment.get("databaseId")?.as_u64()?.to_string(),
                thread_id: thread.get("id").and_then(serde_json::Value::as_str).map(str::to_owned),
                author: comment
                    .pointer("/author/login")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned),
                body: text("body").unwrap_or_default(),
                path: text("path"),
                line: comment.get("line").and_then(serde_json::Value::as_u64),
                url: text("url"),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests;
