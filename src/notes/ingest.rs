//! The background work that reads a note: extract its text, catalog it, embed it. A packet is
//! catalogued from its notes once none of them is still being read.

use laravel::ai;
use laravel::db::{Json, Vector};
use laravel::model::update;
use laravel::queue::{Queueable, job};

use super::catalog::{self, Catalog, NoteInput};
use super::extract;
use crate::models::{Note, NotePacket};

/// The most text sent to be embedded.
const EMBED_CHARS: usize = 6_000;

#[derive(Queueable)]
pub struct IngestNote {
    pub note_id: u64,
}

/// Catalogs a note again from the text it already has, after the owner edits it.
#[derive(Queueable)]
pub struct RecatalogNote {
    pub note_id: u64,
}

#[derive(Queueable)]
pub struct CatalogPacket {
    pub packet_id: u64,
}

fn joined(parts: &[Option<&str>]) -> String {
    let text = parts
        .iter()
        .flatten()
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    text.chars().take(EMBED_CHARS).collect()
}

/// What a note is embedded from: its catalog and the owner's own notes.
pub fn embed_text(note: &Note) -> String {
    let tags = note.tags().join(", ");
    let aliases = note
        .ai_aliases
        .as_ref()
        .map(|list| list.0.join(", "))
        .unwrap_or_default();
    joined(&[
        note.ai_title.as_deref(),
        note.ai_caption.as_deref(),
        note.ai_summary.as_deref(),
        Some(&tags),
        Some(&aliases),
        note.search_blob.as_deref(),
        note.user_notes.as_deref(),
    ])
}

/// An embedding, or none when the embedding service is down: search then runs on words alone.
pub async fn embedding(text: &str) -> Option<Vector> {
    if text.trim().is_empty() {
        return None;
    }
    match ai::embed(text).for_document().dimensions(super::EMBED_DIM).await {
        Ok(response) if response.embedding.dimensions() == super::EMBED_DIM as usize => Some(response.embedding.into()),
        Ok(response) => {
            tracing::warn!(
                dimensions = response.embedding.dimensions(),
                "the embedding model returned the wrong size"
            );
            None
        }
        Err(error) => {
            tracing::warn!(%error, "couldn't embed a note");
            None
        }
    }
}

async fn fail(note: &mut Note, message: &str) -> laravel::Result<()> {
    let message: String = message.chars().take(1_000).collect();
    update!(note {
        status: "failed",
        error: Some(message)
    })
    .await?;
    Ok(())
}

/// Runs the whole pipeline on one note. With `keep_text`, the note's current text is the source.
pub async fn run(note_id: u64, keep_text: bool) -> laravel::Result<()> {
    let Some(mut note) = Note::find(note_id).await? else {
        return Ok(());
    };
    if note.deleted_at.is_some() {
        return Ok(());
    }

    update!(note {
        status: "extracting",
        error: None::<String>
    })
    .await?;
    let kept = note
        .raw_text
        .clone()
        .filter(|text| keep_text && !text.trim().is_empty());
    let extracted = match kept {
        Some(text) => extract::Extracted { text, title: None },
        None => match extract::extract(&note).await {
            Ok(extracted) => extracted,
            Err(message) => return fail(&mut note, &message).await,
        },
    };
    let title_is_link = note.title.as_deref().is_none_or(|title| title.starts_with("http"));
    let title = match (&extracted.title, title_is_link) {
        (Some(found), true) => Some(found.chars().take(500).collect::<String>()),
        _ => note.title.clone(),
    };
    update!(note {
        raw_text: Some(extracted.text.clone()),
        title: title,
        status: "cataloging"
    })
    .await?;

    let message = catalog::note_message(&NoteInput {
        kind: &note.kind,
        source_url: note.source_url.as_deref(),
        filename: note.original_filename.as_deref(),
        mime: note.mime.as_deref(),
        content: &extracted.text,
    });
    let found = match catalog::note(message).await {
        Ok(found) => found,
        Err(error) => return fail(&mut note, &error.0).await,
    };
    let found = if found.is_empty() {
        if note.kind != "video" {
            return fail(
                &mut note,
                "The content was empty or unreadable, so there was nothing to catalog.",
            )
            .await;
        }
        Catalog {
            title: note.display_title(),
            ..Catalog::default()
        }
    } else {
        found
    };
    update!(note {
        ai_title: Some(found.title),
        ai_caption: Some(found.caption),
        ai_summary: Some(found.summary),
        ai_tags: Some(Json(found.tags)),
        ai_aliases: Some(Json(found.aliases)),
        ai_entities: Some(Json(found.entities)),
        search_blob: Some(found.search_blob),
        status: "embedding",
    })
    .await?;

    let vector = embedding(&embed_text(&note)).await;
    update!(note {
        embedding: vector,
        status: "ready",
        error: None::<String>
    })
    .await?;
    if let Some(packet_id) = note.packet_id {
        super::settle_packet(packet_id).await?;
    }
    Ok(())
}

