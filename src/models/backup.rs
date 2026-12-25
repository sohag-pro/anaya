use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RunKind {
    Backup,
    Restore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RunTrigger {
    Cli,
    Schedule,
    Panel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Queued,
    Running,
    Ok,
    Partial,
    Failed,
}

#[model]
pub struct BackupRun {
    pub id: u64,
    pub kind: RunKind,
    pub trigger: RunTrigger,
    pub status: RunStatus,
    pub step: Option<String>,
    pub archive: Option<String>,
    pub size_bytes: Option<i64>,
    pub local: Option<bool>,
    pub drive: Option<bool>,
    pub log: Option<String>,
    pub error: Option<String>,
    #[serde(skip)]
    pub request: Option<String>,
    pub started_at: Option<Timestamp>,
    pub finished_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "backup_drive")]
pub struct BackupDrive {
    pub id: u64,
    #[serde(skip)]
    pub refresh_token: String,
    pub folder_id: Option<String>,
    pub offline_reason: Option<String>,
    pub guide_sha: Option<String>,
    pub linked_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
