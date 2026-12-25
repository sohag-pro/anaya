//! Notes: anything worth remembering (a photo, a PDF, pasted text, a web link) is captured, turned
//! into text, catalogued by a model and embedded, then found again by keyword and meaning together.
//! Notes captured together form a packet with its own catalog.

pub mod catalog;
pub mod extract;
pub mod ingest;
pub mod link;
pub mod search;

use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::storage;
use laravel::str;
use laravel::time::{Timestamp, ToSpan};

use crate::models::{Note, NotePacket};

pub use ingest::{CatalogPacket, IngestNote, RecatalogNote};

/// The largest file a capture accepts.
pub const MAX_FILE_BYTES: u64 = 40 * 1024 * 1024;
/// The most files one capture or addition takes.
pub const MAX_FILES: usize = 20;
/// The longest pasted text.
pub const MAX_TEXT_CHARS: usize = 200_000;
/// The longest "my notes".
pub const MAX_USER_NOTES_CHARS: usize = 20_000;
pub const TRASH_DAYS: i64 = 30;
pub const PAGE: u64 = 24;
/// The size of the vectors Notes stores, matching `nomic-embed-text`.
pub const EMBED_DIM: u32 = 768;

pub const KINDS: &[(&str, &str)] = &[
    ("image", "Image"),
    ("text", "Text"),
    ("doc", "Document"),
    ("video", "Video"),
    ("link", "Link"),
];

/// Statuses a note moves through while it is being read.
pub const IN_FLIGHT: &[&str] = &["queued", "extracting", "cataloging", "embedding"];

/// Extensions that are never stored: scripts, markup a browser would run, and executables.
const FORBIDDEN: &[&str] = &[
    "php", "phtml", "pht", "phar", "phps", "inc", "pl", "py", "rb", "sh", "bash", "zsh", "cgi", "fcgi", "js", "mjs",
    "cjs", "html", "htm", "xhtml", "xht", "shtml", "shtm", "stm", "mht", "mhtml", "xml", "xsl", "xslt", "svg", "svgz",
    "swf", "asp", "aspx", "ashx", "asmx", "jsp", "jspx", "exe", "msi", "bat", "cmd", "com", "scr", "ps1", "psm1",
    "vbs", "vbe", "wsf", "hta", "dll", "so", "htaccess", "htpasswd", "ini",
];

/// Whether a file name ends in an extension Notes refuses.
pub fn forbidden(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    lower.ends_with("user.ini")
        || lower.starts_with(".ht")
        || lower
            .rsplit_once('.')
            .is_some_and(|(_, extension)| FORBIDDEN.contains(&extension))
}

/// The kind of note a file becomes, from its sniffed type, falling back to its name.
pub fn kind_for(mime: Option<&str>, name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    match mime.unwrap_or_default() {
        mime if mime.starts_with("image/") => "image",
        mime if mime.starts_with("video/") => "video",
        mime if mime.starts_with("text/") => "text",
        "" if [".txt", ".md", ".markdown", ".csv", ".log", ".json"]
            .iter()
            .any(|ext| lower.ends_with(ext)) =>
        {
            "text"
        }
        _ => "doc",
    }
}

/// The MIME a file is stored with when sniffing found none.
pub fn mime_for(mime: Option<&str>, name: &str) -> String {
    if let Some(mime) = mime {
        return mime.to_owned();
    }
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".md") || lower.ends_with(".markdown") {
        "text/markdown".into()
    } else if lower.ends_with(".csv") {
        "text/csv".into()
    } else if lower.ends_with(".json") {
        "application/json".into()
    } else if lower.ends_with(".txt") || lower.ends_with(".log") {
        "text/plain".into()
    } else {
        "application/octet-stream".into()
    }
}

/// A private path for a new file: `notes/YYYY/MM/<stamp>-<random>-<slug>.<ext>`.
pub fn new_path(name: &str) -> String {
    let now = laravel::now();
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() && extension.len() <= 10 => (stem, extension.to_ascii_lowercase()),
        _ => (name, "bin".to_owned()),
    };
    let slug: String = stem.ascii().slug().chars().take(60).collect();
    let slug = if slug.is_empty() { "file".to_owned() } else { slug };
    let extension: String = extension.chars().filter(char::is_ascii_alphanumeric).collect();
    format!(
        "notes/{}/{:02}/{}-{}-{slug}.{extension}",
        now.year(),
        now.month(),
        now.strftime("%Y%m%d%H%M%S"),
        str::random(6).to_ascii_lowercase()
    )
}

