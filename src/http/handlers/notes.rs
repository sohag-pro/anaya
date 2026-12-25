//! The Notes screens: the gallery and search, capture, a note's page, a packet's page and the trash.

use laravel::http::{HeaderValue, UploadedFile};
use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::storage;
use laravel::validation::InvalidInput;
use serde_json::{Value, json};

use crate::models::{Note, NotePacket};
use crate::notes::{self, IN_FLIGHT, IngestNote, PAGE, RecatalogNote, search};

fn checked(errors: InvalidInput) -> laravel::Result<()> {
    if errors.is_empty() { Ok(()) } else { Err(errors.into()) }
}

fn clean(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn excerpt(text: Option<&str>, max: usize) -> Option<String> {
    let text = text?.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return None;
    }
    Some(if text.chars().count() > max {
        format!("{}…", text.chars().take(max).collect::<String>())
    } else {
        text
    })
}

fn host(url: Option<&str>) -> Option<String> {
    let url = url::Url::parse(url?).ok()?;
    url.host_str().map(|host| host.trim_start_matches("www.").to_owned())
}

fn note_card(note: &Note, packet: Option<&NotePacket>) -> Value {
    json!({
        "id": note.id,
        "kind": note.kind,
        "title": note.display_title(),
        "caption": note.ai_caption,
        "status": note.status,
        "error": note.error,
        "tag": note.tags().into_iter().next(),
        "excerpt": if note.kind == "text" { excerpt(note.raw_text.as_deref(), 240) } else { None },
        "host": host(note.source_url.as_deref()),
        "fileName": note.original_filename,
        "sizeBytes": note.size_bytes,
        "hasFile": note.storage_path.is_some(),
        "packet": packet.map(|packet| json!({ "id": packet.id, "title": packet.display_title() })),
        "createdAt": note.created_at,
        "deletedAt": note.deleted_at,
    })
}

async fn packet_card(packet: &NotePacket) -> laravel::Result<Value> {
    let members = Note::query()
        .filter(Note::packet_id.eq(packet.id))
        .filter(Note::deleted_at.is_null())
        .order_by(Note::id.asc())
        .get()
        .await?;
    let cover = members
        .iter()
        .find(|note| note.kind == "image" && note.storage_path.is_some())
        .map(|note| note.id);
    let busy = members
        .iter()
        .filter(|note| IN_FLIGHT.contains(&note.status.as_str()))
        .count();
    Ok(json!({
        "id": packet.id,
        "title": packet.display_title(),
        "caption": packet.ai_caption.clone().or_else(|| packet.description.clone()),
        "status": packet.status,
        "count": members.len(),
        "busy": busy,
        "cover": cover,
        "tag": packet.ai_tags.as_ref().and_then(|tags| tags.0.first().cloned()),
        "createdAt": packet.created_at,
        "deletedAt": packet.deleted_at,
    }))
}

async fn packets_for(notes: &[Note]) -> laravel::Result<Vec<NotePacket>> {
    let ids: Vec<u64> = notes.iter().filter_map(|note| note.packet_id).collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    NotePacket::query().filter(NotePacket::id.is_in(ids)).get().await
}

async fn cards(found: &[Note]) -> laravel::Result<Vec<Value>> {
    let packets = packets_for(found).await?;
    Ok(found
        .iter()
        .map(|note| {
            note_card(
                note,
                note.packet_id
                    .and_then(|id| packets.iter().find(|packet| packet.id == id)),
            )
        })
        .collect())
}

#[laravel::query]
pub struct IndexQuery {
    q: Option<String>,
    kind: Option<String>,
    more: Option<u64>,
}

