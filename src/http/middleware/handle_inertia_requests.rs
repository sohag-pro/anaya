use laravel::inertia::{self, Props, props};
use laravel::prelude::*;
use serde_json::json;

use crate::models::User;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let user: Option<User> = request.user().await?;
        // Counts beside module names in the sidebar, keyed by module id. Zero hides the badge.
        let badges = match &user {
            Some(user) => json!({
                "tasks": crate::tasks::badge(user.id).await?,
                "services": crate::uptime::attention().await?,
                "server": crate::server::badge().await?,
                "internet": crate::internet::badge().await?,
                "power": crate::power::badge().await?,
                "backups": crate::backups::badge().await?,
                "car": crate::car::badge().await?,
                "people": crate::people::badge().await?,
                "notes": crate::notes::badge().await?,
                "money": crate::expenses::badge().await?,
                "mail": crate::mail::badge().await?,
                "security": crate::security::badge().await?,
                "reviews": crate::reviews::badge().await?,
                "campaigns": crate::campaigns::badge().await?,
                "inbox": crate::inbox::badge().await?,
            }),
            None => json!({}),
        };

        Ok(props! {
            auth => json!({ "user": user.map(|user| json!({ "name": user.name, "email": user.email })) }),
            appearance => crate::http::handlers::settings::appearance::current().await?,
            badges => badges,
            status => request.session().ok().and_then(|session| session.get::<String>("status")),
            error => request.session().ok().and_then(|session| session.get::<String>("error")),
        })
    }

    fn configure(&self, config: inertia::Config) -> inertia::Config {
        config.encrypt_history(true)
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
