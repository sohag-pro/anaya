use laravel::config::Section;

/// Web push. Without both keys, push is off and the app never offers it.
#[derive(Debug, Clone, Section)]
pub struct Push {
    /// Who push services contact about this sender, as a `mailto:` or `https:` URL.
    #[env("WEBPUSH_VAPID_SUBJECT")]
    pub subject: Option<String>,
    /// The VAPID public key, base64url, as `push:vapid` prints it.
    #[env("WEBPUSH_VAPID_PUBLIC_KEY")]
    pub public_key: Option<String>,
    /// The VAPID private key, base64url.
    #[env("WEBPUSH_VAPID_PRIVATE_KEY")]
    pub private_key: Option<String>,
    /// How long a push service keeps a message for a browser that is offline.
    #[env("WEBPUSH_TTL_SECONDS", default = 86400)]
    pub ttl_seconds: u64,
}

impl Push {
    pub fn enabled(&self) -> bool {
        self.public_key.as_deref().is_some_and(|key| !key.is_empty())
            && self.private_key.as_deref().is_some_and(|key| !key.is_empty())
    }
}
