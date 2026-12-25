//! An in-memory GitHub for tests: set what it answers, then read back what was written.

use std::sync::Mutex;

use async_trait::async_trait;
use laravel::time::Timestamp;

use super::*;

/// What a write sent: the call, the repository, the number and the body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub call: &'static str,
    pub repo: String,
    pub number: Option<u64>,
    pub body: String,
}

struct State {
    version: GhResult<String>,
    auth: GhResult<Auth>,
    rate: GhResult<RateLimit>,
    repos: GhResult<Vec<Repo>>,
    pulls: Vec<(String, PullRequest)>,
    issues: Vec<(String, Issue)>,
    runs: Vec<(String, WorkflowRun)>,
    alerts: Vec<(String, CodeScanningAlert)>,
    dependabot: Vec<(String, GhResult<DependabotAlerts>)>,
    dependabot_single: Vec<(String, DependabotAlert)>,
    diffs: Vec<(String, u64, String)>,
    files: Vec<(String, u64, Vec<PullFile>)>,
    refuse_reviews: Option<GhError>,
    refuse_pulls: Vec<(String, GhError)>,
    written: Vec<Written>,
    calls: Vec<String>,
    issue_details: Vec<(String, IssueDetail)>,
    assigned: Vec<AssignedIssue>,
    branches: Vec<(String, String)>,
    opened: Vec<(String, NewPull, PullRef)>,
    refuse_merges: Option<GhError>,
    feedback: Vec<(String, u64, Vec<PullFeedback>)>,
    resolved: Vec<String>,
    fetches: Vec<(String, String)>,
    fetched: Vec<(String, GhResult<String>)>,
    pushes: Vec<(String, String, String)>,
    refuse_pushes: Option<GhError>,
}

pub struct FakeGh {
    state: Mutex<State>,
}

impl Default for FakeGh {
    fn default() -> Self {
        Self::new()
    }
}

/// A full rate-limit bucket that fills an hour after the Unix epoch.
pub fn bucket(limit: u64, remaining: u64) -> Bucket {
    Bucket {
        limit,
        remaining,
        used: limit - remaining,
        reset: Timestamp::from_second(3_600).expect("valid"),
    }
}

/// A repository with push access, as GitHub would describe it.
pub fn repo(full_name: &str, visibility: &str) -> Repo {
    let (owner, name) = full_name.split_once('/').expect("owner/name");
    Repo {
        owner: owner.to_owned(),
        name: name.to_owned(),
        description: None,
        default_branch: "main".to_owned(),
        visibility: visibility.to_owned(),
        clone_url: Some(format!("https://github.com/{full_name}.git")),
        archived: false,
        disabled: false,
        can_push: true,
        pushed_at: None,
    }
}

/// An open runtime Dependabot alert on `package` in `package-lock.json`, with a fix released.
pub fn dependabot_alert(number: u64, cve: &str, package: &str, severity: &str) -> DependabotAlert {
    DependabotAlert {
        number,
        state: "open".into(),
        canonical_id: cve.to_owned(),
        cve_id: cve.starts_with("CVE-").then(|| cve.to_owned()),
        ghsa_id: None,
        summary: format!("{package} vulnerability"),
        description: String::new(),
        severity: severity.to_owned(),
        cvss: None,
        cvss_vector: None,
        epss: None,
        epss_percentile: None,
        ecosystem: "npm".into(),
        package: package.to_owned(),
        manifest_path: "package-lock.json".into(),
        scope: "runtime".into(),
        vulnerable_range: Some("< 2.0.0".into()),
        fixed_version: Some("2.0.0".into()),
        url: Some(format!(
            "https://github.com/example-org/example-app/security/dependabot/{number}"
        )),
        references: Vec::new(),
        dismissed_reason: None,
        published_at: None,
    }
}

