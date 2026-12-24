use laravel::config::Section;

/// The MikroTik router that Internet talks to through the RouterOS v7 REST API. Without a host,
/// user and password, Internet shows how to set it up.
#[derive(Debug, Clone, Section)]
pub struct Internet {
    #[env("MIKROTIK_HOST")]
    pub host: Option<String>,
    #[env("MIKROTIK_USER")]
    pub user: Option<String>,
    #[env("MIKROTIK_PASSWORD")]
    pub password: Option<String>,
    #[env("MIKROTIK_TIMEOUT", default = 10)]
    pub timeout_seconds: i64,
    /// RouterOS ships a self-signed certificate, so checking it is off unless you installed a real one.
    #[env("MIKROTIK_VERIFY_CERT", default = false)]
    pub verify_cert: bool,
    /// The LAN bridge whose ARP table finds devices with a fixed address.
    #[env("NETWORK_LAN_IFACE", default = "bridge")]
    pub lan_interface: String,
    /// Only addresses inside this subnet count as LAN devices.
    #[env("NETWORK_LAN_SUBNET", default = "192.168.88.0/24")]
    pub lan_subnet: String,
    /// The DHCP server that hands out LAN leases. Blank reads every server.
    #[env("NETWORK_LAN_DHCP", default = "defconf")]
    pub lan_dhcp_server: String,
    /// Failed checks in a row before an uplink counts as down and alerts.
    #[env("NETWORK_WAN_ALERT_AFTER", default = 2)]
    pub alert_after_checks: i64,
    #[env("NETWORK_WAN_RETAIN_DAYS", default = 400)]
    pub retain_days: i64,
    #[env("NETWORK_SPEEDTEST", default = true)]
    pub speed_test: bool,
    #[env("NETWORK_SPEEDTEST_EVERY", default = 4)]
    pub speed_test_every_hours: i64,
    /// An automatic test waits while the uplink carries more than this, in kilobits a second.
    #[env("NETWORK_SPEEDTEST_IDLE_DOWN", default = 3000)]
    pub idle_down_kbps: i64,
    #[env("NETWORK_SPEEDTEST_IDLE_UP", default = 1000)]
    pub idle_up_kbps: i64,
    #[env("NETWORK_SPEEDTEST_URL", default = "https://speed.cloudflare.com")]
    pub speed_test_url: String,
}

impl Internet {
    pub fn configured(&self) -> bool {
        [&self.host, &self.user, &self.password]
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
