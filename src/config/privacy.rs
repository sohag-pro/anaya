use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Privacy {
    /// Where people send questions about the privacy policy. Left out, the page lists no address.
    #[env("PRIVACY_CONTACT_EMAIL")]
    pub contact_email: Option<String>,
}
