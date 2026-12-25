use super::*;

#[test]
fn auth_reads_the_login_and_scopes_from_the_headers() {
    let text = "HTTP/2.0 200 OK\r\nContent-Type: application/json\r\nX-Oauth-Scopes: repo, workflow\r\n\r\n{\"login\":\"octo-example\",\"id\":1}";
    let auth = parse_auth(text).unwrap();
    assert_eq!(auth.login, "octo-example");
    assert_eq!(auth.scopes, Some(vec!["repo".to_owned(), "workflow".to_owned()]));
    assert_eq!(auth.missing_scopes(), vec!["security_events".to_owned()]);
}

#[test]
fn a_token_without_a_scopes_header_lists_none() {
    let auth = parse_auth("HTTP/2.0 200 OK\nContent-Type: application/json\n\n{\"login\":\"octo-example\"}").unwrap();
    assert_eq!(auth.scopes, None);
    assert!(auth.missing_scopes().is_empty());
}

#[test]
fn a_refused_token_is_unauthenticated() {
    let error = parse_auth("HTTP/2.0 401 Unauthorized\n\n{\"message\":\"Bad credentials\"}").unwrap_err();
    assert!(matches!(error, GhError::Unauthenticated(_)));
}

#[test]
fn missing_scopes_keep_the_required_order() {
    assert_eq!(missing_scopes(&[]), vec!["repo", "workflow", "security_events"]);
    assert!(
        missing_scopes(&[
            "security_events".into(),
            "workflow".into(),
            "repo".into(),
            "gist".into()
        ])
        .is_empty()
    );
}

#[test]
fn rate_limit_reads_each_bucket() {
    let text = r#"{"resources":{"core":{"limit":5000,"used":10,"remaining":4990,"reset":1767225600},
        "graphql":{"limit":5000,"used":0,"remaining":5000,"reset":1767225600},
        "search":{"limit":30,"used":1,"remaining":29,"reset":1767222060}},
        "rate":{"limit":5000,"used":10,"remaining":4990,"reset":1767225600}}"#;
    let rate = parse_rate_limit(text).unwrap();
    assert_eq!(rate.core.remaining, 4990);
    assert_eq!(rate.core.reset.as_second(), 1_767_225_600);
    assert_eq!(rate.search.unwrap().remaining, 29);
}

const REPO: &str = r#"{"id":1,"name":"example-app","full_name":"example-org/example-app",
    "owner":{"login":"example-org"},"private":true,"visibility":"private","description":"",
    "default_branch":"develop","clone_url":"https://github.com/example-org/example-app.git",
    "archived":false,"disabled":false,"pushed_at":"2026-12-20T08:30:00Z",
    "permissions":{"admin":false,"maintain":false,"push":true,"triage":true,"pull":true}}"#;

#[test]
fn a_repo_reads_its_facts() {
    let repo = parse_repo(REPO).unwrap();
    assert_eq!(repo.full_name(), "example-org/example-app");
    assert_eq!(repo.default_branch, "develop");
    assert_eq!(repo.visibility, "private");
    assert_eq!(repo.description, None);
    assert!(repo.can_push);
    assert_eq!(repo.pushed_at.unwrap().to_string(), "2026-12-20T08:30:00Z");
}

#[test]
fn paginated_repos_read_every_page() {
    let read_only = r#"{"name":"docs","owner":{"login":"example-org"},"private":false,
        "permissions":{"admin":false,"push":false,"pull":true}}"#;
    let text = format!("[{REPO}]\n[{read_only}]");
    let repos = parse_repos(&text).unwrap();
    assert_eq!(repos.len(), 2);
    assert_eq!(repos[1].visibility, "public");
    assert_eq!(repos[1].default_branch, "main");
    assert!(!repos[1].can_push);
    assert!(parse_repos("").unwrap().is_empty());
}

#[test]
fn pull_requests_read_from_gh_json() {
    let text = r#"[{"number":42,"title":"Add the export","author":{"login":"sam-example"},
        "headRefName":"feature/export","headRefOid":"abc123","baseRefName":"main","isDraft":true,
        "url":"https://github.com/example-org/example-app/pull/42",
        "createdAt":"2026-12-20T08:30:00Z","updatedAt":"2026-12-21T09:00:00Z"}]"#;
    let pulls = parse_pull_requests(text).unwrap();
    assert_eq!(pulls[0].number, 42);
    assert_eq!(pulls[0].author.as_deref(), Some("sam-example"));
    assert!(pulls[0].draft);
    assert_eq!(pulls[0].head_sha, "abc123");
}

#[test]
fn a_pull_request_reads_its_head_and_size() {
    let text = r#"{"number":42,"title":"Add the export","body":"Adds CSV.","author":{"login":"sam-example"},
        "headRefName":"feature/export","headRefOid":"abc123","baseRefName":"main","state":"MERGED",
        "isDraft":false,"url":"https://github.com/example-org/example-app/pull/42","additions":120,
        "deletions":8,"changedFiles":4,"createdAt":"2026-12-20T08:30:00Z","updatedAt":"2026-12-21T09:00:00Z",
        "mergedAt":"2026-12-21T09:00:00Z"}"#;
    let pull = parse_pull_request(text).unwrap();
    assert_eq!(pull.head_sha, "abc123");
    assert_eq!(pull.state, "MERGED");
    assert_eq!(pull.changed_files, 4);
    assert!(pull.merged_at.is_some());
}

#[test]
fn pull_files_keep_their_patch() {
    let text = r#"[{"sha":"1","filename":"src/export.rs","status":"added","additions":100,"deletions":0,"patch":"@@ -0,0 +1 @@"}]
        [{"sha":"2","filename":"logo.png","status":"modified","additions":0,"deletions":0}]"#;
    let files = parse_pull_files(text).unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0].patch.as_deref(), Some("@@ -0,0 +1 @@"));
    assert_eq!(files[1].patch, None);
}

