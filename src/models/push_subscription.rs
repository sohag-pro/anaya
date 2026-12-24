use laravel::model::model;
use laravel::time::Timestamp;

/// A browser that agreed to receive notifications, as `pushManager.subscribe` reported it.
#[model]
pub struct PushSubscription {
    pub id: u64,
    pub user_id: u64,
    /// The push service URL. It identifies the browser, so it stays on the server.
    #[serde(skip)]
    pub endpoint: String,
    #[serde(skip)]
    pub p256dh: String,
    #[serde(skip)]
    pub auth: String,
    pub label: String,
    pub last_used_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
