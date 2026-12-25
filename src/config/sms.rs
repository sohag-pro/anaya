use laravel::config::Section;

/// SMS: an SMS-forwarding app on the owner's phone posts every incoming text to
/// `/api/sms/ingest`.
#[derive(Debug, Clone, Section)]
pub struct Sms {
    /// The bearer token the phone sends. The ingest endpoint refuses everything until it is set.
    #[env("SMS_INGEST_TOKEN")]
    pub ingest_token: Option<String>,
    /// Days a message is kept before the daily purge deletes it.
    #[env("SMS_RETENTION_DAYS", default = 180)]
    pub retention_days: i64,
    /// Days a one-time code is kept. Codes are useless within minutes, so this is short.
    #[env("SMS_OTP_RETENTION_DAYS", default = 2)]
    pub otp_retention_days: i64,
}

impl Sms {
    pub fn configured(&self) -> bool {
        self.ingest_token
            .as_deref()
            .is_some_and(|token| !token.trim().is_empty())
    }
}
