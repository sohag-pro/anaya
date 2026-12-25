use laravel::db::{self, Driver, Transaction};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    if tx.driver() == Driver::Postgres {
        tx.schema().ensure_vector_extension().await?;
    }

    // A group of notes captured together, with its own catalog and search entry.
    tx.schema()
        .create("note_packets", |table| {
            table.id();
            table.string("title").length(500);
            table.text("description").nullable();
            table.text("ai_title").nullable();
            table.text("ai_caption").nullable();
            table.text("ai_summary").nullable();
            table.jsonb("ai_tags").nullable();
            table.text("search_blob").nullable();
            // queued, cataloging, ready or failed.
            table.string("status").length(16).default("queued");
            table.text("error").nullable();
            table.vector("embedding", 768).nullable();
            table.timestamp("deleted_at").nullable();
            table.timestamps();
            table.index(["status"]);
        })
        .await?;

    tx.schema()
        .create("notes", |table| {
            table.id();
            table.foreign_id("packet_id").nullable().references("note_packets").null_on_delete();
            // image, text, doc, video or link.
            table.string("kind").length(10);
            table.string("title").length(500).nullable();
            table.string("source_url").length(2048).nullable();
            table.string("original_filename").length(500).nullable();
            table.string("storage_path").length(1024).nullable();
            table.string("mime").length(100).nullable();
            table.big_integer("size_bytes").default(0);
            table.text("raw_text").nullable();
            table.text("ai_title").nullable();
            table.text("ai_caption").nullable();
            table.text("ai_summary").nullable();
            table.jsonb("ai_tags").nullable();
            table.jsonb("ai_aliases").nullable();
            table.jsonb("ai_entities").nullable();
            table.text("search_blob").nullable();
            // The owner's own words about the note. Searchable.
            table.text("user_notes").nullable();
            // queued, extracting, cataloging, embedding, ready or failed.
            table.string("status").length(16).default("queued");
            table.text("error").nullable();
            table.vector("embedding", 768).nullable();
            table.timestamp("deleted_at").nullable();
            table.timestamps();
            table.index(["kind", "created_at"]);
            table.index(["status"]);
            table.index(["packet_id", "created_at"]);
        })
        .await?;

    // Weighted full-text search: titles and the catalog above the extracted text.
    db::query!(
        "ALTER TABLE notes ADD COLUMN search tsvector GENERATED ALWAYS AS (
            setweight(to_tsvector('simple', coalesce(ai_title, '') || ' ' || coalesce(title, '') || ' ' || coalesce(original_filename, '')), 'A') ||
            setweight(to_tsvector('simple', coalesce(ai_caption, '') || ' ' || coalesce(ai_summary, '') || ' ' || coalesce(user_notes, '')), 'B') ||
            setweight(to_tsvector('simple', coalesce(search_blob, '')), 'C') ||
            setweight(to_tsvector('simple', left(coalesce(raw_text, ''), 200000)), 'D')
        ) STORED"
    )
    .statement()
    .await?;
    db::query!("CREATE INDEX notes_search_index ON notes USING gin (search)").statement().await?;
    db::query!(
        "ALTER TABLE note_packets ADD COLUMN search tsvector GENERATED ALWAYS AS (
            setweight(to_tsvector('simple', coalesce(ai_title, '') || ' ' || title), 'A') ||
            setweight(to_tsvector('simple', coalesce(description, '') || ' ' || coalesce(ai_caption, '') || ' ' || coalesce(ai_summary, '')), 'B') ||
            setweight(to_tsvector('simple', coalesce(search_blob, '')), 'C')
        ) STORED"
    )
    .statement()
    .await?;
    db::query!("CREATE INDEX note_packets_search_index ON note_packets USING gin (search)").statement().await?;
    db::query!("CREATE INDEX notes_embedding_index ON notes USING hnsw (embedding vector_cosine_ops)").statement().await?;

    tx.schema()
        .create("note_person", |table| {
            table.foreign_id("note_id").references("notes").cascade_on_delete();
            table.foreign_id("person_id").references("people").cascade_on_delete();
            table.timestamps();
            table.primary(["note_id", "person_id"]);
            table.index(["person_id"]);
        })
        .await?;
    Ok(())
}
