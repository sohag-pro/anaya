use laravel::model::model;
use laravel::time::Timestamp;

/// A browser the operator chose to trust after a two-factor check. Only the SHA-256 hash of the
/// cookie's token is stored.
#[model]
pub struct TrustedDevice {
    pub id: u64,
    pub user_id: u64,
    #[serde(skip)]
    pub token_hash: String,
    pub user_agent: Option<String>,
    pub ip_address: Option<String>,
    pub expires_at: Timestamp,
    pub last_used_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
