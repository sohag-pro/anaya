//! The archives on record: local files and Drive copies, merged by name, newest first.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use laravel::time::{Timestamp, civil::DateTime, tz::TimeZone};
use serde::Serialize;

use super::retention::{self, Archive, Tier};

pub const PRE_RESTORE: &str = "pre-restore";

/// `2026-12-25-10-00-00.zip`, in the app timezone, so names sort by time.
pub fn file_name(at: Timestamp, tz: &TimeZone) -> String {
    at.to_zoned_datetime(tz.clone())
        .strftime("%Y-%m-%d-%H-%M-%S.zip")
        .to_string()
}

pub fn parse_name(name: &str, tz: &TimeZone) -> Option<Timestamp> {
    let base = name.rsplit('/').next()?.strip_suffix(".zip")?;
    let parts: Vec<i16> = base.split('-').map(|part| part.parse().ok()).collect::<Option<_>>()?;
    let [y, mo, d, h, mi, s] = parts.as_slice() else {
        return None;
    };
    let civil = DateTime::new(*y, *mo as i8, *d as i8, *h as i8, *mi as i8, *s as i8, 0).ok()?;
    civil.to_zoned_datetime(tz.clone()).ok().map(|zoned| zoned.timestamp())
}

/// A catalog name: a base name, or `pre-restore/<base>`. Anything else is refused.
pub fn valid_name(name: &str) -> bool {
    let base = name.strip_prefix("pre-restore/").unwrap_or(name);
    base.strip_suffix(".zip")
        .is_some_and(|stem| !stem.is_empty() && stem.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Entry {
    pub name: String,
    pub at: Timestamp,
    pub size: u64,
    pub local: bool,
    pub drive: bool,
    #[serde(rename = "preRestore")]
    pub pre_restore: bool,
    pub tiers: Vec<Tier>,
}

/// A file found on one side, before merging.
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct Found {
    pub name: String,
    pub size: u64,
    pub modified: Option<Timestamp>,
}

pub fn root() -> PathBuf {
    laravel::config().app.storage_path(&super::config().path)
}

pub fn path_of(name: &str) -> Option<PathBuf> {
    valid_name(name).then(|| root().join(name))
}

/// The zips in the local folder and its pre-restore folder.
pub fn scan_local(root: &Path) -> Vec<Found> {
    let mut out = Vec::new();
    for (dir, prefix) in [(root.to_path_buf(), ""), (root.join(PRE_RESTORE), "pre-restore/")] {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            let Ok(meta) = entry.metadata() else { continue };
            if !meta.is_file() || !valid_name(&name) {
                continue;
            }
            let modified = meta.modified().ok().and_then(|at| Timestamp::try_from(at).ok());
            out.push(Found {
                name,
                size: meta.len(),
                modified,
            });
        }
    }
    out
}

pub fn merge(local: &[Found], drive: &[Found], now: Timestamp, tz: &TimeZone) -> Vec<Entry> {
    let mut merged: BTreeMap<String, Entry> = BTreeMap::new();
    for (found, on_drive) in local.iter().map(|f| (f, false)).chain(drive.iter().map(|f| (f, true))) {
        let entry = merged.entry(found.name.clone()).or_insert_with(|| Entry {
            name: found.name.clone(),
            at: parse_name(&found.name, tz).or(found.modified).unwrap_or(now),
            size: 0,
            local: false,
            drive: false,
            pre_restore: found.name.starts_with("pre-restore/"),
            tiers: Vec::new(),
        });
        entry.size = entry.size.max(found.size);
        if on_drive {
            entry.drive = true;
        } else {
            entry.local = true;
        }
    }
    let archives: Vec<Archive> = merged
        .values()
        .map(|entry| Archive {
            name: entry.name.clone(),
            at: entry.at,
            pre_restore: entry.pre_restore,
        })
        .collect();
    let tiers = retention::tiers(&archives, now, tz);
    let mut entries: Vec<Entry> = merged
        .into_values()
        .map(|mut entry| {
            entry.tiers = tiers.get(&entry.name).cloned().unwrap_or_default();
            entry
        })
        .collect();
    entries.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| b.name.cmp(&a.name)));
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_in_the_app_timezone() {
        let tz = TimeZone::get("Asia/Dhaka").unwrap();
        let at = Timestamp::from_second(1_798_000_000).unwrap();
        let name = file_name(at, &tz);
        assert_eq!(parse_name(&name, &tz), Some(at));
        assert_eq!(parse_name(&format!("pre-restore/{name}"), &tz), Some(at));
        assert_eq!(parse_name("notes.zip", &tz), None);
    }

    #[test]
    fn only_plain_zip_names_pass() {
        assert!(valid_name("2026-12-25-10-00-00.zip"));
        assert!(valid_name("pre-restore/2026-12-25-10-00-00.zip"));
        assert!(!valid_name("../2026.zip"));
        assert!(!valid_name("a/b.zip"));
        assert!(!valid_name("x.tar"));
        assert!(!valid_name(".zip"));
    }

    #[test]
    fn local_and_drive_copies_merge_by_name() {
        let tz = TimeZone::UTC;
        let now = Timestamp::from_second(1_798_000_000).unwrap();
        let a = file_name(now, &tz);
        let local = vec![Found {
            name: a.clone(),
            size: 10,
            modified: None,
        }];
        let drive = vec![
            Found {
                name: a.clone(),
                size: 12,
                modified: None,
            },
            Found {
                name: "pre-restore/2026-01-01-00-00-00.zip".into(),
                size: 5,
                modified: None,
            },
        ];
        let entries = merge(&local, &drive, now, &tz);
        assert_eq!(entries.len(), 2);
        assert!(entries[0].local && entries[0].drive);
        assert_eq!(entries[0].size, 12);
        assert!(entries[1].pre_restore && entries[1].tiers.is_empty());
    }
}
