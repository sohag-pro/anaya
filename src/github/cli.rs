//! The real client: runs `gh` with an argv array, the token from config, and bodies on stdin so
//! they never show in `ps` and can't be read as flags.

use std::io;
use std::path::Path;
use std::time::Duration;

use async_trait::async_trait;
use laravel::container::singleton;
use laravel::process::{Process, ProcessResult, ProcessTimedOut};

use super::*;
use crate::config::github::Github;

const PULL_FIELDS: &str = "number,title,author,headRefName,headRefOid,baseRefName,isDraft,url,createdAt,updatedAt";
const PULL_DETAIL_FIELDS: &str = "number,title,body,author,headRefName,headRefOid,baseRefName,state,isDraft,url,additions,deletions,changedFiles,createdAt,updatedAt,mergedAt";
const ISSUE_FIELDS: &str = "number,title,state,author,labels,url,createdAt,updatedAt";
const ISSUE_DETAIL_FIELDS: &str = "number,title,body,state,labels,url,comments,updatedAt";
const SEARCH_FIELDS: &str = "number,title,state,author,labels,url,createdAt,updatedAt,repository";
const THREADS_QUERY: &str = "query($owner: String!, $name: String!, $number: Int!) { repository(owner: $owner, name: $name) { pullRequest(number: $number) { reviewThreads(first: 100) { nodes { id isResolved comments(first: 1) { nodes { databaseId author { login } body path line url } } } } } } }";
const RESOLVE_MUTATION: &str = "mutation($id: ID!) { resolveReviewThread(input: { threadId: $id }) { thread { id } } }";
const RUN_FIELDS: &str = "databaseId,name,displayTitle,status,conclusion,headBranch,headSha,event,url,createdAt";

#[singleton(as = dyn Gh)]
async fn gh() -> laravel::Result<Cli> {
    let config = laravel::config();
    let config = config.section::<Github>();
    Ok(Cli {
        program: config.cli_path.clone(),
        token: config.token().map(str::to_owned),
        timeout: Duration::from_secs(config.timeout.max(1)),
    })
}

pub struct Cli {
    program: String,
    token: Option<String>,
    timeout: Duration,
}

impl Cli {
    pub fn new(program: impl Into<String>, token: Option<String>, timeout: Duration) -> Self {
        Self {
            program: program.into(),
            token,
            timeout,
        }
    }

    async fn run(&self, args: &[&str], input: Option<&str>, timeout: Option<Duration>) -> GhResult<String> {
        let mut argv = vec![self.program.clone()];
        argv.extend(args.iter().map(|arg| (*arg).to_owned()));
        let mut process = Process::new(argv).timeout(timeout.unwrap_or(self.timeout));
        if let Some(token) = &self.token {
            process = process.env("GH_TOKEN", token);
        }
        if let Some(input) = input {
            process = process.input(input.to_owned());
        }
        match process.run().await {
            Ok(result) if result.successful() => Ok(result.output().into_owned()),
            Ok(result) => Err(refusal(&result)),
            Err(error) if error.downcast_ref::<ProcessTimedOut>().is_some() => Err(GhError::TimedOut),
            Err(error) => match error.downcast_ref::<io::Error>() {
                Some(io) if io.kind() == io::ErrorKind::NotFound => Err(GhError::Missing),
                _ => Err(GhError::Failed(error.to_string())),
            },
        }
    }
}

impl Cli {
    /// Runs `gh api -i` and keeps the answer even when GitHub refused, so the status and headers
    /// can be read. Only a run that printed no HTTP answer is an error.
    async fn api_raw(&self, path: &str) -> GhResult<String> {
        let argv = vec![
            self.program.clone(),
            "api".to_owned(),
            "-i".to_owned(),
            "-H".to_owned(),
            dependabot::API_VERSION.to_owned(),
            path.to_owned(),
        ];
        let mut process = Process::new(argv).timeout(self.timeout);
        if let Some(token) = &self.token {
            process = process.env("GH_TOKEN", token);
        }
        match process.run().await {
            Ok(result) if result.output().trim_start().starts_with("HTTP/") => Ok(result.output().into_owned()),
            Ok(result) => Err(refusal(&result)),
            Err(error) if error.downcast_ref::<ProcessTimedOut>().is_some() => Err(GhError::TimedOut),
            Err(error) => match error.downcast_ref::<io::Error>() {
                Some(io) if io.kind() == io::ErrorKind::NotFound => Err(GhError::Missing),
                _ => Err(GhError::Failed(error.to_string())),
            },
        }
    }
}

