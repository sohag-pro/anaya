use laravel::auth::Auth;
use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::time::ToSpan;
use laravel::validation::{ValidRequest, invalid};
use serde_json::json;

use crate::http::handlers::auth::session;
use crate::http::handlers::home;
use crate::models::User;
use crate::two_factor::{PASSED, PENDING_REMEMBER, PENDING_USER, totp, trusted};

#[laravel::input]
#[validate(anyone)]
pub struct Challenge {
    #[validate(required, max_length(16))]
    code: String,
    #[serde(default)]
    trust: bool,
}

/// The user waiting on a second factor, reloaded on every request so that a factor reset or a
/// stale tab sends the visitor back to the password step.
pub async fn pending_user(session: &Session) -> laravel::Result<Option<User>> {
    let Some(id) = session.get::<u64>(PENDING_USER) else {
        return Ok(None);
    };
    let mut user = User::find(id).await?;
    if let Some(found) = &user
        && !found.has_second_factor().await?
    {
        user = None;
    }
    if user.is_none() {
        session.forget(PENDING_USER);
        session.forget(PENDING_REMEMBER);
    }
    Ok(user)
}

/// Checked in order: one account from anywhere, then one account from one network.
fn throttle_buckets(user: &User, network: &str) -> [(String, Limit); 2] {
    [
        (format!("two-factor-account:{}", user.id), Limit::per(15, 10.minutes())),
        (format!("two-factor:{}|{network}", user.id), Limit::per(5, 15.minutes())),
    ]
}

pub async fn create(session: Session) -> laravel::Result<Response> {
    let Some(user) = pending_user(&session).await? else {
        return Ok(redirect!(session::create).into_response());
    };
    Ok(inertia::render(
        "Auth/TwoFactor",
        json!({ "email": user.email, "hasTotp": user.has_totp(), "hasPasskey": user.has_passkey().await? }),
    )
    .into_response())
}

pub async fn store(
    auth: Auth<User>,
    session: Session,
    challenge: ValidRequest<Challenge>,
) -> laravel::Result<Redirect> {
    let Some(mut user) = pending_user(&session).await? else {
        return Ok(redirect!(session::create));
    };
    let buckets = throttle_buckets(&user, &challenge.request().ip_network().to_string());

    for (key, limit) in &buckets {
        if let Err(throttled) = rate_limit::check(key, *limit).await? {
            let wait = throttled.retry_after().as_secs().max(1);
            invalid!(code => format!("Too many attempts. Try again in {wait} seconds."));
        }
    }

    let now = u64::try_from(laravel::now().timestamp().as_second()).unwrap_or_default();
    let step = user
        .two_factor_secret
        .as_deref()
        .and_then(|secret| totp::verify(secret, &challenge.code, now, user.two_factor_last_used_step));
    let Some(step) = step else {
        for (key, limit) in &buckets {
            rate_limit::hit(key, *limit).await?;
        }
        invalid!(code => "That code didn't match. Try again.");
    };

    update!(user {
        two_factor_last_used_step: Some(step)
    })
    .await?;
    for (key, _) in &buckets {
        rate_limit::clear(key).await?;
    }

    let remember = session.pull::<bool>(PENDING_REMEMBER).unwrap_or(false);
    session.forget(PENDING_USER);
    auth.login(&user).remember(remember).await?;
    session.put(PASSED, true);

    let redirect = Redirect::intended(home::show, ());
    if challenge.trust {
        return Ok(redirect.with_cookie(trusted::trust(&user, challenge.request()).await?));
    }
    Ok(redirect)
}
