//! Settings → Notifications: turn on push for this browser and manage the browsers that get it.

use laravel::auth::Authenticated;
use laravel::config::Section;
use laravel::inertia::{self, Page, props};
use serde_json::json;

use crate::config::push::Push;
use crate::models::{PushSubscription, User};

pub async fn show(Authenticated(user): Authenticated<User>, config: Section<Push>) -> laravel::Result<Page> {
    let browsers: Vec<_> = PushSubscription::query()
        .filter(PushSubscription::user_id.eq(user.id))
        .order_by(PushSubscription::created_at.desc())
        .get()
        .await?
        .into_iter()
        .map(|browser| {
            json!({
                "id": browser.id,
                "label": browser.label,
                "createdAt": browser.created_at,
                "lastUsedAt": browser.last_used_at,
            })
        })
        .collect();

    Ok(inertia::render(
        "Settings/Notifications",
        props! {
            publicKey => config.enabled().then(|| config.public_key.clone()).flatten(),
            browsers => browsers,
        },
    ))
}
