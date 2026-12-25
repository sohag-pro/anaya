use laravel::config::Section;

/// The GPS tracker behind Car: a GPSWOX-style platform with a read-only REST API. Without a base URL
/// and either an API hash or a login, Car shows how to set it up.
#[derive(Debug, Clone, Section)]
pub struct Car {
    /// The tracker platform's address, such as `https://tracker.example.com`.
    #[env("CAR_TRACKER_URL")]
    pub url: Option<String>,
    /// A `user_api_hash` from the platform. Anaya signs in with the email and password when it is
    /// blank or stops working.
    #[env("CAR_TRACKER_API_HASH")]
    pub api_hash: Option<String>,
    #[env("CAR_TRACKER_EMAIL")]
    pub email: Option<String>,
    #[env("CAR_TRACKER_PASSWORD")]
    pub password: Option<String>,
    #[env("CAR_TRACKER_TIMEOUT", default = 15)]
    pub timeout_seconds: i64,
    /// The report type that sums up a day of driving. Type 3 is "general information".
    #[env("CAR_TRIPS_REPORT_TYPE", default = 3)]
    pub trips_report_type: i64,
    /// Speed at or above which a banked position counts as moving, when the report is missing.
    #[env("CAR_MOVING_SPEED", default = 3)]
    pub moving_speed_kmh: i64,
    /// Tracker events closer together than this count as one alert.
    #[env("CAR_EVENT_WINDOW", default = 300)]
    pub event_window_seconds: i64,
    #[env("CAR_EVENT_SCAN_HOURS", default = 48)]
    pub event_scan_hours: i64,
    /// Days before a service's due date that it alerts.
    #[env("CAR_SERVICE_LEAD_DAYS", default = 14)]
    pub service_lead_days: i64,
    #[env("CAR_POSITIONS_RETAIN_DAYS", default = 90)]
    pub positions_retain_days: i64,
    #[env("CAR_EVENTS_RETAIN_DAYS", default = 365)]
    pub events_retain_days: i64,
}

impl Car {
    pub fn configured(&self) -> bool {
        let filled = |value: &Option<String>| value.as_deref().is_some_and(|text| !text.trim().is_empty());
        filled(&self.url) && (filled(&self.api_hash) || (filled(&self.email) && filled(&self.password)))
    }

    pub fn url(&self) -> String {
        self.url
            .as_deref()
            .unwrap_or_default()
            .trim()
            .trim_end_matches('/')
            .to_owned()
    }
}