impl FakeGh {
    /// Signed in as `octo-example` with every required scope, and no repositories.
    pub fn new() -> Self {
        Self {
            state: Mutex::new(State {
                version: Ok("2.63.0".into()),
                auth: Ok(Auth {
                    login: "octo-example".into(),
                    scopes: Some(REQUIRED_SCOPES.iter().map(|scope| (*scope).to_owned()).collect()),
                }),
                rate: Ok(RateLimit {
                    core: bucket(5_000, 4_990),
                    graphql: Some(bucket(5_000, 5_000)),
                    search: Some(bucket(30, 30)),
                }),
                repos: Ok(Vec::new()),
                pulls: Vec::new(),
                issues: Vec::new(),
                runs: Vec::new(),
                alerts: Vec::new(),
                dependabot: Vec::new(),
                dependabot_single: Vec::new(),
                diffs: Vec::new(),
                files: Vec::new(),
                refuse_reviews: None,
                refuse_pulls: Vec::new(),
                written: Vec::new(),
                calls: Vec::new(),
                issue_details: Vec::new(),
                assigned: Vec::new(),
                branches: Vec::new(),
                opened: Vec::new(),
                refuse_merges: None,
                feedback: Vec::new(),
                resolved: Vec::new(),
                fetches: Vec::new(),
                fetched: Vec::new(),
                pushes: Vec::new(),
                refuse_pushes: None,
            }),
        }
    }

    /// What fetching `branch` answers: its head, or an error.
    pub fn set_fetched(&self, branch: &str, answer: GhResult<String>) {
        self.with(|state| state.fetched.push((branch.to_owned(), answer)));
    }

    /// Every branch fetched: repository and branch.
    pub fn fetches(&self) -> Vec<(String, String)> {
        self.with(|state| state.fetches.clone())
    }

    /// Every push: repository, branch and commit.
    pub fn pushes(&self) -> Vec<(String, String, String)> {
        self.with(|state| state.pushes.clone())
    }

    pub fn refuse_pushes(&self, error: Option<GhError>) {
        self.with(|state| state.refuse_pushes = error);
    }

