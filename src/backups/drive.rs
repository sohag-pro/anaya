//! The Google Drive copy. Anaya asks only for the `drive.file` scope, so it sees nothing but the
//! files it created itself.

use crate::models::BackupDrive;

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    /// No OAuth client in the environment.
    Unconfigured,
    /// A client, but no Google account linked.
    Unlinked,
    /// Linked, but Google refused the last attempt.
    Offline(String),
    Online,
}

impl Status {
    pub fn key(&self) -> &'static str {
        match self {
            Self::Unconfigured => "unconfigured",
            Self::Unlinked => "unlinked",
            Self::Offline(_) => "offline",
            Self::Online => "online",
        }
    }

    /// Linked at all, so a missing Drive copy counts against the run.
    pub fn linked(&self) -> bool {
        matches!(self, Self::Offline(_) | Self::Online)
    }
}

pub async fn link() -> laravel::Result<Option<BackupDrive>> {
    BackupDrive::query().first().await
}

pub async fn status() -> laravel::Result<Status> {
    if !super::config().drive_configured() {
        return Ok(Status::Unconfigured);
    }
    Ok(match link().await? {
        None => Status::Unlinked,
        Some(link) => match link.offline_reason {
            Some(reason) => Status::Offline(reason),
            None => Status::Online,
        },
    })
}
