//! Signing in with a passkey. It replaces both the password and the code, because the device
//! checks a fingerprint, face or PIN before it answers.

use laravel::auth::Auth;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use serde::Deserialize;
use serde_json::json;
use webauthn_rs::prelude::PublicKeyCredential;

use crate::http::handlers::auth::two_factor::pending_user;
use crate::models::User;
use crate::two_factor::{PASSED, PENDING_REMEMBER, PENDING_USER, passkeys};

#[derive(Deserialize)]
struct SignInRequest {
    credential: PublicKeyCredential,
}

fn unprocessable(message: &str) -> Response {
    (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "message": message }))).into_response()
}

fn too_many(seconds: u64) -> Response {
    let message = format!("Too many attempts. Try again in {seconds} seconds.");
    (StatusCode::TOO_MANY_REQUESTS, Json(json!({ "message": message }))).into_response()
}

/// The challenge for the account that is mid sign-in, or else for the email typed on the form.
pub async fn options(session: Session, request: Request) -> laravel::Result<Response> {
    let key = format!("passkey-options:{}", request.ip_network());
    if let Err(throttled) = rate_limit::attempt(&key, Limit::per_minute(10)).await? {
        return Ok(too_many(throttled.retry_after().as_secs().max(1)));
    }

    let user = match pending_user(&session).await? {
        Some(user) => Some(user),
        None => {
            let body = request.json::<serde_json::Value>().unwrap_or_default();
            let email = body
                .get("email")
                .and_then(|email| email.as_str())
                .unwrap_or_default()
                .trim()
                .to_lowercase();
            if email.is_empty() {
                return Ok(unprocessable("Enter your email first."));
            }
            User::query().filter(User::email.eq(email)).first().await?
        }
    };

    let challenge = match user {
        Some(user) => passkeys::start_authentication(&user, &session).await?,
        None => None,
    };
    match challenge {
        Some(options) => Ok(Json(options).into_response()),
        None => Ok(unprocessable("No passkey is set up for that account.")),
    }
}

/// Verifies the browser's answer and signs in. Answers with the page to go to next.
pub async fn store(auth: Auth<User>, session: Session, request: Request) -> laravel::Result<Response> {
    let key = format!("passkey:{}", request.ip_network());
    let limit = Limit::per_minute(10);
    if let Err(throttled) = rate_limit::check(&key, limit).await? {
        return Ok(too_many(throttled.retry_after().as_secs().max(1)));
    }

    let body = serde_json::from_value::<SignInRequest>(request.json::<serde_json::Value>().unwrap_or_default());
    let user = match body {
        Ok(body) => passkeys::finish_authentication(&session, &body.credential).await?,
        Err(_) => None,
    };
    let Some(user) = user else {
        rate_limit::hit(&key, limit).await?;
        return Ok(unprocessable("That passkey didn't work. Try again."));
    };
    rate_limit::clear(&key).await?;

    let remember = session.pull::<bool>(PENDING_REMEMBER).unwrap_or(true);
    session.forget(PENDING_USER);
    auth.login(&user).remember(remember).await?;
    session.put(PASSED, true);

    let next = session.pull::<String>("url.intended").unwrap_or_else(|| "/".to_owned());
    Ok(Json(json!({ "redirect": next })).into_response())
}
