use laravel::config::Section;

/// Money: exchange rates and duplicate detection.
#[derive(Debug, Clone, Section)]
pub struct Money {
    /// Where the latest rate to BDT comes from. `{base}` becomes the currency code. The answer
    /// must hold `rates.BDT`.
    #[env("MONEY_FX_URL", default = "https://open.er-api.com/v6/latest/{base}")]
    pub fx_url: String,
    #[env("MONEY_FX_TIMEOUT", default = 4)]
    pub fx_timeout: u64,
    /// How many days apart two equal amounts from different sources may be and still look like
    /// the same spend.
    #[env("MONEY_SOFT_DUP_DAYS", default = 2)]
    pub soft_dup_days: i64,
}
