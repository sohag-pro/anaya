//! Sample Reviews data for development and screenshots: `anaya db:seed reviews`.
//! Fictional pull requests in several states, with runs and findings, and a few looks by the
//! watcher, which picked up the review waiting at the gate. Nothing here reaches GitHub or Claude.

use laravel::db::seeder;
use laravel::model::create;
use laravel::time::{Timestamp, ToSpan};

use crate::models::{
    AgentKind, Review, ReviewFinding, ReviewRun, ReviewRunStatus, ReviewSource, ReviewStatus, Stage, Triage, WatcherRun,
};
use crate::reviews::findings::{self, Confidence, Severity};

struct Sample {
    repo: &'static str,
    number: i32,
    title: &'static str,
    author: &'static str,
    head: &'static str,
    files: i32,
    additions: i32,
    deletions: i32,
    status: ReviewStatus,
    hours_ago: i64,
    summary: Option<&'static str>,
    error: Option<&'static str>,
    runs: &'static [(&'static str, ReviewRunStatus)],
    findings: &'static [SampleFinding],
}

/// Specialist, severity, file, line, title and message.
type SampleFinding = (
    &'static str,
    Severity,
    &'static str,
    Option<i32>,
    &'static str,
    &'static str,
);

const SAMPLES: &[Sample] = &[
    Sample {
        repo: "example-org/example-app",
        number: 142,
        title: "Add search to the orders page",
        author: "sam-example",
        head: "feature/order-search",
        files: 6,
        additions: 184,
        deletions: 22,
        status: ReviewStatus::Ready,
        hours_ago: 1,
        summary: Some(
            "The search works and is well covered by tests, but the query builds SQL from the raw search text. Fix that before merging.",
        ),
        error: None,
        runs: &[
            ("security", ReviewRunStatus::Succeeded),
            ("code_quality", ReviewRunStatus::Succeeded),
            ("testing", ReviewRunStatus::Succeeded),
            ("performance", ReviewRunStatus::Failed),
        ],
        findings: &[
            (
                "security",
                Severity::Critical,
                "app/orders/search.rs",
                Some(31),
                "SQL injection in search",
                "The search text goes into the query with format!. Bind it as a parameter instead.",
            ),
            (
                "code_quality",
                Severity::Medium,
                "app/orders/search.rs",
                Some(12),
                "Search parsing repeats the filter code",
                "The status and date filters are parsed twice. Reuse the parser from the list page.",
            ),
            (
                "testing",
                Severity::Low,
                "tests/orders.rs",
                Some(88),
                "No test for an empty search",
                "An empty search should list every order. Add a case for it.",
            ),
        ],
    },
    Sample {
        repo: "example-org/example-api",
        number: 57,
        title: "Retry webhook deliveries with backoff",
        author: "kim-example",
        head: "webhook-retries",
        files: 3,
        additions: 96,
        deletions: 14,
        status: ReviewStatus::AwaitingApproval,
        hours_ago: 3,
        summary: None,
        error: None,
        runs: &[],
        findings: &[],
    },
    Sample {
        repo: "example-org/example-app",
        number: 139,
        title: "Move the settings page to the new layout",
        author: "sam-example",
        head: "settings-layout",
        files: 11,
        additions: 420,
        deletions: 380,
        status: ReviewStatus::Reviewing,
        hours_ago: 0,
        summary: None,
        error: None,
        runs: &[
            ("security", ReviewRunStatus::Succeeded),
            ("accessibility", ReviewRunStatus::Running),
            ("ux_copy", ReviewRunStatus::Queued),
        ],
        findings: &[],
    },
    Sample {
        repo: "example-org/design-tokens",
        number: 18,
        title: "Darken the secondary text color",
        author: "lee-example",
        head: "secondary-text",
        files: 2,
        additions: 4,
        deletions: 4,
        status: ReviewStatus::Posted,
        hours_ago: 30,
        summary: Some("A small, safe color change. The contrast now passes for body text."),
        error: None,
        runs: &[
            ("security", ReviewRunStatus::Succeeded),
            ("accessibility", ReviewRunStatus::Succeeded),
        ],
        findings: &[(
            "accessibility",
            Severity::Info,
            "tokens/color.css",
            Some(9),
            "Contrast now passes",
            "The new value reaches 4.6 to 1 on the default background.",
        )],
    },
    Sample {
        repo: "example-org/example-api",
        number: 55,
        title: "Upgrade the HTTP client",
        author: "kim-example",
        head: "deps/http-client",
        files: 1,
        additions: 2,
        deletions: 2,
        status: ReviewStatus::Failed,
        hours_ago: 50,
        summary: None,
        error: Some("Every specialist failed. Run the failed ones again from this page."),
        runs: &[
            ("security", ReviewRunStatus::Failed),
            ("supply_chain", ReviewRunStatus::Failed),
        ],
        findings: &[],
    },
];