    fn with<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        change(&mut self.state.lock().expect("fake gh lock"))
    }

    pub fn set_version(&self, version: GhResult<String>) {
        self.with(|state| state.version = version);
    }

    pub fn set_auth(&self, auth: GhResult<Auth>) {
        self.with(|state| state.auth = auth);
    }

    pub fn set_rate_limit(&self, rate: GhResult<RateLimit>) {
        self.with(|state| state.rate = rate);
    }

    pub fn set_repos(&self, repos: GhResult<Vec<Repo>>) {
        self.with(|state| state.repos = repos);
    }

    pub fn add_pull_request(&self, repo: &str, pull: PullRequest) {
        self.with(|state| state.pulls.push((repo.to_owned(), pull)));
    }

    /// Replaces a pull request already added, as a new push or a close would.
    pub fn update_pull_request(&self, repo: &str, pull: PullRequest) {
        self.with(|state| {
            state
                .pulls
                .retain(|(found, known)| !(found == repo && known.number == pull.number));
            state.pulls.push((repo.to_owned(), pull));
        });
    }

    /// Makes the open pull request list of `repo` fail with this error, or work again with `None`.
    pub fn refuse_pull_requests(&self, repo: &str, error: Option<GhError>) {
        self.with(|state| {
            state.refuse_pulls.retain(|(found, _)| found != repo);
            if let Some(error) = error {
                state.refuse_pulls.push((repo.to_owned(), error));
            }
        });
    }

    pub fn add_issue(&self, repo: &str, issue: Issue) {
        self.with(|state| state.issues.push((repo.to_owned(), issue)));
    }

    pub fn add_workflow_run(&self, repo: &str, run: WorkflowRun) {
        self.with(|state| state.runs.push((repo.to_owned(), run)));
    }

    pub fn add_alert(&self, repo: &str, alert: CodeScanningAlert) {
        self.with(|state| state.alerts.push((repo.to_owned(), alert)));
    }

    /// What the open Dependabot list answers for `repo`. Unset repositories answer an empty list.
    pub fn set_dependabot(&self, repo: &str, answer: GhResult<DependabotAlerts>) {
        self.with(|state| {
            state.dependabot.retain(|(found, _)| found != repo);
            state.dependabot.push((repo.to_owned(), answer));
        });
    }

    /// What a single-alert read answers once the alert left the open list. Unset alerts are gone.
    pub fn set_dependabot_alert(&self, repo: &str, alert: DependabotAlert) {
        self.with(|state| {
            state
                .dependabot_single
                .retain(|(found, known)| !(found == repo && known.number == alert.number));
            state.dependabot_single.push((repo.to_owned(), alert));
        });
    }

    /// The diff a pull request answers with. Empty until set.
    pub fn set_diff(&self, repo: &str, number: u64, diff: &str) {
        self.with(|state| state.diffs.push((repo.to_owned(), number, diff.to_owned())));
    }

    /// The changed files a pull request answers with. None until set.
    pub fn set_files(&self, repo: &str, number: u64, files: Vec<PullFile>) {
        self.with(|state| state.files.push((repo.to_owned(), number, files)));
    }

    /// Makes every review post fail with this error, or work again with `None`.
    pub fn refuse_reviews(&self, error: Option<GhError>) {
        self.with(|state| state.refuse_reviews = error);
    }

    /// What reading one issue answers. Comments posted on it through the fake are added too.
    pub fn set_issue(&self, repo: &str, issue: IssueDetail) {
        self.with(|state| {
            state
                .issue_details
                .retain(|(found, known)| !(found == repo && known.number == issue.number));
            state.issue_details.push((repo.to_owned(), issue));
        });
    }

    /// The issues assigned to the account.
    pub fn set_assigned(&self, issues: Vec<AssignedIssue>) {
        self.with(|state| state.assigned = issues);
    }

    /// Makes every merge fail with this error, or work again with `None`.
    pub fn refuse_merges(&self, error: Option<GhError>) {
        self.with(|state| state.refuse_merges = error);
    }

    /// The feedback a pull request answers with.
    pub fn set_feedback(&self, repo: &str, number: u64, items: Vec<PullFeedback>) {
        self.with(|state| {
            state
                .feedback
                .retain(|(found, at, _)| !(found == repo && *at == number));
            state.feedback.push((repo.to_owned(), number, items));
        });
    }

    /// Branches made, as (repo, branch).
    pub fn branches(&self) -> Vec<(String, String)> {
        self.with(|state| state.branches.clone())
    }

    /// Pull requests opened, in order.
    pub fn opened(&self) -> Vec<(String, NewPull, PullRef)> {
        self.with(|state| state.opened.clone())
    }

    /// Review threads resolved.
    pub fn resolved(&self) -> Vec<String> {
        self.with(|state| state.resolved.clone())
    }

    /// Everything written so far, oldest first.
    pub fn written(&self) -> Vec<Written> {
        self.with(|state| state.written.clone())
    }

    /// The names of the calls made so far, oldest first.
    pub fn calls(&self) -> Vec<String> {
        self.with(|state| state.calls.clone())
    }

    fn called(&self, name: &str) {
        self.with(|state| state.calls.push(name.to_owned()));
    }

    fn write(&self, call: &'static str, repo: &str, number: Option<u64>, body: String) -> usize {
        self.with(|state| {
            state.written.push(Written {
                call,
                repo: repo.to_owned(),
                number,
                body,
            });
            state.written.len()
        })
    }

    fn pull(&self, repo: &str, number: u64) -> GhResult<PullRequest> {
        self.with(|state| {
            state
                .pulls
                .iter()
                .find(|(found, pull)| found == repo && pull.number == number)
                .map(|(_, pull)| pull.clone())
                .ok_or_else(|| GhError::Failed(format!("no pull request {number} in {repo}")))
        })
    }

    fn in_repo<T: Clone>(items: &[(String, T)], repo: &str) -> Vec<T> {
        items
            .iter()
            .filter(|(found, _)| found == repo)
            .map(|(_, item)| item.clone())
            .collect()
    }
}

#[async_trait]
impl Gh for FakeGh {
    async fn version(&self) -> GhResult<String> {
        self.called("version");
        self.with(|state| state.version.clone())
    }

    async fn auth(&self) -> GhResult<Auth> {
        self.called("auth");
        self.with(|state| state.auth.clone())
    }

    async fn rate_limit(&self) -> GhResult<RateLimit> {
        self.called("rate_limit");
        self.with(|state| state.rate.clone())
    }

    async fn repos(&self) -> GhResult<Vec<Repo>> {
        self.called("repos");
        self.with(|state| state.repos.clone())
    }

    async fn repo(&self, repo: &str) -> GhResult<Repo> {
        self.called("repo");
        let repos = self.with(|state| state.repos.clone())?;
        repos
            .into_iter()
            .find(|found| found.full_name().eq_ignore_ascii_case(repo))
            .ok_or_else(|| GhError::Failed("HTTP 404: Not Found".into()))
    }