/// What a failed call said, trimmed for a page.
fn refusal(result: &ProcessResult) -> GhError {
    let error = result.error_output();
    let text = if error.trim().is_empty() {
        result.output().into_owned()
    } else {
        error.into_owned()
    };
    let message: String = text.trim().chars().take(500).collect();
    let lower = message.to_lowercase();
    if lower.contains("gh auth login") || lower.contains("bad credentials") || lower.contains("http 401") {
        GhError::Unauthenticated(message)
    } else if message.is_empty() {
        GhError::Failed("gh failed without saying why.".into())
    } else {
        GhError::Failed(message)
    }
}

fn checked(repo: &str) -> GhResult<&str> {
    if is_repo_name(repo) {
        Ok(repo)
    } else {
        Err(GhError::Failed(format!("{repo} isn't an owner/name.")))
    }
}

/// The comment URL `gh pr comment` and `gh issue comment` print.
fn last_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .unwrap_or_default()
        .to_owned()
}

#[async_trait]
impl Gh for Cli {
    async fn version(&self) -> GhResult<String> {
        parse_version(&self.run(&["--version"], None, Some(Duration::from_secs(10))).await?)
    }

    async fn auth(&self) -> GhResult<Auth> {
        parse_auth(
            &self
                .run(&["api", "-i", "user"], None, Some(Duration::from_secs(20)))
                .await?,
        )
    }

    async fn rate_limit(&self) -> GhResult<RateLimit> {
        parse_rate_limit(
            &self
                .run(&["api", "rate_limit"], None, Some(Duration::from_secs(20)))
                .await?,
        )
    }

    async fn repos(&self) -> GhResult<Vec<Repo>> {
        let output = self
            .run(
                &[
                    "api",
                    "--paginate",
                    "user/repos?per_page=100&affiliation=owner,collaborator,organization_member",
                ],
                None,
                Some(Duration::from_secs(120)),
            )
            .await?;
        parse_repos(&output)
    }

    async fn repo(&self, repo: &str) -> GhResult<Repo> {
        let path = format!("repos/{}", checked(repo)?);
        parse_repo(&self.run(&["api", &path], None, None).await?)
    }

    async fn pull_requests(&self, repo: &str) -> GhResult<Vec<PullSummary>> {
        let output = self
            .run(
                &[
                    "pr",
                    "list",
                    "-R",
                    checked(repo)?,
                    "--state",
                    "open",
                    "--limit",
                    "100",
                    "--json",
                    PULL_FIELDS,
                ],
                None,
                None,
            )
            .await?;
        parse_pull_requests(&output)
    }

    async fn pull_request(&self, repo: &str, number: u64) -> GhResult<PullRequest> {
        let number = number.to_string();
        let output = self
            .run(
                &[
                    "pr",
                    "view",
                    &number,
                    "-R",
                    checked(repo)?,
                    "--json",
                    PULL_DETAIL_FIELDS,
                ],
                None,
                Some(Duration::from_secs(120)),
            )
            .await?;
        parse_pull_request(&output)
    }

    async fn diff(&self, repo: &str, number: u64) -> GhResult<String> {
        let number = number.to_string();
        self.run(
            &["pr", "diff", &number, "-R", checked(repo)?],
            None,
            Some(Duration::from_secs(120)),
        )
        .await
    }

    async fn pull_files(&self, repo: &str, number: u64) -> GhResult<Vec<PullFile>> {
        let path = format!("repos/{}/pulls/{number}/files?per_page=100", checked(repo)?);
        let output = self
            .run(&["api", "--paginate", &path], None, Some(Duration::from_secs(45)))
            .await?;
        parse_pull_files(&output)
    }

    async fn comment(&self, repo: &str, number: u64, body: &str) -> GhResult<String> {
        let number = number.to_string();
        let output = self
            .run(
                &["pr", "comment", &number, "-R", checked(repo)?, "--body-file", "-"],
                Some(&signed(body)),
                None,
            )
            .await?;
        Ok(last_line(&output))
    }

