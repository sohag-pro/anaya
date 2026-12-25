use laravel::config::Section;

/// Backups seal the database, the app's stored files and `.env` into an AES-256 zip every hour,
/// keep it on local disk and copy it to Google Drive.
#[derive(Debug, Clone, Section)]
pub struct Backups {
    /// The archive passphrase. Backups stay off until it is set, and no archive opens without it.
    #[env("BACKUP_ARCHIVE_PASSWORD")]
    pub password: Option<String>,
    /// Where archives live, relative to the storage directory.
    #[env("BACKUP_PATH", default = "app/backups")]
    pub path: String,
    #[env("BACKUP_PG_DUMP", default = "pg_dump")]
    pub pg_dump: String,
    #[env("BACKUP_PSQL", default = "psql")]
    pub psql: String,
    /// A Google OAuth client for the Drive copy. Its redirect URI is `<APP_URL>/backups/drive/callback`.
    #[env("BACKUP_GDRIVE_CLIENT_ID")]
    pub drive_client_id: Option<String>,
    #[env("BACKUP_GDRIVE_CLIENT_SECRET")]
    pub drive_client_secret: Option<String>,
    #[env("BACKUP_GDRIVE_FOLDER", default = "Anaya Backups")]
    pub drive_folder: String,
    /// Seconds before the first Drive upload retry; the second waits four times as long. A large
    /// archive goes up in one request, and a reset connection mid-upload is worth retrying.
    #[env("BACKUP_DRIVE_RETRY_SECONDS", default = 30)]
    pub drive_retry_seconds: i64,
    /// Hours without a Drive copy before Backups alerts.
    #[env("BACKUP_STALE_HOURS", default = 3)]
    pub stale_hours: i64,
    /// Days to keep the snapshots taken before each restore.
    #[env("BACKUP_PRE_RESTORE_DAYS", default = 14)]
    pub pre_restore_days: i64,
}

impl Backups {
    pub fn armed(&self) -> bool {
        self.password.as_deref().is_some_and(|password| !password.is_empty())
    }

    pub fn drive_configured(&self) -> bool {
        [&self.drive_client_id, &self.drive_client_secret]
            .iter()
            .all(|value| value.as_deref().is_some_and(|value| !value.trim().is_empty()))
    }
}
