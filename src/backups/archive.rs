//! The archive format: a zip whose every entry is WinZip AES-256, so 7-Zip opens it by hand when
//! Anaya can't. The manifest sits at the root and proves the passphrase on restore.

use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::{AesMode, CompressionMethod, ZipArchive, ZipWriter};

pub const MANIFEST: &str = "backup-manifest.json";
pub const FORMAT: u64 = 1;
pub const LAYOUT: &str = "app-relative";
pub const DUMP_DIR: &str = "db-dumps/";

#[derive(Debug, thiserror::Error)]
pub enum ArchiveError {
    #[error("The archive is missing or isn't a zip: {0}")]
    Unreadable(String),
    #[error("The archive isn't fully encrypted: {0} without AES-256. Refusing to restore it.")]
    NotEncrypted(String),
    #[error("The archive has no {MANIFEST}.")]
    NoManifest,
    #[error("Wrong passphrase: the archive did not decrypt.")]
    WrongPassphrase,
    #[error("{0}")]
    Io(#[from] io::Error),
}

impl From<zip::result::ZipError> for ArchiveError {
    fn from(error: zip::result::ZipError) -> Self {
        match error {
            zip::result::ZipError::InvalidPassword => Self::WrongPassphrase,
            zip::result::ZipError::Io(error) => Self::Io(error),
            other => Self::Unreadable(other.to_string()),
        }
    }
}

/// One file to seal: its name inside the archive and where it is on disk.
#[derive(Debug, Clone)]
pub struct Source {
    pub name: String,
    pub path: PathBuf,
}

/// Every regular file under `root`, named relative to `prefix`, skipping `exclude` subtrees.
/// Symlinks are not followed.
pub fn collect(root: &Path, prefix: &str, exclude: &[PathBuf]) -> io::Result<Vec<Source>> {
    let mut out = Vec::new();
    if !root.exists() {
        return Ok(out);
    }
    let mut stack = vec![(root.to_path_buf(), prefix.trim_end_matches('/').to_owned())];
    while let Some((dir, name)) = stack.pop() {
        let mut entries: Vec<_> = fs::read_dir(&dir)?.collect::<Result<_, _>>()?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            if exclude.iter().any(|skip| path.starts_with(skip)) {
                continue;
            }
            let child = format!("{name}/{}", entry.file_name().to_string_lossy());
            let kind = entry.file_type()?;
            if kind.is_dir() {
                stack.push((path, child));
            } else if kind.is_file() {
                out.push(Source { name: child, path });
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

fn options(password: &str) -> zip::write::FileOptions<'_, ()> {
    SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(9))
        .large_file(true)
        .with_aes_encryption(AesMode::Aes256, password)
}

/// Writes the archive to a temporary name beside `dest`, then renames it into place, so a half
/// written archive never looks like a backup. Returns the size in bytes.
pub fn write(
    dest: &Path,
    password: &str,
    manifest: &serde_json::Value,
    sources: &[Source],
) -> Result<u64, ArchiveError> {
    if password.is_empty() {
        return Err(ArchiveError::Unreadable(
            "refusing to write an unencrypted archive".into(),
        ));
    }
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir)?;
    }
    let partial = dest.with_extension("zip.part");
    let result = (|| -> Result<(), ArchiveError> {
        let mut zip = ZipWriter::new(BufWriter::new(File::create(&partial)?));
        zip.start_file(MANIFEST, options(password))?;
        zip.write_all(&serde_json::to_vec_pretty(manifest).map_err(io::Error::other)?)?;
        for source in sources {
            zip.start_file(source.name.as_str(), options(password))?;
            io::copy(&mut BufReader::new(File::open(&source.path)?), &mut zip)?;
        }
        zip.finish()?.flush()?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(&partial);
        return Err(error);
    }
    fs::rename(&partial, dest)?;
    Ok(fs::metadata(dest)?.len())
}

/// Opens an archive for restore: every file entry must be AES-256, the manifest must be there,
/// and reading it proves the passphrase. Nothing is extracted yet.
pub fn open(path: &Path, password: &str) -> Result<serde_json::Value, ArchiveError> {
    let file = File::open(path).map_err(|error| ArchiveError::Unreadable(error.to_string()))?;
    let mut zip = ZipArchive::new(BufReader::new(file))?;
    let mut plain = Vec::new();
    for index in 0..zip.len() {
        let name = zip.name_for_index(index).unwrap_or_default().to_owned();
        if name.ends_with('/') {
            continue;
        }
        let aes = zip.get_aes_verification_key_and_salt(index)?;
        if aes.is_none_or(|info| info.aes_mode != AesMode::Aes256) {
            plain.push(name);
        }
    }
    if !plain.is_empty() {
        let shown: Vec<&str> = plain.iter().take(5).map(String::as_str).collect();
        let more = if plain.len() > 5 { ", and more" } else { "" };
        return Err(ArchiveError::NotEncrypted(format!("{}{more}", shown.join(", "))));
    }
    let mut entry = match zip.by_name_decrypt(MANIFEST, password.as_bytes()) {
        Ok(entry) => entry,
        Err(zip::result::ZipError::FileNotFound) => return Err(ArchiveError::NoManifest),
        Err(error) => return Err(error.into()),
    };
    let mut text = String::new();
    entry
        .read_to_string(&mut text)
        .map_err(|_| ArchiveError::WrongPassphrase)?;
    serde_json::from_str(&text).map_err(|_| ArchiveError::WrongPassphrase)
}

/// A name safe to join under the extraction root: relative, with no `..`.
fn safe(name: &str) -> Option<PathBuf> {
    let path = Path::new(name);
    path.components()
        .all(|part| matches!(part, Component::Normal(_)))
        .then(|| path.to_path_buf())
}

/// Extracts every entry under `dest`, which must be empty. Call [`open`] first.
pub fn extract(path: &Path, password: &str, dest: &Path) -> Result<Vec<String>, ArchiveError> {
    let mut zip = ZipArchive::new(BufReader::new(File::open(path)?))?;
    let mut names = Vec::new();
    for index in 0..zip.len() {
        let mut entry = zip.by_index_decrypt(index, password.as_bytes())?;
        let name = entry.name().to_owned();
        let Some(relative) = safe(&name) else {
            return Err(ArchiveError::Unreadable(format!("unsafe entry name {name}")));
        };
        let target = dest.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(dir) = target.parent() {
            fs::create_dir_all(dir)?;
        }
        io::copy(&mut entry, &mut BufWriter::new(File::create(&target)?))?;
        names.push(name);
    }
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("anaya-archive-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn archives_round_trip_and_refuse_a_wrong_passphrase() {
        let dir = scratch("round");
        fs::create_dir_all(dir.join("app/notes")).unwrap();
        fs::write(dir.join("app/notes/a.txt"), "hello").unwrap();
        fs::create_dir_all(dir.join("app/backups")).unwrap();
        fs::write(dir.join("app/backups/old.zip"), "skip me").unwrap();
        let sources = collect(&dir.join("app"), "storage/app", &[dir.join("app/backups")]).unwrap();
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].name, "storage/app/notes/a.txt");