    async fn pull_requests(&self, repo: &str) -> GhResult<Vec<PullSummary>> {
        self.called("pull_requests");
        if let Some(error) = self.with(|state| {
            state
                .refuse_pulls
                .iter()
                .find(|(found, _)| found == repo)
                .map(|(_, error)| error.clone())
        }) {
            return Err(error);
        }
        Ok(self.with(|state| {
            Self::in_repo(&state.pulls, repo)
                .into_iter()
                .filter(|pull| pull.state.is_empty() || pull.state.eq_ignore_ascii_case("open"))
                .map(|pull| PullSummary {
                    number: pull.number,
                    title: pull.title,
                    author: pull.author,
                    head_ref: pull.head_ref,
                    head_sha: pull.head_sha,
                    base_ref: pull.base_ref,
                    draft: pull.draft,
                    url: pull.url,
                    created_at: pull.created_at,
                    updated_at: pull.updated_at,
                })
                .collect()
        }))
    }

    async fn pull_request(&self, repo: &str, number: u64) -> GhResult<PullRequest> {
        self.called("pull_request");
        self.pull(repo, number)
    }

    async fn diff(&self, repo: &str, number: u64) -> GhResult<String> {
        self.called("diff");
        self.pull(repo, number)?;
        Ok(self.with(|state| {
            state
                .diffs
                .iter()
                .rev()
                .find(|(found, at, _)| found == repo && *at == number)
                .map(|(_, _, diff)| diff.clone())
                .unwrap_or_default()
        }))
    }

    async fn pull_files(&self, repo: &str, number: u64) -> GhResult<Vec<PullFile>> {
        self.called("pull_files");
        self.pull(repo, number)?;
        Ok(self.with(|state| {
            state
                .files
                .iter()
                .rev()
                .find(|(found, at, _)| found == repo && *at == number)
                .map(|(_, _, files)| files.clone())
                .unwrap_or_default()
        }))
    }

    async fn comment(&self, repo: &str, number: u64, body: &str) -> GhResult<String> {
        let id = self.write("comment", repo, Some(number), signed(body));
        Ok(format!("https://github.com/{repo}/pull/{number}#issuecomment-{id}"))
    }

    async fn review(&self, repo: &str, number: u64, review: &NewReview) -> GhResult<u64> {
        self.called("review");
        if let Some(error) = self.with(|state| state.refuse_reviews.clone()) {
            return Err(error);
        }
        let id = self.write("review", repo, Some(number), review.payload().to_string());
        Ok(id as u64)
    }

    async fn issues(&self, repo: &str) -> GhResult<Vec<Issue>> {
        self.called("issues");
        Ok(self.with(|state| Self::in_repo(&state.issues, repo)))
    }

    async fn create_issue(&self, repo: &str, issue: &NewIssue) -> GhResult<String> {
        let id = self.write("create_issue", repo, None, signed(&issue.body));
        Ok(format!("https://github.com/{repo}/issues/{id}"))
    }

    async fn comment_on_issue(&self, repo: &str, number: u64, body: &str) -> GhResult<String> {
        let id = self.write("comment_on_issue", repo, Some(number), signed(body));
        Ok(format!("https://github.com/{repo}/issues/{number}#issuecomment-{id}"))
    }

    async fn workflow_runs(&self, repo: &str) -> GhResult<Vec<WorkflowRun>> {
        self.called("workflow_runs");
        Ok(self.with(|state| Self::in_repo(&state.runs, repo)))
    }

    async fn code_scanning_alerts(&self, repo: &str) -> GhResult<Vec<CodeScanningAlert>> {
        self.called("code_scanning_alerts");
        Ok(self.with(|state| Self::in_repo(&state.alerts, repo)))
    }

    async fn dependabot_alerts(&self, repo: &str) -> GhResult<DependabotAlerts> {
        self.called("dependabot_alerts");
        self.with(|state| {
            state
                .dependabot
                .iter()
                .find(|(found, _)| found == repo)
                .map(|(_, answer)| answer.clone())
                .unwrap_or_else(|| Ok(DependabotAlerts::open(Vec::new())))
        })
    }

    async fn dependabot_alert(&self, repo: &str, number: u64) -> GhResult<Option<DependabotAlert>> {
        self.called("dependabot_alert");
        Ok(self.with(|state| {
            state
                .dependabot_single
                .iter()
                .find(|(found, alert)| found == repo && alert.number == number)
                .map(|(_, alert)| alert.clone())
        }))
    }

