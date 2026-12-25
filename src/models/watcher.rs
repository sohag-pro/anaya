use laravel::model::model;
use laravel::time::Timestamp;

/// One look by the watcher at the watched repositories' open pull requests.
#[model(table = "watcher_runs")]
pub struct WatcherRun {
    pub id: u64,
    pub started_at: Timestamp,
    pub finished_at: Option<Timestamp>,
    #[default]
    pub repos_scanned: i32,
    #[default]
    pub prs_seen: i32,
    #[default]
    pub started: i32,
    #[default]
    pub skipped_draft: i32,
    #[default]
    pub skipped_age: i32,
    #[default]
    pub skipped_seen: i32,
    #[default]
    pub skipped_cap: i32,
    #[default]
    pub errors: i32,
    pub note: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