#[test]
fn issues_keep_label_names() {
    let text = r#"[{"number":7,"title":"Export is slow","state":"OPEN","author":{"login":"sam-example"},
        "labels":[{"id":"x","name":"bug","color":"d73a4a"}],"url":"https://github.com/example-org/example-app/issues/7",
        "createdAt":"2026-12-20T08:30:00Z","updatedAt":"2026-12-21T09:00:00Z"}]"#;
    let issues = parse_issues(text).unwrap();
    assert_eq!(issues[0].labels, vec!["bug".to_owned()]);
}

#[test]
fn workflow_runs_drop_an_empty_conclusion() {
    let text = r#"[{"databaseId":99,"name":"CI","displayTitle":"Add the export","status":"in_progress",
        "conclusion":"","headBranch":"feature/export","headSha":"abc123","event":"pull_request",
        "url":"https://github.com/example-org/example-app/actions/runs/99","createdAt":"2026-12-20T08:30:00Z"}]"#;
    let runs = parse_workflow_runs(text).unwrap();
    assert_eq!(runs[0].id, 99);
    assert_eq!(runs[0].conclusion, None);
}

#[test]
fn code_scanning_alerts_prefer_the_security_severity() {
    let text = r#"[{"number":3,"state":"open","created_at":"2026-12-20T08:30:00Z",
        "html_url":"https://github.com/example-org/example-app/security/code-scanning/3",
        "rule":{"id":"js/sql-injection","severity":"error","security_severity_level":"high","description":"SQL built from user input"},
        "most_recent_instance":{"location":{"path":"src/db.js","start_line":12}}}]"#;
    let alerts = parse_code_scanning_alerts(text).unwrap();
    assert_eq!(alerts[0].severity.as_deref(), Some("high"));
    assert_eq!(alerts[0].path.as_deref(), Some("src/db.js"));
    assert_eq!(alerts[0].line, Some(12));
}

#[test]
fn unreadable_json_says_so() {
    assert!(matches!(parse_pull_requests("not json"), Err(GhError::Unreadable(_))));
}

#[test]
fn the_version_line_reads_as_a_number() {
    assert_eq!(
        parse_version("gh version 2.63.0 (2024-11-27)\nhttps://github.com/cli/cli/releases/tag/v2.63.0\n").unwrap(),
        "2.63.0"
    );
    assert!(parse_version("").is_err());
}

#[test]
fn repo_names_are_checked_so_they_are_never_flags() {
    assert!(is_repo_name("example-org/example-app"));
    assert!(is_repo_name("example_org/app.v2"));
    assert!(!is_repo_name("-R/x"));
    assert!(!is_repo_name("example-org/.."));
    assert!(!is_repo_name("example-org"));
    assert!(!is_repo_name("a/b/c"));
    assert!(!is_repo_name("a b/c"));
}

#[test]
fn repo_names_read_from_urls() {
    assert_eq!(
        parse_repo_name(" example-org/example-app ").as_deref(),
        Some("example-org/example-app")
    );
    assert_eq!(
        parse_repo_name("https://github.com/example-org/example-app/pull/4").as_deref(),
        Some("example-org/example-app")
    );
    assert_eq!(
        parse_repo_name("git@github.com:example-org/example-app.git").as_deref(),
        Some("example-org/example-app")
    );
    assert_eq!(parse_repo_name("example-app"), None);
}

#[test]
fn pull_and_issue_urls_parse() {
    assert_eq!(
        parse_url("https://github.com/example-org/example-app/pull/42/", "pull"),
        Some(("example-org/example-app".to_owned(), 42))
    );
    assert_eq!(
        parse_url("https://github.com/example-org/example-app/issues/7", "pull"),
        None
    );
    assert_eq!(
        parse_url("https://github.com/example-org/example-app/issues/7", "issues"),
        Some(("example-org/example-app".to_owned(), 7))
    );
    assert_eq!(parse_url("https://gitlab.com/a/b/pull/1", "pull"), None);
}

#[test]
fn bodies_are_signed_once() {
    let once = signed("Looks good.");
    assert!(once.ends_with(MARKER));
    assert_eq!(signed(&once), once);
    assert!(is_ours(&once));
    assert!(!is_ours("Looks good."));
}

#[test]
fn a_review_payload_signs_every_body_and_comments_on_the_new_side() {
    let review = NewReview {
        commit_id: Some("abc123".into()),
        event: ReviewEvent::RequestChanges,
        body: "Two things.".into(),
        comments: vec![LineComment {
            path: "src/export.rs".into(),
            line: 12,
            body: "Handle the empty case.".into(),
        }],
    };
    let payload = review.payload();
    assert_eq!(payload["event"], "REQUEST_CHANGES");
    assert_eq!(payload["commit_id"], "abc123");
    assert_eq!(payload["comments"][0]["side"], "RIGHT");
    assert!(payload["comments"][0]["body"].as_str().unwrap().ends_with(MARKER));
    assert!(payload["body"].as_str().unwrap().ends_with(MARKER));
}

#[test]
fn a_status_is_fresh_for_five_minutes() {
    let now = Timestamp::from_second(10_000).unwrap();
    let status = Status {
        checked_at: Timestamp::from_second(10_000 - 299).unwrap(),
        version: None,
        login: None,
        scopes: None,
        missing_scopes: Vec::new(),
        rate: None,
        error: None,
        token_from_env: false,
    };
    assert!(status.is_fresh(now));
    assert!(
        !Status {
            checked_at: Timestamp::from_second(10_000 - 300).unwrap(),
            ..status
        }
        .is_fresh(now)
    );
}