/// Re-embeds a note after its own notes change, without reading it again.
pub async fn reembed(note: &mut Note) -> laravel::Result<()> {
    if note.status != "ready" {
        return Ok(());
    }
    let vector = embedding(&embed_text(note)).await;
    update!(note { embedding: vector }).await?;
    Ok(())
}

pub async fn catalog_packet(packet_id: u64) -> laravel::Result<()> {
    let Some(mut packet) = NotePacket::find(packet_id).await? else {
        return Ok(());
    };
    if packet.deleted_at.is_some() {
        return Ok(());
    }
    let notes = Note::query()
        .filter(Note::packet_id.eq(packet.id))
        .filter(Note::deleted_at.is_null())
        .order_by(Note::id.asc())
        .get()
        .await?;
    if notes.is_empty() {
        update!(packet {
            status: "ready",
            error: None::<String>
        })
        .await?;
        return Ok(());
    }
    update!(packet { status: "cataloging" }).await?;
    let mut message = format!("Group title: {}\n", packet.title);
    if let Some(description) = &packet.description {
        message.push_str(&format!("Description: {description}\n"));
    }
    message.push_str(&format!("Items: {}\n", notes.len()));
    for note in &notes {
        message.push_str(&format!(
            "\n- {} ({}): {}\n  tags: {}\n",
            note.display_title(),
            note.kind,
            note.ai_caption.as_deref().unwrap_or_default(),
            note.tags().join(", "),
        ));
        if let Some(own) = &note.user_notes {
            message.push_str(&format!(
                "  owner's notes: {}\n",
                own.chars().take(500).collect::<String>()
            ));
        }
    }
    let found = match catalog::packet(catalog::clip(&message, catalog::MAX_CHARS)).await {
        Ok(found) if !found.is_empty() => found,
        Ok(_) => {
            update!(packet {
                status: "failed",
                error: Some("The catalog came back empty.".to_owned())
            })
            .await?;
            return Ok(());
        }
        Err(error) => {
            update!(packet {
                status: "failed",
                error: Some(error.0)
            })
            .await?;
            return Ok(());
        }
    };
    let text = joined(&[
        Some(&packet.title),
        packet.description.as_deref(),
        Some(&found.title),
        Some(&found.caption),
        Some(&found.summary),
        Some(&found.tags.join(", ")),
        Some(&found.search_blob),
    ]);
    let vector = embedding(&text).await;
    update!(packet {
        ai_title: Some(found.title),
        ai_caption: Some(found.caption),
        ai_summary: Some(found.summary),
        ai_tags: Some(Json(found.tags)),
        search_blob: Some(found.search_blob),
        embedding: vector,
        status: "ready",
        error: None::<String>,
    })
    .await?;
    Ok(())
}

#[job(tries = 2, backoff = 5.seconds(), timeout = 25.minutes())]
impl IngestNote {
    async fn handle(self) -> laravel::Result<()> {
        run(self.note_id, false).await
    }
}

#[job(tries = 2, backoff = 5.seconds(), timeout = 10.minutes())]
impl RecatalogNote {
    async fn handle(self) -> laravel::Result<()> {
        run(self.note_id, true).await
    }
}

#[job(tries = 2, backoff = 5.seconds(), timeout = 5.minutes())]
impl CatalogPacket {
    async fn handle(self) -> laravel::Result<()> {
        catalog_packet(self.packet_id).await
    }
}