    async fn review(&self, repo: &str, number: u64, review: &NewReview) -> GhResult<u64> {
        let path = format!("repos/{}/pulls/{number}/reviews", checked(repo)?);
        let payload = review.payload().to_string();
        let output = self
            .run(
                &["api", &path, "--method", "POST", "--input", "-"],
                Some(&payload),
                None,
            )
            .await?;
        parse_id(&output)
    }

    async fn issues(&self, repo: &str) -> GhResult<Vec<Issue>> {
        let output = self
            .run(
                &[
                    "issue",
                    "list",
                    "-R",
                    checked(repo)?,
                    "--state",
                    "open",
                    "--limit",
                    "100",
                    "--json",
                    ISSUE_FIELDS,
                ],
                None,
                None,
            )
            .await?;
        parse_issues(&output)
    }

    async fn create_issue(&self, repo: &str, issue: &NewIssue) -> GhResult<String> {
        let mut args = vec![
            "issue",
            "create",
            "-R",
            checked(repo)?,
            "--title",
            issue.title.as_str(),
            "--body-file",
            "-",
        ];
        for label in &issue.labels {
            args.extend(["--label", label.as_str()]);
        }
        let output = self.run(&args, Some(&signed(&issue.body)), None).await?;
        Ok(last_line(&output))
    }

    async fn comment_on_issue(&self, repo: &str, number: u64, body: &str) -> GhResult<String> {
        let number = number.to_string();
        let output = self
            .run(
                &["issue", "comment", &number, "-R", checked(repo)?, "--body-file", "-"],
                Some(&signed(body)),
                None,
            )
            .await?;
        Ok(last_line(&output))
    }

    async fn workflow_runs(&self, repo: &str) -> GhResult<Vec<WorkflowRun>> {
        let output = self
            .run(
                &[
                    "run",
                    "list",
                    "-R",
                    checked(repo)?,
                    "--limit",
                    "20",
                    "--json",
                    RUN_FIELDS,
                ],
                None,
                None,
            )
            .await?;
        parse_workflow_runs(&output)
    }

    async fn code_scanning_alerts(&self, repo: &str) -> GhResult<Vec<CodeScanningAlert>> {
        let path = format!("repos/{}/code-scanning/alerts?state=open&per_page=100", checked(repo)?);
        let output = self.run(&["api", "--paginate", &path], None, None).await?;
        parse_code_scanning_alerts(&output)
    }

    async fn dependabot_alerts(&self, repo: &str) -> GhResult<DependabotAlerts> {
        let mut path = format!("repos/{}/dependabot/alerts?state=open&per_page=100", checked(repo)?);
        let mut all = DependabotAlerts::open(Vec::new());
        for index in 0..dependabot::MAX_PAGES {
            let page = dependabot::parse_alerts_page(&self.api_raw(&path).await?, index == 0)?;
            if page.coverage != Coverage::Github {
                return Ok(DependabotAlerts::unreadable(page.coverage));
            }
            all.alerts.extend(page.alerts);
            match page.next {
                // GitHub pages this endpoint by cursor; the next link stays on the same repository.
                Some(next) if next.contains("/dependabot/alerts") => path = next,
                _ => break,
            }
        }
        Ok(all)
    }

    async fn dependabot_alert(&self, repo: &str, number: u64) -> GhResult<Option<DependabotAlert>> {
        let path = format!("repos/{}/dependabot/alerts/{number}", checked(repo)?);
        dependabot::parse_alert(&self.api_raw(&path).await?)
    }

    async fn issue(&self, repo: &str, number: u64) -> GhResult<IssueDetail> {
        let number = number.to_string();
        let output = self
            .run(
                &[
                    "issue",
                    "view",
                    &number,
                    "-R",
                    checked(repo)?,
                    "--json",
                    ISSUE_DETAIL_FIELDS,
                ],
                None,
                None,
            )
            .await?;
        parse_issue_detail(&output)
    }

    async fn assigned_issues(&self) -> GhResult<Vec<AssignedIssue>> {
        let output = self
            .run(
                &[
                    "search",
                    "issues",
                    "--assignee",
                    "@me",
                    "--state",
                    "open",
                    "--limit",
                    "100",
                    "--json",
                    SEARCH_FIELDS,
                ],
                None,
                None,
            )
            .await?;
        parse_assigned_issues(&output)
    }