        let zip = dir.join("out/2026-12-25-10-00-00.zip");
        let size = write(&zip, "correct horse", &json!({ "format": 1 }), &sources).unwrap();
        assert!(size > 0);
        assert!(!dir.join("out/2026-12-25-10-00-00.zip.part").exists());

        assert_eq!(open(&zip, "correct horse").unwrap()["format"], 1);
        assert!(matches!(open(&zip, "wrong"), Err(ArchiveError::WrongPassphrase)));

        let out = dir.join("extract");
        let names = extract(&zip, "correct horse", &out).unwrap();
        assert!(names.contains(&"storage/app/notes/a.txt".to_owned()));
        assert_eq!(
            fs::read_to_string(out.join("storage/app/notes/a.txt")).unwrap(),
            "hello"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_plain_or_mixed_zip_is_refused() {
        let dir = scratch("plain");
        let zip = dir.join("plain.zip");
        let mut writer = ZipWriter::new(File::create(&zip).unwrap());
        writer.start_file(MANIFEST, options("pw")).unwrap();
        writer.write_all(b"{}").unwrap();
        writer.start_file(".env", SimpleFileOptions::default()).unwrap();
        writer.write_all(b"APP_KEY=evil").unwrap();
        writer.finish().unwrap();
        match open(&zip, "pw") {
            Err(ArchiveError::NotEncrypted(names)) => assert_eq!(names, ".env"),
            other => panic!("expected a refusal, got {other:?}"),
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn entry_names_cannot_escape_the_extraction_root() {
        assert!(safe("storage/app/a.txt").is_some());
        assert!(safe("../etc/passwd").is_none());
        assert!(safe("/etc/passwd").is_none());
    }
}