fn clean(text: Option<&str>) -> Option<String> {
    text.map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned)
}

/// Files a new note and queues it to be read.
async fn file(mut note: Note) -> laravel::Result<Note> {
    IngestNote { note_id: note.id }.dispatch().await?;
    if let Some(fresh) = Note::find(note.id).await? {
        note = fresh;
    }
    Ok(note)
}

/// A web link. The caller has checked it is http or https.
pub async fn capture_link(url: &str, user_notes: Option<&str>) -> laravel::Result<Note> {
    let note = create!(Note {
        packet_id: None::<u64>,
        kind: "link",
        title: Some(url.to_owned()),
        source_url: Some(url.to_owned()),
        original_filename: None::<String>,
        storage_path: None::<String>,
        mime: None::<String>,
        size_bytes: 0_i64,
        raw_text: None::<String>,
        user_notes: clean(user_notes),
        status: "queued",
    })
    .await?;
    file(note).await
}

/// Pasted text, kept as a file too so it downloads like any other note.
pub async fn capture_text(
    text: &str,
    name: &str,
    user_notes: Option<&str>,
    packet_id: Option<u64>,
) -> laravel::Result<Note> {
    let path = new_path(name);
    storage::put(&path, text.as_bytes()).await?;
    let note = create!(Note {
        packet_id: packet_id,
        kind: "text",
        title: None::<String>,
        source_url: None::<String>,
        original_filename: Some(name.to_owned()),
        storage_path: Some(path),
        mime: Some(
            if name.ends_with(".md") {
                "text/markdown"
            } else {
                "text/plain"
            }
            .to_owned()
        ),
        size_bytes: text.len() as i64,
        raw_text: Some(text.to_owned()),
        user_notes: clean(user_notes),
        status: "queued",
    })
    .await?;
    file(note).await
}

/// An uploaded file. The caller has checked its size and name.
pub async fn capture_file(
    bytes: &[u8],
    mime: Option<&str>,
    name: &str,
    user_notes: Option<&str>,
    packet_id: Option<u64>,
) -> laravel::Result<Note> {
    let path = new_path(name);
    storage::put(&path, bytes).await?;
    let original: String = name.chars().take(500).collect();
    let note = create!(Note {
        packet_id: packet_id,
        kind: kind_for(mime, name),
        title: None::<String>,
        source_url: None::<String>,
        original_filename: Some(original),
        storage_path: Some(path),
        mime: Some(mime_for(mime, name)),
        size_bytes: bytes.len() as i64,
        raw_text: None::<String>,
        user_notes: clean(user_notes),
        status: "queued",
    })
    .await?;
    file(note).await
}

/// A new packet for notes captured together. Its catalog runs once its notes are read.
pub async fn new_packet(title: &str, description: Option<&str>) -> laravel::Result<NotePacket> {
    let title: String = title.trim().chars().take(500).collect();
    create!(NotePacket {
        title: title,
        description: clean(description),
        status: "queued",
    })
    .await
}

/// Puts a standalone note into a new packet named after it, so more can be added beside it.
pub async fn make_packet(note: &mut Note) -> laravel::Result<NotePacket> {
    let packet = new_packet(&note.display_title(), None).await?;
    update!(note {
        packet_id: Some(packet.id)
    })
    .await?;
    Ok(packet)
}

/// Queues a packet's catalog when none of its notes is still being read.
pub async fn settle_packet(packet_id: u64) -> laravel::Result<()> {
    let busy = Note::query()
        .filter(Note::packet_id.eq(packet_id))
        .filter(Note::deleted_at.is_null())
        .filter(Note::status.is_in(IN_FLIGHT.iter().copied()))
        .count()
        .await?;
    if busy == 0 {
        CatalogPacket { packet_id }.dispatch().await?;
    }
    Ok(())
}

pub async fn trash(note: &mut Note) -> laravel::Result<()> {
    update!(note {
        deleted_at: Some(laravel::now())
    })
    .await?;
    if let Some(packet_id) = note.packet_id {
        settle_packet(packet_id).await?;
    }
    Ok(())
}

