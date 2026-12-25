//! Backups: hourly AES-256 archives of the database, stored files and `.env`, kept on local disk
//! and copied to Google Drive, with tiered retention and a guarded restore.

pub mod archive;
pub mod env_merge;
pub mod retention;

pub fn config() -> crate::config::backups::Backups {
    laravel::config().section::<crate::config::backups::Backups>().clone()
}
