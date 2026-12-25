use laravel::config::Section;

/// Power watches mains with a smart plug on raw grid power, outside the battery backup. A small
/// sidecar on the LAN polls the plug and posts readings to `/api/power/ingest`.
#[derive(Debug, Clone, Section)]
pub struct Power {
    /// The bearer token the sidecar sends. The ingest endpoint refuses everything until it is set.
    #[env("GRID_INGEST_TOKEN")]
    pub ingest_token: Option<String>,
    #[env("GRID_DEVICE", default = "smart-plug-ac")]
    pub device: String,
    /// Seconds of plug silence before an outage opens.
    #[env("GRID_OUTAGE_AFTER", default = 18)]
    pub outage_after_seconds: i64,
    /// Seconds into an outage before it alerts. Shorter blips never alert.
    #[env("GRID_ALERT_AFTER", default = 18)]
    pub alert_after_seconds: i64,
    /// Seconds without any reading before the sidecar counts as offline.
    #[env("GRID_STALE_AFTER", default = 90)]
    pub stale_after_seconds: i64,
    /// A gap in readings this long during an outage means the battery ran out and Anaya went dark.
    #[env("GRID_BLACKOUT_AFTER")]
    pub blackout_after_seconds: Option<i64>,
    #[env("GRID_VOLT_LOW", default = 200)]
    pub volt_low: i64,
    #[env("GRID_VOLT_HIGH", default = 250)]
    pub volt_high: i64,
    /// Volts back inside the band before a voltage event clears.
    #[env("GRID_VOLT_HYS", default = 5)]
    pub volt_hysteresis: i64,
    /// Alert when the sidecar goes quiet. Off by default: silence alone isn't an outage.
    #[env("GRID_ALERT_SENTINEL", default = false)]
    pub alert_sentinel: bool,
    #[env("GRID_RAW_RETAIN_DAYS", default = 30)]
    pub raw_retain_days: i64,
    #[env("GRID_ROLLUP_RETAIN_DAYS", default = 1200)]
    pub rollup_retain_days: i64,
}

impl Power {
    pub fn configured(&self) -> bool {
        self.ingest_token
            .as_deref()
            .is_some_and(|token| !token.trim().is_empty())
    }

    pub fn blackout_after(&self) -> i64 {
        self.blackout_after_seconds.unwrap_or(self.stale_after_seconds)
    }
}
