use laravel::config::Section;

/// The OneUptime project that Services mirrors. Without all three, Services shows how to set it up.
#[derive(Debug, Clone, Section)]
pub struct Uptime {
    /// The OneUptime address, such as `https://status.example.com`.
    #[env("ONEUPTIME_URL")]
    pub url: Option<String>,
    #[env("ONEUPTIME_PROJECT_ID")]
    pub project_id: Option<String>,
    /// A project API key with read access to monitors and their status timeline.
    #[env("ONEUPTIME_API_KEY")]
    pub api_key: Option<String>,
    #[env("ONEUPTIME_TIMEOUT", default = 15)]
    pub timeout_seconds: i64,
    /// Hours between digests, from 1 to 12.
    #[env("UPTIME_DIGEST_HOURS", default = 2)]
    pub digest_every_hours: i64,
    /// Flagged events older than this never go out.
    #[env("UPTIME_DIGEST_STALE_HOURS", default = 48)]
    pub digest_stale_hours: i64,
    /// Report degraded monitors as well as offline ones.
    #[env("UPTIME_ALERT_DEGRADED", default = true)]
    pub alert_degraded: bool,
}

impl Uptime {
    pub fn configured(&self) -> bool {
        [&self.url, &self.project_id, &self.api_key]
            .iter()
            .all(|value| value.as_deref().is_some_and(|text| !text.trim().is_empty()))
    }

    /// The base address without a trailing slash.
    pub fn base(&self) -> String {
        self.url.as_deref().unwrap_or_default().trim_end_matches('/').to_owned()
    }
}
