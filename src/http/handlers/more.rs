use laravel::inertia::{self, Page};

/// The phone's More tab: the sections without a tab of their own.
pub async fn show() -> Page {
    inertia::render("More", ())
}