    async fn close_issue(&self, repo: &str, number: u64) -> GhResult<()> {
        let number = number.to_string();
        self.run(&["issue", "close", &number, "-R", checked(repo)?], None, None)
            .await?;
        Ok(())
    }

    async fn create_branch(&self, repo: &str, branch: &str, from: &str) -> GhResult<()> {
        let repo = checked(repo)?;
        let (branch, from) = (checked_ref(branch)?, checked_ref(from)?);
        let head = self
            .run(
                &[
                    "api",
                    &format!("repos/{repo}/git/ref/heads/{from}"),
                    "--jq",
                    ".object.sha",
                ],
                None,
                None,
            )
            .await?;
        let sha = head.trim();
        let created = self
            .run(
                &[
                    "api",
                    &format!("repos/{repo}/git/refs"),
                    "--method",
                    "POST",
                    "-f",
                    &format!("ref=refs/heads/{branch}"),
                    "-f",
                    &format!("sha={sha}"),
                ],
                None,
                None,
            )
            .await;
        match created {
            Err(GhError::Failed(message)) if message.contains("Reference already exists") => Ok(()),
            other => other.map(|_| ()),
        }
    }

    async fn open_pull_request(&self, repo: &str, pull: &NewPull) -> GhResult<PullRef> {
        let repo = checked(repo)?;
        let (head, base) = (checked_ref(&pull.head)?, checked_ref(&pull.base)?);
        let mut args = vec![
            "pr",
            "create",
            "-R",
            repo,
            "--head",
            head,
            "--base",
            base,
            "--title",
            pull.title.as_str(),
            "--body-file",
            "-",
        ];
        if pull.draft {
            args.push("--draft");
        }
        match self.run(&args, Some(&signed(&pull.body)), None).await {
            Ok(output) => pull_ref(&last_line(&output)),
            Err(GhError::Failed(message)) if message.contains("already exists") => {
                let output = self
                    .run(
                        &["pr", "view", head, "-R", repo, "--json", "url", "--jq", ".url"],
                        None,
                        None,
                    )
                    .await?;
                pull_ref(&last_line(&output))
            }
            Err(error) => Err(error),
        }
    }

