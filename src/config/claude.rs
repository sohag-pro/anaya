use laravel::config::Section;

/// Claude: the `claude` CLI that runs agentic calls, billed to the Console API key when one is set
/// and to the subscription otherwise, and the plan-limits probe that reads the subscription's
/// windows without sending a prompt.
#[derive(Debug, Clone, Section)]
pub struct Claude {
    /// The `claude` CLI, a name on `PATH` or a full path.
    #[env("CLAUDE_BINARY", default = "claude")]
    pub binary: String,
    /// The subscription token from `claude setup-token`. Calls fall back to it when there is no
    /// API key or the key's credit is out.
    #[env("CLAUDE_CODE_OAUTH_TOKEN")]
    pub oauth_token: Option<String>,
    /// The Console API key. Calls go to it first while it has credit.
    #[env("ANTHROPIC_API_KEY")]
    pub api_key: Option<String>,
    /// Minutes between tries of the API while its credit is out.
    #[env("CLAUDE_API_PROBE_MINUTES", default = 60)]
    pub api_probe_minutes: i64,
    /// Tries again on the API after a busy or failing answer, before moving to the subscription.
    #[env("CLAUDE_API_RETRIES", default = 2)]
    pub api_retries: u32,
    /// Seconds before the first retry; each retry waits twice as long as the one before.
    #[env("CLAUDE_API_RETRY_SECONDS", default = 5)]
    pub api_retry_seconds: u64,
    /// Seconds a CLI call may run.
    #[env("CLAUDE_CLI_TIMEOUT", default = 600)]
    pub cli_timeout_seconds: u64,
    #[env("CLAUDE_MODEL_OPUS", default = "claude-opus-5-6")]
    pub model_opus: String,
    #[env("CLAUDE_MODEL_SONNET", default = "claude-sonnet-5-6")]
    pub model_sonnet: String,
    #[env("CLAUDE_MODEL_HAIKU", default = "claude-haiku-5-5")]
    pub model_haiku: String,
    /// The probe's own Claude login folder (`CLAUDE_CONFIG_DIR`). The subscription token can't
    /// read plan limits, so the probe signs in on its own.
    #[env("CLAUDE_LIMITS_CONFIG_DIR")]
    pub limits_config_dir: Option<String>,
    /// Lets the probe use the CLI's default login when no folder is set, for local development.
    #[env("CLAUDE_LIMITS_USE_DEFAULT_LOGIN", default = false)]
    pub limits_default_login: bool,
    /// The Node binary that runs `scripts/claude-limits.mjs`.
    #[env("CLAUDE_LIMITS_NODE", default = "node")]
    pub limits_node: String,
    #[env("CLAUDE_LIMITS_TIMEOUT", default = 60)]
    pub limits_timeout_seconds: u64,
    #[env("CLAUDE_LIMITS_AUTH_TIMEOUT", default = 15)]
    pub limits_auth_timeout_seconds: u64,
    /// Where the fix commands on the Claude screen ssh to, such as `me@server`. Empty shows the
    /// commands to run on the server itself.
    #[env("CLAUDE_SSH_TARGET")]
    pub ssh_target: Option<String>,
    /// Days a usage row is kept.
    #[env("CLAUDE_USAGE_RETENTION_DAYS", default = 90)]
    pub usage_retention_days: i64,
}

fn filled(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

impl Claude {
    pub fn api_key(&self) -> Option<&str> {
        filled(self.api_key.as_deref())
    }

    pub fn oauth_token(&self) -> Option<&str> {
        filled(self.oauth_token.as_deref())
    }

    pub fn has_api_key(&self) -> bool {
        self.api_key().is_some()
    }

    pub fn ssh_target(&self) -> Option<&str> {
        filled(self.ssh_target.as_deref())
    }

    pub fn limits_config_dir(&self) -> Option<&str> {
        filled(self.limits_config_dir.as_deref())
    }

    /// Whether the probe has a login to read limits with.
    pub fn limits_configured(&self) -> bool {
        self.limits_config_dir().is_some() || self.limits_default_login
    }
}