#[seeder]
pub async fn reviews() -> laravel::Result<()> {
    let now = Timestamp::now();
    for sample in SAMPLES {
        let started = now - sample.hours_ago.hours() - 10.minutes();
        let picked: Vec<String> = sample.runs.iter().map(|(key, _)| (*key).to_owned()).collect();
        let triage = (!picked.is_empty()).then(|| Triage {
            summary: format!(
                "{} files changed. Picked the specialists this change touches.",
                sample.files
            ),
            reasons: picked
                .iter()
                .map(|key| {
                    (
                        key.clone(),
                        "The change touches code this specialist checks.".to_owned(),
                    )
                })
                .collect(),
            selected: picked.clone(),
            confidence: Some("high".to_owned()),
            fallback: false,
        });
        let review = create!(Review {
            repo: sample.repo,
            number: sample.number,
            url: format!("https://github.com/{}/pull/{}", sample.repo, sample.number),
            title: sample.title,
            author: Some(sample.author),
            base_ref: "main",
            head_ref: sample.head,
            head_sha: Some(format!("{:040x}", sample.number)),
            additions: sample.additions,
            deletions: sample.deletions,
            changed_files: sample.files,
            status: sample.status,
            source: if sample.status == ReviewStatus::AwaitingApproval {
                ReviewSource::Auto
            } else {
                ReviewSource::Manual
            },
            triage: triage,
            summary: sample.summary,
            error: sample.error,
            timeline: vec![
                Stage {
                    status: ReviewStatus::Queued,
                    at: started,
                    note: None
                },
                Stage {
                    status: sample.status,
                    at: started + 8.minutes(),
                    note: None
                },
            ],
            approved_at: (sample.status != ReviewStatus::AwaitingApproval).then_some(started),
            posted_url: (sample.status == ReviewStatus::Posted).then(|| format!(
                "https://github.com/{}/pull/{}#pullrequestreview-1",
                sample.repo, sample.number
            )),
            posted_at: (sample.status == ReviewStatus::Posted).then_some(started + 9.minutes()),
            created_at: started,
        })
        .await?;
        for (key, status) in sample.runs {
            let done = !matches!(status, ReviewRunStatus::Queued | ReviewRunStatus::Running);
            let found = sample.findings.iter().filter(|finding| finding.0 == *key).count() as i32;
            create!(ReviewRun {
                review_id: review.id,
                specialist: *key,
                kind: AgentKind::Specialist,
                status: *status,
                model: Some("claude-sonnet-5-6"),
                shard_count: 1,
                shards_done: i32::from(*status == ReviewRunStatus::Succeeded),
                shards_failed: i32::from(*status == ReviewRunStatus::Failed),
                attempts: i32::from(*status != ReviewRunStatus::Queued),
                input_tokens: if done { 18_400 } else { 0 },
                output_tokens: if done { 1_250 } else { 0 },
                cost_usd: if done { 0.07 } else { 0.0 },
                finding_count: found,
                error: (*status == ReviewRunStatus::Failed).then_some("Claude stopped before it answered."),
                started_at: (*status != ReviewRunStatus::Queued).then_some(started + 1.minutes()),
                finished_at: done.then_some(started + 6.minutes()),
            })
            .await?;
        }
        for (key, severity, file, line, title, message) in sample.findings {
            create!(ReviewFinding {
                review_id: review.id,
                specialists: vec![(*key).to_owned()],
                severity: *severity,
                file: *file,
                line_start: *line,
                title: *title,
                message: *message,
                confidence: Confidence::High,
                dedup_hash: findings::hash(file, line.map(i64::from), title),
                included: !severity.is_minor(),
                nogo: *severity == Severity::Critical,
            })
            .await?;
        }
    }
    watcher_runs(now).await
}

/// Minutes ago, repositories read, pull requests seen, started, skipped as seen, drafts, errors
/// and a note.
type SampleRun = (i64, i32, i32, i32, i32, i32, i32, Option<&'static str>);

const RUNS: &[SampleRun] = &[
    (2, 3, 6, 0, 5, 1, 0, None),
    (7, 3, 6, 1, 4, 1, 0, None),
    (
        12,
        2,
        4,
        0,
        4,
        0,
        1,
        Some("example-org/example-docs: HTTP 404: Not Found"),
    ),
    (17, 3, 5, 0, 4, 1, 0, None),
];

async fn watcher_runs(now: Timestamp) -> laravel::Result<()> {
    for (minutes, repos, seen, started, skipped, drafts, errors, note) in RUNS {
        let at = now - minutes.minutes();
        create!(WatcherRun {
            started_at: at,
            finished_at: Some(at + 3.seconds()),
            repos_scanned: *repos,
            prs_seen: *seen,
            started: *started,
            skipped_seen: *skipped,
            skipped_draft: *drafts,
            errors: *errors,
            note: *note,
        })
        .await?;
    }
    Ok(())
}
