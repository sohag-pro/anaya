use laravel::config::Section;

/// Mail: how inboxes are read and how much of each mail is kept.
#[derive(Debug, Clone, Section)]
pub struct Mail {
    /// Seconds to wait for an IMAP server to connect or answer.
    #[env("MAIL_IMAP_TIMEOUT", default = 20)]
    pub imap_timeout: u64,
    /// The most new mails read from one inbox in one poll.
    #[env("MAIL_PER_POLL", default = 50)]
    pub per_poll: u32,
    /// How much of a cleaned body is kept.
    #[env("MAIL_BODY_CHARS", default = 6000)]
    pub body_chars: usize,
    /// How far back a digest looks for mail it hasn't listed.
    #[env("MAIL_DIGEST_LOOKBACK_HOURS", default = 48)]
    pub digest_lookback_hours: i64,
    /// The most mails a digest names.
    #[env("MAIL_DIGEST_MAX", default = 10)]
    pub digest_max: usize,
    #[env("MAIL_RETENTION_DAYS", default = 30)]
    pub retention_days: i64,
    /// Whether bank and card alert mail becomes a pending expense.
    #[env("MAIL_EXPENSES", default = true)]
    pub expenses: bool,
}
