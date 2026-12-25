use laravel::model::model;
use laravel::time::Timestamp;

#[model]
pub struct ServerSnapshot {
    pub id: u64,
    /// The snapshot as JSON, in the shape `server::snapshot` builds.
    pub data: Option<String>,
    pub ok: bool,
    /// `unreachable` or `failed` when the last check went wrong.
    pub reason: Option<String>,
    pub error: Option<String>,
    pub checked_at: Option<Timestamp>,
    pub ok_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
