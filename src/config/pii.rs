use laravel::config::Section;

/// The PII shield that masks personal data before text leaves for an AI vendor.
#[derive(Debug, Clone, Section)]
pub struct Pii {
    /// The region, as a two-letter country code, that phone numbers written without a country
    /// code belong to.
    #[env("PII_PHONE_REGION", default = "BD")]
    pub phone_region: String,
}
