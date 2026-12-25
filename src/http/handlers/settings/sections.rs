//! Saving one settings section. Each page sends only the fields it changed.

use laravel::auth::Authenticated;
use laravel::prelude::*;
use serde_json::{Map, Value};

use crate::models::User;
use crate::settings;

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params(section): Params<String>,
    request: Request,
) -> laravel::Result<Redirect> {
    // Missions keep their settings under the `campaigns.` keys they were first stored with.
    let section = if section == "missions" {
        "campaigns".to_owned()
    } else {
        section
    };
    if !settings::has_section(&section) {
        laravel::abort!(404);
    }
    let input: Map<String, Value> = match request.json::<Value>() {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    };
    let accepted = settings::validate_section(&section, &input)?;
    for (setting, value) in accepted {
        settings::put(setting.key, &value, Some(user.id)).await?;
    }
    if section == "deadlines" {
        crate::deadlines::reclassify(user.id).await?;
    }
    Ok(Redirect::back().with("status", "Saved."))
}
