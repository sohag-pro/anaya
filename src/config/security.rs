use laravel::config::Section;

/// Security: Dependabot scans of the listed repositories and the CISA catalog of exploited CVEs.
#[derive(Debug, Clone, Section)]
pub struct Security {
    /// Repositories one scheduled scan reads, stalest first. The nightly scan reads them all.
    #[env("SECURITY_REPOS_PER_SCAN", default = 25)]
    pub repos_per_scan: u64,
    /// The scan stops when GitHub's core rate limit has fewer calls left than this.
    #[env("SECURITY_MIN_RATE_REMAINING", default = 1000)]
    pub min_rate_remaining: u64,
    /// The CISA Known Exploited Vulnerabilities feed. Blank turns the daily refresh off.
    #[env(
        "SECURITY_KEV_URL",
        default = "https://www.cisa.gov/sites/default/files/feeds/known_exploited_vulnerabilities.json"
    )]
    pub kev_url: String,
}
