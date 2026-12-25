use laravel::config::Section;

/// Runner: the separate host that runs repository code in rootful Podman containers, driven over SSH.
#[derive(Debug, Clone, Section)]
pub struct Runner {
    /// Off until a runner host is set up. While off nothing is sent to the host and every action is refused.
    #[env("RUNNER_ENABLED", default = false)]
    pub enabled: bool,
    /// The runner's host name or address.
    #[env("RUNNER_HOST")]
    pub host: Option<String>,
    /// The SSH user. sudoers lets it run podman, podman-compose, rsync and the firewall helper.
    #[env("RUNNER_USER", default = "runner")]
    pub user: String,
    /// The private key file for that user, mode 0600, owned by the user the app runs as.
    #[env("RUNNER_KEY")]
    pub key: Option<String>,
    /// How many environments may be up at once. More wait in a queue.
    #[env("RUNNER_MAX_RUNNING", default = 2)]
    pub max_running: u64,
    /// Minutes with no command before a ready environment is stopped. It starts again on its next command.
    #[env("RUNNER_IDLE_STOP_MINUTES", default = 30)]
    pub idle_stop_minutes: i64,
    /// Minutes an environment whose owner is done is kept before it is destroyed.
    #[env("RUNNER_TEARDOWN_GRACE_MINUTES", default = 30)]
    pub teardown_grace_minutes: i64,
    /// Hours before an idle or unlabelled container counts as an orphan.
    #[env("RUNNER_ORPHAN_TTL_HOURS", default = 24)]
    pub orphan_ttl_hours: i64,
    /// Days an unused environment image is kept.
    #[env("RUNNER_IMAGE_TTL_DAYS", default = 14)]
    pub image_ttl_days: i64,
    /// Minutes the runner may be unreachable before the owner hears about it.
    #[env("RUNNER_DOWN_ALERT_MINUTES", default = 10)]
    pub down_alert_minutes: i64,
    /// Disk use on the runner, in percent, that sends an alert once a day.
    #[env("RUNNER_DISK_ALERT_PCT", default = 80)]
    pub disk_alert_pct: u64,
}

impl Runner {
    pub fn host(&self) -> Option<&str> {
        self.host.as_deref().map(str::trim).filter(|host| !host.is_empty())
    }

    pub fn key(&self) -> Option<&str> {
        self.key.as_deref().map(str::trim).filter(|key| !key.is_empty())
    }

    /// Turned on with a host and a key.
    pub fn configured(&self) -> bool {
        self.enabled && self.host().is_some() && self.key().is_some()
    }

    /// The variables still missing, for the Settings screen.
    pub fn missing(&self) -> Vec<&'static str> {
        let mut missing = Vec::new();
        if !self.enabled {
            missing.push("RUNNER_ENABLED");
        }
        if self.host().is_none() {
            missing.push("RUNNER_HOST");
        }
        if self.key().is_none() {
            missing.push("RUNNER_KEY");
        }
        missing
    }
}
