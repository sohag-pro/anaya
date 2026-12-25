//! Sample Repositories data for development and screenshots: `anaya db:seed repositories`.
//! Fictional repositories in every state, and a few lessons. Nothing here reaches GitHub.

use laravel::db::seeder;
use laravel::model::create;
use laravel::time::{Timestamp, ToSpan};

use crate::models::{CliTrust, IssueComments, RepoSource, Repository, Visibility};
use crate::repositories::lessons;

struct Sample {
    owner: &'static str,
    name: &'static str,
    description: Option<&'static str>,
    branch: &'static str,
    visibility: Visibility,
    archived: bool,
    can_push: bool,
    enabled: bool,
    auto_review: bool,
    local_path: Option<&'static str>,
    issue_comments: Option<IssueComments>,
    cli_trust: Option<CliTrust>,
    source: RepoSource,
    pushed_hours_ago: i64,
}

const SAMPLES: &[Sample] = &[
    Sample {
        owner: "example-org",
        name: "example-app",
        description: Some("The main web app"),
        branch: "main",
        visibility: Visibility::Private,
        archived: false,
        can_push: true,
        enabled: true,
        auto_review: true,
        local_path: Some("/home/example/Code/example-app"),
        issue_comments: None,
        cli_trust: None,
        source: RepoSource::Github,
        pushed_hours_ago: 2,
    },
    Sample {
        owner: "example-org",
        name: "example-api",
        description: Some("Public API and webhooks"),
        branch: "develop",
        visibility: Visibility::Internal,
        archived: false,
        can_push: true,
        enabled: true,
        auto_review: false,
        local_path: None,
        issue_comments: Some(IssueComments::Minimal),
        cli_trust: None,
        source: RepoSource::Github,
        pushed_hours_ago: 26,
    },
    Sample {
        owner: "example-org",
        name: "design-tokens",
        description: Some("Shared colors and type"),
        branch: "main",
        visibility: Visibility::Public,
        archived: false,
        can_push: true,
        enabled: true,
        auto_review: false,
        local_path: Some("/home/example/Code/design-tokens"),
        issue_comments: None,
        cli_trust: Some(CliTrust::Approval),
        source: RepoSource::Manual,
        pushed_hours_ago: 72,
    },
    Sample {
        owner: "example-user",
        name: "dotfiles",
        description: None,
        branch: "main",
        visibility: Visibility::Public,
        archived: false,
        can_push: true,
        enabled: false,
        auto_review: false,
        local_path: None,
        issue_comments: Some(IssueComments::Off),
        cli_trust: Some(CliTrust::Off),
        source: RepoSource::Github,
        pushed_hours_ago: 400,
    },
    Sample {
        owner: "partner-example",
        name: "shared-docs",
        description: Some("Docs we can read but not change"),
        branch: "main",
        visibility: Visibility::Private,
        archived: false,
        can_push: false,
        enabled: true,
        auto_review: false,
        local_path: None,
        issue_comments: None,
        cli_trust: None,
        source: RepoSource::Github,
        pushed_hours_ago: 120,
    },
    Sample {
        owner: "example-org",
        name: "old-site",
        description: Some("The site before the redesign"),
        branch: "master",
        visibility: Visibility::Public,
        archived: true,
        can_push: true,
        enabled: false,
        auto_review: false,
        local_path: None,
        issue_comments: None,
        cli_trust: None,
        source: RepoSource::Github,
        pushed_hours_ago: 9000,
    },
];

#[seeder]
pub async fn repositories() -> laravel::Result<()> {
    let now = Timestamp::now();
    let mut first = None;
    for sample in SAMPLES {
        let repo = create!(Repository {
            owner: sample.owner,
            name: sample.name,
            description: sample.description,
            default_branch: sample.branch,
            visibility: Some(sample.visibility),
            clone_url: Some(format!("https://github.com/{}/{}.git", sample.owner, sample.name)),
            archived: sample.archived,
            disabled: false,
            can_push: sample.can_push,
            enabled: sample.enabled,
            auto_review: sample.auto_review,
            local_path: sample.local_path,
            issue_comments: sample.issue_comments,
            cli_trust: sample.cli_trust,
            source: sample.source,
            pushed_at: Some(now - sample.pushed_hours_ago.hours()),
            synced_at: Some(now - 10.minutes()),
        })
        .await?;
        first.get_or_insert(repo.id);
    }
    if let Some(id) = first {
        lessons::learn(
            id,
            &[
                "Run the database migrations before the test suite".into(),
                "The end-to-end tests need the queue worker running".into(),
            ],
            "campaign",
        )
        .await?;
        lessons::learn(
            id,
            &["Use the shared date helpers for every timestamp".into()],
            "campaign",
        )
        .await?;
    }
    Ok(())
}