    async fn merge_pull_request(&self, repo: &str, number: u64, head_sha: &str) -> GhResult<String> {
        let repo = checked(repo)?;
        if head_sha.is_empty() || !head_sha.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(GhError::Failed("The head commit isn't a commit id.".into()));
        }
        let number = number.to_string();
        self.run(
            &[
                "pr",
                "merge",
                &number,
                "-R",
                repo,
                "--merge",
                "--match-head-commit",
                head_sha,
            ],
            None,
            Some(Duration::from_secs(120)),
        )
        .await?;
        let output = self
            .run(
                &[
                    "pr",
                    "view",
                    &number,
                    "-R",
                    repo,
                    "--json",
                    "mergeCommit",
                    "--jq",
                    ".mergeCommit.oid",
                ],
                None,
                None,
            )
            .await?;
        Ok(output.trim().to_owned())
    }

    async fn pull_feedback(&self, repo: &str, number: u64) -> GhResult<Vec<PullFeedback>> {
        let repo = checked(repo)?;
        let (owner, name) = repo.split_once('/').unwrap_or_default();
        let reviews = self
            .run(
                &[
                    "api",
                    "--paginate",
                    &format!("repos/{repo}/pulls/{number}/reviews?per_page=100"),
                ],
                None,
                None,
            )
            .await?;
        let comments = self
            .run(
                &[
                    "api",
                    "--paginate",
                    &format!("repos/{repo}/issues/{number}/comments?per_page=100"),
                ],
                None,
                None,
            )
            .await?;
        let threads = self
            .run(
                &[
                    "api",
                    "graphql",
                    "-f",
                    &format!("query={THREADS_QUERY}"),
                    "-f",
                    &format!("owner={owner}"),
                    "-f",
                    &format!("name={name}"),
                    "-F",
                    &format!("number={number}"),
                ],
                None,
                None,
            )
            .await?;
        let mut all = parse_review_feedback(&reviews)?;
        all.extend(parse_thread_feedback(&threads)?);
        all.extend(parse_comment_feedback(&comments)?);
        Ok(all)
    }

    async fn resolve_thread(&self, thread_id: &str) -> GhResult<()> {
        if thread_id.is_empty()
            || !thread_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '='))
        {
            return Err(GhError::Failed("That isn't a review thread id.".into()));
        }
        self.run(
            &[
                "api",
                "graphql",
                "-f",
                &format!("query={RESOLVE_MUTATION}"),
                "-f",
                &format!("id={thread_id}"),
            ],
            None,
            None,
        )
        .await?;
        Ok(())
    }

    async fn fetch_branch(&self, repo: &str, checkout: &Path, branch: &str) -> GhResult<String> {
        let repo = checked(repo)?;
        let branch = checked_ref(branch)?;
        let local = lane_ref(branch);
        self.git(
            checkout,
            &[
                "fetch",
                "--no-tags",
                "--force",
                &format!("https://github.com/{repo}.git"),
                &format!("+refs/heads/{branch}:{local}"),
            ],
        )
        .await?;
        let sha = self
            .git(checkout, &["rev-parse", "--verify", &format!("{local}^{{commit}}")])
            .await?;
        let sha = sha.trim().to_owned();
        if sha.len() != 40 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(GhError::Unreadable(format!("git gave no commit for {branch}")));
        }
        Ok(sha)
    }

    async fn push_branch(&self, repo: &str, checkout: &Path, sha: &str, branch: &str) -> GhResult<()> {
        let repo = checked(repo)?;
        let branch = checked_ref(branch)?;
        if !is_task_branch(branch) {
            return Err(GhError::Failed(format!("{branch} isn't a mission task's branch.")));
        }
        if sha.len() != 40 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(GhError::Failed("That isn't a commit.".into()));
        }
        self.git(
            checkout,
            &[
                "push",
                "--force",
                "--no-verify",
                &format!("https://github.com/{repo}.git"),
                &format!("{sha}:refs/heads/{branch}"),
            ],
        )
        .await?;
        Ok(())
    }
}

impl Cli {
    /// Runs git in a local checkout with gh as its only credential helper. The token reaches git
    /// through the environment, never an argument; hooks and prompts are off, so a hook path a
    /// repository sets in its own config can't run on Anaya's host.
    async fn git(&self, checkout: &Path, args: &[&str]) -> GhResult<String> {
        let helper = format!(
            "credential.helper=!'{}' auth git-credential",
            self.program.replace('\'', r"'\''")
        );
        let mut argv: Vec<String> = vec![
            "git".into(),
            "-C".into(),
            checkout.to_string_lossy().into_owned(),
            "-c".into(),
            "credential.helper=".into(),
            "-c".into(),
            helper,
            "-c".into(),
            "core.hooksPath=/dev/null".into(),
            "-c".into(),
            "protocol.file.allow=never".into(),
        ];
        argv.extend(args.iter().map(|arg| (*arg).to_owned()));
        let mut process = Process::new(argv)
            .timeout(Duration::from_secs(600))
            .env("GIT_TERMINAL_PROMPT", "0");
        if let Some(token) = &self.token {
            process = process.env("GH_TOKEN", token);
        }
        match process.run().await {
            Ok(result) if result.successful() => Ok(result.output().into_owned()),
            Ok(result) => {
                let said = result.error_output();
                let said = said.trim();
                let said: String = said.chars().take(300).collect();
                Err(GhError::Failed(format!("git {} failed: {said}", args[0])))
            }
            Err(error) if error.downcast_ref::<ProcessTimedOut>().is_some() => Err(GhError::TimedOut),
            Err(error) => Err(GhError::Failed(format!("git couldn't run: {error}"))),
        }
    }
}

/// A branch name safe to put in a path or an argument.
fn checked_ref(name: &str) -> GhResult<&str> {
    let ok = !name.is_empty()
        && name.len() <= 200
        && !name.starts_with(['-', '/', '.'])
        && !name.contains("..")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '/' | '-'));
    if ok {
        Ok(name)
    } else {
        Err(GhError::Failed(format!("{name} isn't a branch name Anaya uses.")))
    }
}