/// `GET /notes`.
pub async fn index(Query(query): Query<IndexQuery>) -> laravel::Result<Page> {
    let q = clean(&query.q);
    let kind = query
        .kind
        .filter(|kind| kind == "packet" || notes::KINDS.iter().any(|(key, _)| key == kind));
    let limit = PAGE * (query.more.unwrap_or(0).min(20) + 1);
    let mut has_more = false;
    let mut items: Vec<Value> = Vec::new();

    if kind.as_deref() == Some("packet") {
        let packets = match &q {
            Some(q) => search::packets(q, limit).await?,
            None => {
                NotePacket::query()
                    .filter(NotePacket::deleted_at.is_null())
                    .order_by(NotePacket::created_at.desc())
                    .limit(limit + 1)
                    .get()
                    .await?
            }
        };
        has_more = q.is_none() && packets.len() as u64 > limit;
        for packet in packets.iter().take(limit as usize) {
            items.push(json!({ "type": "packet", "packet": packet_card(packet).await? }));
        }
    } else if let Some(q) = &q {
        let found = search::notes(q, kind.as_deref(), limit).await?;
        for card in cards(&found).await? {
            items.push(json!({ "type": "note", "note": card }));
        }
    } else if let Some(kind) = &kind {
        let found = Note::query()
            .filter(Note::deleted_at.is_null())
            .filter(Note::status.eq("ready"))
            .filter(Note::kind.eq(kind.as_str()))
            .order_by(Note::created_at.desc())
            .limit(limit + 1)
            .get()
            .await?;
        has_more = found.len() as u64 > limit;
        for card in cards(&found[..found.len().min(limit as usize)]).await? {
            items.push(json!({ "type": "note", "note": card }));
        }
    } else {
        // Everything, newest first: standalone notes and packets, so a packet's notes show once.
        let found = Note::query()
            .filter(Note::deleted_at.is_null())
            .filter(Note::status.eq("ready"))
            .filter(Note::packet_id.is_null())
            .order_by(Note::created_at.desc())
            .limit(limit + 1)
            .get()
            .await?;
        let packets = NotePacket::query()
            .filter(NotePacket::deleted_at.is_null())
            .order_by(NotePacket::created_at.desc())
            .limit(limit + 1)
            .get()
            .await?;
        let mut merged: Vec<(laravel::time::Timestamp, Value)> = Vec::new();
        for card in cards(&found).await? {
            let at = card["createdAt"].clone();
            merged.push((
                serde_json::from_value(at).unwrap_or_default(),
                json!({ "type": "note", "note": card }),
            ));
        }
        for packet in &packets {
            merged.push((
                packet.created_at,
                json!({ "type": "packet", "packet": packet_card(packet).await? }),
            ));
        }
        merged.sort_by_key(|item| std::cmp::Reverse(item.0));
        has_more = merged.len() as u64 > limit;
        items = merged.into_iter().take(limit as usize).map(|(_, item)| item).collect();
    }

    let since = laravel::now() - 24.hours();
    let flight = Note::query()
        .filter(Note::deleted_at.is_null())
        .filter(laravel::db::any([
            Note::status.is_in(IN_FLIGHT.iter().copied()),
            laravel::db::all([Note::status.eq("failed"), Note::updated_at.ge(since)]),
        ]))
        .order_by(Note::updated_at.desc())
        .limit(12)
        .get()
        .await?;

    let mut counts = serde_json::Map::new();
    for (key, _) in notes::KINDS {
        let count = Note::query()
            .filter(Note::deleted_at.is_null())
            .filter(Note::status.eq("ready"))
            .filter(Note::kind.eq(*key))
            .count()
            .await?;
        counts.insert((*key).to_owned(), json!(count));
    }
    counts.insert(
        "packet".into(),
        json!(
            NotePacket::query()
                .filter(NotePacket::deleted_at.is_null())
                .count()
                .await?
        ),
    );
    let trashed = Note::query().filter(Note::deleted_at.is_not_null()).count().await?
        + NotePacket::query()
            .filter(NotePacket::deleted_at.is_not_null())
            .count()
            .await?;

    Ok(inertia::render(
        "Notes/Index",
        props! {
            items => items,
            hasMore => has_more,
            inFlight => cards(&flight).await?,
            counts => Value::Object(counts),
            trashed => trashed,
            query => json!({ "q": q, "kind": kind, "more": query.more.unwrap_or(0) }),
            kinds => notes::KINDS.iter().map(|(value, label)| json!({ "value": value, "label": label })).collect::<Vec<_>>(),
        },
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct CaptureForm {
    #[serde(default)]
    files: Vec<UploadedFile>,
    text: Option<String>,
    url: Option<String>,
    user_notes: Option<String>,
    title: Option<String>,
    description: Option<String>,
}

fn check_files(files: &[UploadedFile], errors: &mut InvalidInput) {
    if files.len() > notes::MAX_FILES {
        errors.add("files", format!("Add at most {} files at a time.", notes::MAX_FILES));
    }
    for file in files {
        let name = file.client_name();
        if file.size() > notes::MAX_FILE_BYTES {
            errors.add("files", format!("{name} is over 40 MB."));
        } else if notes::forbidden(name) {
            errors.add("files", format!("{name} is a kind of file Notes doesn't keep."));
        }
    }
}

fn check_user_notes(value: &Option<String>, errors: &mut InvalidInput) {
    if value
        .as_deref()
        .is_some_and(|text| text.chars().count() > notes::MAX_USER_NOTES_CHARS)
    {
        errors.add("user_notes", "Keep your notes under 20,000 characters.");
    }
}

/// `POST /notes`: a link, pasted text, or one or more files.
pub async fn store(Valid(form): Valid<CaptureForm>) -> laravel::Result<Redirect> {
    let mut errors = InvalidInput::new();
    let user_notes = clean(&form.user_notes);
    check_user_notes(&user_notes, &mut errors);
    if !form.files.is_empty() {
        check_files(&form.files, &mut errors);
        checked(errors)?;
        let title = clean(&form.title);
        let packet = if form.files.len() > 1 || title.is_some() {
            let first = form.files[0].client_name();
            let fallback = format!(
                "{}{}",
                first.chars().take(60).collect::<String>(),
                if form.files.len() > 1 {
                    format!(" + {} more", form.files.len() - 1)
                } else {
                    String::new()
                }
            );
            Some(
                notes::new_packet(
                    title.as_deref().unwrap_or(&fallback),
                    clean(&form.description).as_deref(),
                )
                .await?,
            )
        } else {
            None
        };
        let mut last = None;
        for file in &form.files {
            let bytes = file.bytes().await?;
            let name = file.client_name();
            last = Some(
                notes::capture_file(
                    &bytes,
                    file.content_type(),
                    name,
                    user_notes.as_deref(),
                    packet.as_ref().map(|p| p.id),
                )
                .await?,
            );
        }
        return Ok(match (packet, last) {
            (Some(packet), _) => Redirect::to(format!("/notes/packets/{}", packet.id)),
            (None, Some(note)) => Redirect::to(format!("/notes/{}", note.id)),
            _ => Redirect::to("/notes"),
        }
        .with("status", "Saved. Reading it now."));
    }
    if let Some(url) = clean(&form.url) {
        let parsed = url::Url::parse(&url)
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https") && url.host().is_some());
        if parsed.is_none() {
            errors.add("url", "Enter a full web address, starting with https://.");
        }
        checked(errors)?;
        let note = notes::capture_link(&url, user_notes.as_deref()).await?;
        return Ok(Redirect::to(format!("/notes/{}", note.id)).with("status", "Saved. Reading the page now."));
    }
    let Some(text) = clean(&form.text) else {
        errors.add("text", "Add a file, a link or some text.");
        return Err(errors.into());
    };
    if text.chars().count() > notes::MAX_TEXT_CHARS {
        errors.add("text", "That text is too long. Save it as a file instead.");
    }
    checked(errors)?;
    let name = format!("paste-{}.txt", laravel::now().strftime("%Y%m%d-%H%M%S"));
    let note = notes::capture_text(&text, &name, user_notes.as_deref(), None).await?;
    Ok(Redirect::to(format!("/notes/{}", note.id)).with("status", "Saved. Reading it now."))
}

async fn note(id: u64) -> laravel::Result<Note> {
    Note::find(id).await?.ok_or_else(|| laravel::abort(404))
}

async fn packet(id: u64) -> laravel::Result<NotePacket> {
    NotePacket::find(id).await?.ok_or_else(|| laravel::abort(404))
}

/// `GET /notes/{id}`.
pub async fn show(Params(id): Params<u64>) -> laravel::Result<Page> {
    let found = note(id).await?;
    let parent = match found.packet_id {
        Some(packet_id) => NotePacket::find(packet_id).await?,
        None => None,
    };
    Ok(inertia::render(
        "Notes/Show",
        props! {
            note => json!({
                "id": found.id,
                "kind": found.kind,
                "title": found.display_title(),
                "caption": found.ai_caption,
                "summary": found.ai_summary,
                "tags": found.tags(),
                "aliases": found.ai_aliases.as_ref().map(|list| list.0.clone()).unwrap_or_default(),
                "entities": found.ai_entities.as_ref().map(|list| list.0.clone()).unwrap_or_default(),
                "text": found.raw_text,
                "userNotes": found.user_notes,
                "status": found.status,
                "error": found.error,
                "sourceUrl": found.source_url,
                "host": host(found.source_url.as_deref()),
                "fileName": found.original_filename,
                "mime": found.mime,
                "sizeBytes": found.size_bytes,
                "hasFile": found.storage_path.is_some(),
                "inline": inline(found.mime.as_deref()),
                "packet": parent.as_ref().map(|packet| json!({ "id": packet.id, "title": packet.display_title() })),
                "createdAt": found.created_at,
                "deletedAt": found.deleted_at,
            }),
            maxUserNotes => notes::MAX_USER_NOTES_CHARS,
        },
    ))
}

/// Images (never SVG), video and PDFs open in the page; everything else downloads.
fn inline(mime: Option<&str>) -> bool {
    match mime.unwrap_or_default() {
        "image/svg+xml" => false,
        mime => mime.starts_with("image/") || mime.starts_with("video/") || mime == "application/pdf",
    }
}

#[laravel::query]
pub struct FileQuery {
    download: Option<bool>,
}

/// `GET /notes/{id}/file`: the original file, shown inline only when that is safe.
pub async fn file(Params(id): Params<u64>, Query(query): Query<FileQuery>) -> laravel::Result<Response> {
    let found = note(id).await?;
    let Some(path) = found.storage_path.as_deref() else {
        return Err(laravel::abort(404));
    };
    let name = found.original_filename.clone().unwrap_or_else(|| "note".into());
    let mut response = if inline(found.mime.as_deref()) && !query.download.unwrap_or(false) {
        storage::response(path)?.into_response()
    } else {
        storage::download(path)?.name(name).into_response()
    };
    let headers = response.headers_mut();
    headers.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    headers.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    headers.insert(
        "content-security-policy",
        HeaderValue::from_static("sandbox; default-src 'none'; img-src 'self'; media-src 'self'"),
    );
    headers.insert("cache-control", HeaderValue::from_static("private, max-age=86400"));
    Ok(response)
}

/// `POST /notes/{id}/reindex`: read the note again from scratch.
pub async fn reindex(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let mut found = note(id).await?;
    if found.deleted_at.is_some() {
        return Ok(Redirect::back().with("error", "Restore the note first."));
    }
    if found.kind != "text" {
        update!(found {
            raw_text: None::<String>
        })
        .await?;
    }
    update!(found {
        status: "queued",
        error: None::<String>
    })
    .await?;
    IngestNote { note_id: found.id }.dispatch().await?;
    Ok(Redirect::back().with("status", "Reading it again."))
}

#[laravel::input]
#[validate(authenticated)]
pub struct MineForm {
    user_notes: Option<String>,
}

/// `PUT /notes/{id}/mine`: the owner's own notes. Saving re-embeds the note.
pub async fn save_mine(Params(id): Params<u64>, Valid(form): Valid<MineForm>) -> laravel::Result<Redirect> {
    let mut found = note(id).await?;
    let mine = clean(&form.user_notes);
    let mut errors = InvalidInput::new();
    check_user_notes(&mine, &mut errors);
    checked(errors)?;
    update!(found { user_notes: mine }).await?;
    notes::ingest::reembed(&mut found).await?;
    Ok(Redirect::back().with("status", "Saved."))
}

#[laravel::input]
#[validate(authenticated)]
pub struct TextForm {
    text: Option<String>,
}

/// `PUT /notes/{id}/text`: edits the note's text, then catalogs it again from the edit.
pub async fn save_text(Params(id): Params<u64>, Valid(form): Valid<TextForm>) -> laravel::Result<Redirect> {
    let mut found = note(id).await?;
    let mut errors = InvalidInput::new();
    let text = form
        .text
        .as_deref()
        .unwrap_or_default()
        .replace("\r\n", "\n")
        .trim()
        .to_owned();
    if text.is_empty() {
        errors.add("text", "The text can't be empty.");
    } else if text.len() > 2 * 1024 * 1024 {
        errors.add("text", "That text is over 2 MB.");
    }
    if found.deleted_at.is_some() {
        errors.add("text", "Restore the note first.");
    }
    checked(errors)?;
    if found.kind == "text"
        && let Some(path) = found.storage_path.as_deref()
    {
        storage::put(path, text.as_bytes()).await?;
    }
    let size = if found.kind == "text" {
        text.len() as i64
    } else {
        found.size_bytes
    };
    update!(found {
        raw_text: Some(text),
        size_bytes: size,
        status: "queued",
        error: None::<String>
    })
    .await?;
    RecatalogNote { note_id: found.id }.dispatch().await?;
    Ok(Redirect::back().with("status", "Saved. Cataloging it again."))
}

#[laravel::input]
#[validate(authenticated)]
pub struct AddForm {
    #[serde(default)]
    files: Vec<UploadedFile>,
    text: Option<String>,
}

async fn add_to(packet: &NotePacket, form: &AddForm) -> laravel::Result<usize> {
    let mut added = 0;
    for file in &form.files {
        let bytes = file.bytes().await?;
        notes::capture_file(&bytes, file.content_type(), file.client_name(), None, Some(packet.id)).await?;
        added += 1;
    }
    if let Some(text) = clean(&form.text) {
        let name = format!("addendum-{}.md", laravel::now().strftime("%Y%m%d-%H%M%S"));
        notes::capture_text(&text, &name, None, Some(packet.id)).await?;
        added += 1;
    }
    Ok(added)
}

fn check_add(form: &AddForm) -> laravel::Result<()> {
    let mut errors = InvalidInput::new();
    check_files(&form.files, &mut errors);
    let text = clean(&form.text);
    if form.files.is_empty() && text.is_none() {
        errors.add("files", "Add a file or some text.");
    }
    if text.is_some_and(|text| text.chars().count() > notes::MAX_TEXT_CHARS) {
        errors.add("text", "That text is too long. Save it as a file instead.");
    }
    checked(errors)
}

/// `POST /notes/{id}/add`: the note becomes a packet, with the new files and text beside it.
pub async fn add(Params(id): Params<u64>, Valid(form): Valid<AddForm>) -> laravel::Result<Redirect> {
    let mut found = note(id).await?;
    check_add(&form)?;
    let target = match found.packet_id {
        Some(packet_id) => packet(packet_id).await?,
        None => notes::make_packet(&mut found).await?,
    };
    let added = add_to(&target, &form).await?;
    Ok(Redirect::to(format!("/notes/packets/{}", target.id)).with(
        "status",
        format!("Added {added}. The packet catalogs again once they're read."),
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct DeleteForm {
    with_notes: Option<bool>,
}

/// `DELETE /notes/{id}`: to the trash, or for good when it's already there.
pub async fn destroy(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let mut found = note(id).await?;
    if found.deleted_at.is_some() {
        notes::purge(found).await?;
        return Ok(Redirect::to("/notes/trash").with("status", "Deleted for good."));
    }
    notes::trash(&mut found).await?;
    Ok(Redirect::to("/notes").with("status", "Moved to the trash."))
}

/// `POST /notes/{id}/restore`.
pub async fn restore(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let mut found = note(id).await?;
    notes::restore(&mut found).await?;
    Ok(Redirect::back().with("status", "Restored."))
}

/// `GET /notes/packets/{id}`.
pub async fn show_packet(Params(id): Params<u64>) -> laravel::Result<Page> {
    let found = packet(id).await?;
    let members = Note::query()
        .filter(Note::packet_id.eq(found.id))
        .filter(Note::deleted_at.is_null())
        .order_by(Note::id.asc())
        .get()
        .await?;
    let stuck = members
        .iter()
        .filter(|note| note.status == "failed" || IN_FLIGHT.contains(&note.status.as_str()))
        .count();
    Ok(inertia::render(
        "Notes/Packet",
        props! {
            packet => json!({
                "id": found.id,
                "title": found.display_title(),
                "userTitle": found.title,
                "description": found.description,
                "caption": found.ai_caption,
                "summary": found.ai_summary,
                "tags": found.ai_tags.as_ref().map(|tags| tags.0.clone()).unwrap_or_default(),
                "status": found.status,
                "error": found.error,
                "stuck": stuck,
                "createdAt": found.created_at,
                "deletedAt": found.deleted_at,
            }),
            notes => members.iter().map(|note| note_card(note, None)).collect::<Vec<_>>(),
        },
    ))
}

/// `POST /notes/packets/{id}/reindex`: read stuck notes again, then catalog the packet.
pub async fn reindex_packet(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let found = packet(id).await?;
    let stuck = Note::query()
        .filter(Note::packet_id.eq(found.id))
        .filter(Note::deleted_at.is_null())
        .filter(Note::status.ne("ready"))
        .get()
        .await?;
    let count = stuck.len();
    for mut note in stuck {
        update!(note {
            status: "queued",
            error: None::<String>
        })
        .await?;
        IngestNote { note_id: note.id }.dispatch().await?;
    }
    notes::settle_packet(found.id).await?;
    Ok(Redirect::back().with(
        "status",
        if count == 0 {
            "Cataloging the packet again.".to_owned()
        } else {
            format!("Reading {count} again, then cataloging the packet.")
        },
    ))
}

/// `POST /notes/packets/{id}/add`.
pub async fn add_packet(Params(id): Params<u64>, Valid(form): Valid<AddForm>) -> laravel::Result<Redirect> {
    let found = packet(id).await?;
    check_add(&form)?;
    let added = add_to(&found, &form).await?;
    Ok(Redirect::back().with(
        "status",
        format!("Added {added}. The packet catalogs again once they're read."),
    ))
}

/// `DELETE /notes/packets/{id}`.
pub async fn destroy_packet(Params(id): Params<u64>, Valid(form): Valid<DeleteForm>) -> laravel::Result<Redirect> {
    let mut found = packet(id).await?;
    let with_notes = form.with_notes.unwrap_or(false);
    if found.deleted_at.is_some() {
        notes::purge_packet(found, with_notes).await?;
        return Ok(Redirect::to("/notes/trash").with("status", "Deleted for good."));
    }
    notes::trash_packet(&mut found, with_notes).await?;
    Ok(Redirect::to("/notes").with("status", "Moved to the trash."))
}

/// `POST /notes/packets/{id}/restore`.
pub async fn restore_packet(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let mut found = packet(id).await?;
    notes::restore_packet(&mut found).await?;
    Ok(Redirect::back().with("status", "Restored."))
}

/// `GET /notes/trash`.
pub async fn trash() -> laravel::Result<Page> {
    let trashed = Note::query()
        .filter(Note::deleted_at.is_not_null())
        .order_by(Note::deleted_at.desc())
        .limit(200)
        .get()
        .await?;
    let packets = NotePacket::query()
        .filter(NotePacket::deleted_at.is_not_null())
        .order_by(NotePacket::deleted_at.desc())
        .limit(200)
        .get()
        .await?;
    let mut packet_cards = Vec::new();
    for packet in &packets {
        packet_cards.push(packet_card(packet).await?);
    }
    Ok(inertia::render(
        "Notes/Trash",
        props! {
            notes => cards(&trashed).await?,
            packets => packet_cards,
            days => notes::TRASH_DAYS,
        },
    ))
}

/// `POST /notes/{id}/tasks`: reads the note for tasks to approve in Tasks.
pub async fn find_tasks(
    laravel::auth::Authenticated(user): laravel::auth::Authenticated<crate::models::User>,
    Params(id): Params<u64>,
) -> laravel::Result<Redirect> {
    let found = note(id).await?;
    let text = [
        Some(format!("Note: {}", found.display_title())),
        found.ai_summary.clone(),
        found.user_notes.clone().map(|mine| format!("My notes: {mine}")),
        found.raw_text.clone(),
    ]
    .into_iter()
    .flatten()
    .filter(|part| !part.trim().is_empty())
    .collect::<Vec<_>>()
    .join("\n\n");
    if found.raw_text.as_deref().unwrap_or("").trim().is_empty() && found.user_notes.is_none() {
        return Ok(Redirect::back().with("error", "This note has no text to read yet."));
    }
    crate::tasks::extract::ExtractTasks {
        user_id: user.id,
        text,
        source: crate::models::TaskSource::Note,
        source_id: Some(found.id as i64),
    }
    .dispatch()
    .await?;
    Ok(Redirect::back().with("status", "Looking for tasks. They appear in Tasks to approve."))
}
