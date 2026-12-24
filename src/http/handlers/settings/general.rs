//! Settings → General: the owner's timezone.

use laravel::inertia::{self, Page, props};

use crate::settings;

pub async fn show() -> laravel::Result<Page> {
    let values = settings::section("general").await?;
    Ok(inertia::render("Settings/General", props! { values => values }))
}
