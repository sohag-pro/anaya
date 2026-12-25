use laravel::model::model;
use laravel::time::Timestamp;

/// A WebAuthn credential that signs the operator in on its own: the device checks a fingerprint,
/// face or PIN, so it stands for both the password and the code.
#[model]
pub struct Passkey {
    pub id: u64,
    pub user_id: u64,
    pub name: String,
    /// The credential id, base64url encoded, as the browser reports it.
    pub credential_id: String,
    /// The serialized `webauthn_rs` passkey, with its public key and signature counter.
    #[serde(skip)]
    pub credential: String,
    pub last_used_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