pub async fn restore(note: &mut Note) -> laravel::Result<()> {
    update!(note {
        deleted_at: None::<Timestamp>
    })
    .await?;
    if let Some(packet_id) = note.packet_id {
        settle_packet(packet_id).await?;
    }
    Ok(())
}

/// Deletes a note and its file for good.
pub async fn purge(note: Note) -> laravel::Result<()> {
    if let Some(path) = &note.storage_path {
        storage::delete(path).await?;
    }
    let id = note.id;
    db::query!("DELETE FROM notes WHERE id = {id}").statement().await?;
    Ok(())
}

/// Trashes a packet. Its notes go to the trash with it, or leave it and stay.
pub async fn trash_packet(packet: &mut NotePacket, with_notes: bool) -> laravel::Result<()> {
    let now = laravel::now();
    let id = packet.id;
    if with_notes {
        db::query!("UPDATE notes SET deleted_at = {now} WHERE packet_id = {id} AND deleted_at IS NULL")
            .statement()
            .await?;
    } else {
        db::query!("UPDATE notes SET packet_id = NULL WHERE packet_id = {id} AND deleted_at IS NULL")
            .statement()
            .await?;
    }
    update!(packet { deleted_at: Some(now) }).await?;
    Ok(())
}

pub async fn restore_packet(packet: &mut NotePacket) -> laravel::Result<()> {
    let id = packet.id;
    let since = packet.deleted_at;
    update!(packet {
        deleted_at: None::<Timestamp>
    })
    .await?;
    // Notes trashed with the packet come back with it.
    if let Some(since) = since {
        db::query!("UPDATE notes SET deleted_at = NULL WHERE packet_id = {id} AND deleted_at >= {since}")
            .statement()
            .await?;
    }
    CatalogPacket { packet_id: id }.dispatch().await?;
    Ok(())
}

/// Deletes a packet for good, with its notes and their files, or leaving its notes behind.
pub async fn purge_packet(packet: NotePacket, with_notes: bool) -> laravel::Result<()> {
    let id = packet.id;
    if with_notes {
        let notes = Note::query().filter(Note::packet_id.eq(id)).get().await?;
        for note in notes {
            purge(note).await?;
        }
    }
    db::query!("DELETE FROM note_packets WHERE id = {id}")
        .statement()
        .await?;
    Ok(())
}

/// Deletes notes and packets trashed more than `TRASH_DAYS` ago. Returns how many went.
pub async fn purge_trash() -> laravel::Result<usize> {
    let cutoff = laravel::now() - (TRASH_DAYS * 24).hours();
    let mut gone = 0;
    let packets = NotePacket::query()
        .filter(NotePacket::deleted_at.lt(cutoff.clone()))
        .get()
        .await?;
    for packet in packets {
        purge_packet(packet, true).await?;
        gone += 1;
    }
    let notes = Note::query().filter(Note::deleted_at.lt(cutoff)).get().await?;
    for note in notes {
        purge(note).await?;
        gone += 1;
    }
    Ok(gone)
}

/// Notes that failed to read in the last day: the sidebar count.
pub async fn badge() -> laravel::Result<u64> {
    let since = laravel::now() - 24.hours();
    Note::query()
        .filter(Note::status.eq("failed"))
        .filter(Note::deleted_at.is_null())
        .filter(Note::updated_at.ge(since))
        .count()
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_and_markup_are_refused() {
        for name in [
            "run.sh",
            "page.HTML",
            "logo.svg",
            "x.php",
            ".htaccess",
            "user.ini",
            "setup.exe",
        ] {
            assert!(forbidden(name), "{name}");
        }
        for name in ["photo.jpg", "notes.md", "report.pdf", "data.csv", "README"] {
            assert!(!forbidden(name), "{name}");
        }
    }

    #[test]
    fn kinds_come_from_the_sniffed_type() {
        assert_eq!(kind_for(Some("image/png"), "a.png"), "image");
        assert_eq!(kind_for(Some("video/mp4"), "a.mp4"), "video");
        assert_eq!(kind_for(Some("application/pdf"), "a.pdf"), "doc");
        assert_eq!(kind_for(None, "notes.md"), "text");
        assert_eq!(kind_for(None, "blob"), "doc");
    }
}
