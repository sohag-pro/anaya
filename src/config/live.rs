use laravel::config::Section;

/// Live updates: open tabs hear "this topic changed" over Reverb and reload what they show.
#[derive(Debug, Clone, Section)]
pub struct Live {
    /// Off by default. Pages keep their own timers either way, so a dead socket only slows them.
    #[env("ANAYA_LIVE", default = false)]
    pub enabled: bool,
}
