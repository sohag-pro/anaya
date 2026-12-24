use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::inertia::{self, Inertia, Page};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::time::ToSpan;
use laravel::validation::{ValidRequest, invalid};

use crate::http::handlers::auth::two_factor;
use crate::http::handlers::home;
use crate::models::User;
use crate::two_factor::{PASSED, PENDING_REMEMBER, PENDING_USER, trusted};

#[laravel::input]
#[validate(anyone)]
pub struct Login {
    #[transform(lowercase)]
    #[validate(required, email, max_length(255))]
    email: String,
    #[validate(required)]
    password: Password,
    #[serde(default)]
    remember: bool,
}

/// Two buckets: one email from one network, and one account from anywhere.
fn throttle_buckets(email: &str, network: &str) -> [(String, Limit); 2] {
    let account = email.trim();
    [
        (format!("login:{account}|{network}"), Limit::per_minute(5)),
        (format!("login-account:{account}"), Limit::per(20, 15.minutes())),
    ]
}

#[laravel::auth::page(login)]
pub async fn create() -> Page {
    inertia::render("Auth/Login", ())
}

pub async fn store(auth: Auth<User>, session: Session, login: ValidRequest<Login>) -> laravel::Result<Redirect> {
    let buckets = throttle_buckets(&login.email, &login.request().ip_network().to_string());

    let mut wait = 0;
    for (key, limit) in &buckets {
        if let Err(throttled) = rate_limit::check(key, *limit).await? {
            wait = wait.max(throttled.retry_after().as_secs().max(1));
        }
    }
    if wait > 0 {
        invalid!(email => format!("Too many attempts. Try again in {wait} seconds."));
    }

    let Some(user) = auth.validate(login.email.trim(), &login.password).await? else {
        for (key, limit) in &buckets {
            rate_limit::hit(key, *limit).await?;
        }
        invalid!(email => "That email and password don't match.");
    };

    for (key, _) in &buckets {
        rate_limit::clear(key).await?;
    }

    if user.has_second_factor().await? && !trusted::is_trusted(&user, login.request()).await? {
        session.regenerate()?;
        session.put(PENDING_USER, user.id);
        session.put(PENDING_REMEMBER, login.remember);
        return Ok(redirect!(two_factor::create));
    }

    auth.login(&user).remember(login.remember).await?;
    session.put(PASSED, true);

    Ok(Redirect::intended(home::show, ()))
}

pub async fn destroy(auth: Auth<User>, inertia: Inertia, request: Request) -> laravel::Result<Redirect> {
    trusted::forget(&request).await?;
    auth.logout_current_device().await?;
    inertia.clear_history();

    Ok(redirect!(create).without_cookie(trusted::COOKIE))
}
