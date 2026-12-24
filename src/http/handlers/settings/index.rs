//! The Settings list. Pages link to each section; modules add theirs as they land.

use laravel::inertia::{self, Page};

pub async fn show() -> Page {
    inertia::render("Settings/Index", ())
}
