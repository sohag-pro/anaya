use laravel::config::Section;

/// Engineer lanes: the mission step where an AI engineer writes code for one task, with the
/// Claude Code CLI running headless in the mission's build environment on the runner. Off until
/// the runner is set up and the agent kit is installed on it (`missions:engineer-kit`).
#[derive(Debug, Clone, Section)]
pub struct Engineer {
    /// Turns engineer lanes on. While off, a task that reaches the build waits on a card.
    #[env("ENGINEER_ENABLED", default = false)]
    pub enabled: bool,
    /// The pinned Claude Code CLI version the kit installs on the runner, such as `2.1.358`.
    #[env("ENGINEER_CLI_VERSION")]
    pub cli_version: Option<String>,
    /// A local file holding that CLI version's standalone Linux build for the runner's CPU. The
    /// kit installer copies it to the runner; nothing downloads it there.
    #[env("ENGINEER_CLI_SOURCE")]
    pub cli_source: Option<String>,
    /// The model id an engineer runs on. Blank uses the Sonnet id from the Claude settings.
    #[env("ENGINEER_MODEL")]
    pub model: Option<String>,
    /// The CLI's effort level: low, medium, high, xhigh or max.
    #[env("ENGINEER_EFFORT", default = "high")]
    pub effort: String,
    /// The credential proxy's port on the runner. The runner's firewall lets containers reach it.
    #[env("ENGINEER_CREDPROXY_PORT", default = 3130)]
    pub credproxy_port: u16,
    /// Where lane checkouts live on this host. Blank uses `storage/app/lanes`.
    #[env("ENGINEER_LANES_DIR")]
    pub lanes_dir: Option<String>,
    /// Megabytes of session log the lane reads back. A longer log can't be checked against the
    /// command policy, so the run is refused.
    #[env("ENGINEER_MAX_LOG_MB", default = 64)]
    pub max_log_mb: u64,
    /// Seconds the lane's own re-run of the engineer's tests may take.
    #[env("ENGINEER_TEST_TIMEOUT", default = 600)]
    pub test_timeout: u64,
}

fn filled(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

impl Engineer {
    pub fn cli_version(&self) -> Option<&str> {
        filled(self.cli_version.as_deref())
    }

    pub fn cli_source(&self) -> Option<&str> {
        filled(self.cli_source.as_deref())
    }

    pub fn model(&self) -> Option<&str> {
        filled(self.model.as_deref())
    }

    pub fn lanes_dir(&self) -> Option<&str> {
        filled(self.lanes_dir.as_deref())
    }

    /// The effort level, falling back to `high` for a value the CLI wouldn't take.
    pub fn effort(&self) -> &str {
        match self.effort.trim() {
            effort @ ("low" | "medium" | "high" | "xhigh" | "max") => effort,
            _ => "high",
        }
    }

    /// The variables still missing for engineer lanes, apart from the runner's own.
    pub fn missing(&self) -> Vec<&'static str> {
        let mut missing = Vec::new();
        if !self.enabled {
            missing.push("ENGINEER_ENABLED");
        }
        if self.cli_version().is_none_or(|version| !valid_version(version)) {
            missing.push("ENGINEER_CLI_VERSION");
        }
        missing
    }
}

/// A CLI version is dotted digits, so it can name a folder on the runner.
pub fn valid_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 32
        && version
            .split('.')
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
}
