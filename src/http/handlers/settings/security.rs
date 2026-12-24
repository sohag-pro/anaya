use laravel::auth::Authenticated;
use laravel::inertia::{self, Page};
use laravel::prelude::*;
use serde_json::json;

use crate::models::User;
use crate::two_factor::MUST_ENROLL;

pub async fn show(user: Authenticated<User>, session: Session) -> Page {
    inertia::render(
        "Settings/Security",
        json!({
            "email": user.email,
            "mustEnroll": session.get::<bool>(MUST_ENROLL).unwrap_or(false),
            "totp": { "enabled": user.has_totp(), "confirmedAt": user.two_factor_confirmed_at },
        }),
    )
}
