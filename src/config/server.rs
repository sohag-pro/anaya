use laravel::config::Section;

/// The TrueNAS SCALE box that Server shows. Without a host and key, Server shows how to set it up.
#[derive(Debug, Clone, Section)]
pub struct Server {
    /// The NAS host name or address, without a scheme.
    #[env("TRUENAS_HOST")]
    pub host: Option<String>,
    /// A read-only administrator API key.
    #[env("TRUENAS_API_KEY")]
    pub api_key: Option<String>,
    #[env("TRUENAS_TIMEOUT", default = 8)]
    pub timeout_seconds: i64,
    /// TrueNAS ships a self-signed certificate, so checking it is off unless you installed a real one.
    #[env("TRUENAS_VERIFY_CERT", default = false)]
    pub verify_cert: bool,
    /// The network interface to chart. The first one TrueNAS reports when blank.
    #[env("TRUENAS_INTERFACE")]
    pub interface: Option<String>,
    /// The token of the optional container stats probe on the NAS.
    #[env("TRUENAS_PROBE_TOKEN")]
    pub probe_token: Option<String>,
    #[env("TRUENAS_PROBE_PORT", default = 9099)]
    pub probe_port: u16,
}

impl Server {
    pub fn configured(&self) -> bool {
        [&self.host, &self.api_key]
            .iter()
            .all(|value| value.as_deref().is_some_and(|text| !text.trim().is_empty()))
    }

    pub fn host(&self) -> String {
        self.host
            .as_deref()
            .unwrap_or_default()
            .trim()
            .trim_end_matches('/')
            .to_owned()
    }
}
