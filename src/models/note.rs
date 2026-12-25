use laravel::db::{Json, Vector};
use laravel::model::model;
use laravel::time::Timestamp;

#[model]
pub struct Note {
    pub id: u64,
    pub packet_id: Option<u64>,
    pub kind: String,
    pub title: Option<String>,
    pub source_url: Option<String>,
    pub original_filename: Option<String>,
    pub storage_path: Option<String>,
    pub mime: Option<String>,
    pub size_bytes: i64,
    pub raw_text: Option<String>,
    pub ai_title: Option<String>,
    pub ai_caption: Option<String>,
    pub ai_summary: Option<String>,
    pub ai_tags: Option<Json<Vec<String>>>,
    pub ai_aliases: Option<Json<Vec<String>>>,
    pub ai_entities: Option<Json<Vec<String>>>,
    pub search_blob: Option<String>,
    pub user_notes: Option<String>,
    pub status: String,
    pub error: Option<String>,
    pub embedding: Option<Vector>,
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "note_packets")]
pub struct NotePacket {
    pub id: u64,
    pub title: String,
    pub description: Option<String>,
    pub ai_title: Option<String>,
    pub ai_caption: Option<String>,
    pub ai_summary: Option<String>,
    pub ai_tags: Option<Json<Vec<String>>>,
    pub search_blob: Option<String>,
    pub status: String,
    pub error: Option<String>,
    pub embedding: Option<Vector>,
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Note {
    /// The name the owner sees: the catalog's title, then the captured title, file name or link.
    pub fn display_title(&self) -> String {
        [&self.ai_title, &self.title, &self.original_filename, &self.source_url]
            .into_iter()
            .flatten()
            .map(|text| text.trim())
            .find(|text| !text.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Note {}", self.id))
    }

    pub fn tags(&self) -> Vec<String> {
        self.ai_tags.as_ref().map(|tags| tags.0.clone()).unwrap_or_default()
    }
}

impl NotePacket {
    pub fn display_title(&self) -> String {
        self.ai_title
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .unwrap_or(self.title.trim())
            .to_owned()
    }
}
