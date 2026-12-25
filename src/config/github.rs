use laravel::config::Section;

/// GitHub: every call goes through the `gh` CLI.
#[derive(Debug, Clone, Section)]
pub struct Github {
    /// A token for `gh` to use. Blank uses the account `gh auth login` signed in to.
    #[env("GITHUB_TOKEN")]
    pub token: Option<String>,
    /// The `gh` binary. Set an absolute path when the worker's PATH can't find it.
    #[env("GITHUB_CLI_PATH", default = "gh")]
    pub cli_path: String,
    /// Seconds a single `gh` call may take, unless the call sets its own limit.
    #[env("GITHUB_TIMEOUT", default = 60)]
    pub timeout: u64,
}

impl Github {
    pub fn token(&self) -> Option<&str> {
        self.token.as_deref().map(str::trim).filter(|token| !token.is_empty())
    }
}

/// Repositories: where local checkouts may live.
#[derive(Debug, Clone, Section)]
pub struct Repositories {
    /// Folders a local checkout must sit under, comma separated. `~` is the home folder.
    #[env("REPOSITORY_ROOTS", default = "~/Code,~/Projects,~/Developer,~/src,~/work")]
    pub roots: String,
}

impl Repositories {
    /// The roots with `~` expanded, blanks dropped.
    pub fn root_list(&self) -> Vec<String> {
        let home = std::env::var("HOME").unwrap_or_default();
        self.roots
            .split(',')
            .map(str::trim)
            .filter(|root| !root.is_empty())
            .map(|root| match root.strip_prefix('~') {
                Some(rest) if !home.is_empty() => format!("{home}{rest}"),
                _ => root.to_owned(),
            })
            .collect()
    }
}
