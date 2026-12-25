//! Settings → Appearance: mode, accent, text size and the accessibility switches (§6.8).

use laravel::inertia::{self, Page, props};
use serde_json::{Value, json};

use crate::settings;

/// The appearance values in the shape of `UiSettings` in `@anaya/ui`.
pub async fn current() -> laravel::Result<Value> {
    let values = settings::section("appearance").await?;
    Ok(json!({
        "appearance": values["mode"],
        "accent": values["accent"],
        "textSize": values["text_size"],
        "reduceTransparency": values["reduce_transparency"],
        "increaseContrast": values["increase_contrast"],
        "reduceMotion": values["reduce_motion"],
    }))
}

pub async fn show() -> laravel::Result<Page> {
    let values = settings::section("appearance").await?;
    Ok(inertia::render("Settings/Appearance", props! { values => values }))
}
