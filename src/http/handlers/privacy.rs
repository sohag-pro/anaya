use laravel::config::Section;
use laravel::inertia::{self, Page};
use serde_json::json;

use crate::config::privacy::Privacy;

/// The public privacy policy. Google's consent screen for the Drive backups links here.
pub async fn show(privacy: Section<Privacy>) -> Page {
    inertia::render("Privacy", json!({ "contactEmail": privacy.contact_email }))
}