    async fn issue(&self, repo: &str, number: u64) -> GhResult<IssueDetail> {
        self.called("issue");
        self.with(|state| {
            let mut issue = state
                .issue_details
                .iter()
                .find(|(found, issue)| found == repo && issue.number == number)
                .map(|(_, issue)| issue.clone())
                .ok_or_else(|| GhError::Failed(format!("no issue {number} in {repo}")))?;
            issue.comments.extend(
                state
                    .written
                    .iter()
                    .filter(|written| {
                        written.call == "comment_on_issue" && written.repo == repo && written.number == Some(number)
                    })
                    .map(|written| IssueComment {
                        author: Some("octo-example".into()),
                        body: written.body.clone(),
                    }),
            );
            if state
                .written
                .iter()
                .any(|written| written.call == "close_issue" && written.repo == repo && written.number == Some(number))
            {
                issue.state = "CLOSED".into();
            }
            Ok(issue)
        })
    }

    async fn assigned_issues(&self) -> GhResult<Vec<AssignedIssue>> {
        self.called("assigned_issues");
        Ok(self.with(|state| state.assigned.clone()))
    }

    async fn close_issue(&self, repo: &str, number: u64) -> GhResult<()> {
        self.write("close_issue", repo, Some(number), String::new());
        Ok(())
    }

    async fn create_branch(&self, repo: &str, branch: &str, from: &str) -> GhResult<()> {
        self.write("create_branch", repo, None, format!("{branch} from {from}"));
        self.with(|state| {
            if !state
                .branches
                .iter()
                .any(|(found, known)| found == repo && known == branch)
            {
                state.branches.push((repo.to_owned(), branch.to_owned()));
            }
        });
        Ok(())
    }

    async fn open_pull_request(&self, repo: &str, pull: &NewPull) -> GhResult<PullRef> {
        self.write("open_pull_request", repo, None, signed(&pull.body));
        Ok(self.with(|state| {
            if let Some((_, _, found)) = state
                .opened
                .iter()
                .find(|(found, known, _)| found == repo && known.head == pull.head)
            {
                return found.clone();
            }
            let number = 100 + state.opened.len() as u64;
            let found = PullRef {
                number,
                url: format!("https://github.com/{repo}/pull/{number}"),
            };
            state.opened.push((repo.to_owned(), pull.clone(), found.clone()));
            found
        }))
    }

    async fn merge_pull_request(&self, repo: &str, number: u64, head_sha: &str) -> GhResult<String> {
        self.called("merge_pull_request");
        if let Some(error) = self.with(|state| state.refuse_merges.clone()) {
            return Err(error);
        }
        let id = self.write("merge_pull_request", repo, Some(number), head_sha.to_owned());
        Ok(format!("{:0>40}", format!("merge{id}")))
    }

    async fn pull_feedback(&self, repo: &str, number: u64) -> GhResult<Vec<PullFeedback>> {
        self.called("pull_feedback");
        Ok(self.with(|state| {
            state
                .feedback
                .iter()
                .find(|(found, at, _)| found == repo && *at == number)
                .map(|(_, _, items)| items.clone())
                .unwrap_or_default()
        }))
    }

    async fn resolve_thread(&self, thread_id: &str) -> GhResult<()> {
        self.with(|state| state.resolved.push(thread_id.to_owned()));
        Ok(())
    }

    async fn fetch_branch(&self, repo: &str, _checkout: &Path, branch: &str) -> GhResult<String> {
        self.with(|state| {
            state.fetches.push((repo.to_owned(), branch.to_owned()));
            state
                .fetched
                .iter()
                .rev()
                .find(|(known, _)| known == branch)
                .map(|(_, answer)| answer.clone())
                .unwrap_or_else(|| Err(GhError::Failed(format!("couldn't find remote ref {branch}"))))
        })
    }

    async fn push_branch(&self, repo: &str, _checkout: &Path, sha: &str, branch: &str) -> GhResult<()> {
        if !is_task_branch(branch) {
            return Err(GhError::Failed(format!("{branch} isn't a mission task's branch.")));
        }
        self.with(|state| {
            if let Some(error) = state.refuse_pushes.clone() {
                return Err(error);
            }
            state.pushes.push((repo.to_owned(), branch.to_owned(), sha.to_owned()));
            Ok(())
        })
    }
}
