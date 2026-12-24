use laravel::auth::{Auth, Authenticated};
use laravel::hash::Password;
use laravel::inertia::{self, Page};
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::{ValidRequest, invalid};
use serde_json::json;

use crate::http::handlers::settings::devices;
use crate::models::User;
use crate::two_factor::{self, MUST_ENROLL, PASSED, sudo, totp};

#[laravel::input]
#[validate(authenticated)]
pub struct ConfirmPassword {
    #[validate(required)]
    password: Password,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ConfirmCode {
    #[validate(required, max_length(16))]
    code: String,
}

fn unix_now() -> u64 {
    u64::try_from(laravel::now().timestamp().as_second()).unwrap_or_default()
}

pub async fn show(user: Authenticated<User>, session: Session, request: Request) -> laravel::Result<Page> {
    let enrolling = match (&user.two_factor_secret, user.has_totp()) {
        (Some(secret), false) => {
            let url = totp::provisioning_url(secret, &user.email);
            Some(json!({
                "secret": secret.as_str(),
                "qrSvg": url.as_deref().and_then(totp::qr_svg),
            }))
        }
        _ => None,
    };

    let sessions = devices::sessions(&user, &session).await?;
    let passkeys: Vec<_> = two_factor::passkeys::of(&user)
        .await?
        .into_iter()
        .map(|passkey| {
            json!({
                "id": passkey.id,
                "name": passkey.name,
                "createdAt": passkey.created_at,
                "lastUsedAt": passkey.last_used_at,
            })
        })
        .collect();
    let trusted_browsers = devices::trusted_browsers(&user, &request).await?;

    Ok(inertia::render(
        "Settings/Security",
        json!({
            "email": user.email,
            "mustEnroll": session.get::<bool>(MUST_ENROLL).unwrap_or(false),
            "sudoSecondsLeft": sudo::remaining(&session),
            "totp": {
                "enabled": user.has_totp(),
                "confirmedAt": user.two_factor_confirmed_at,
                "enrolling": enrolling,
            },
            "passkeys": passkeys,
            "sessions": sessions,
            "trustedBrowsers": trusted_browsers,
        }),
    ))
}

/// Opens the sudo window.
pub async fn confirm_password(
    auth: Auth<User>,
    session: Session,
    form: ValidRequest<ConfirmPassword>,
) -> laravel::Result<Redirect> {
    if !auth.check_password(&form.password).await? {
        invalid!(password => "That password isn't right.");
    }
    sudo::open(&session);
    session.flash(
        "status",
        "Password confirmed. You can change sign-in methods for 10 minutes.",
    );

    Ok(Redirect::back())
}

/// Starts pairing an authenticator app with a fresh secret.
pub async fn start_totp(Authenticated(mut user): Authenticated<User>, session: Session) -> laravel::Result<Redirect> {
    if !sudo::is_open(&session) {
        invalid!(password => "Confirm your password to add an authenticator app.");
    }
    if !user.has_totp() {
        update!(user {
            two_factor_secret: totp::generate_secret(),
            two_factor_confirmed_at: None::<Timestamp>
        })
        .await?;
    }
    Ok(Redirect::back())
}

/// Finishes pairing once the app shows a matching code.
pub async fn confirm_totp(
    Authenticated(mut user): Authenticated<User>,
    session: Session,
    form: ValidRequest<ConfirmCode>,
) -> laravel::Result<Redirect> {
    if !sudo::is_open(&session) {
        invalid!(code => "Your password confirmation expired. Confirm it again.");
    }
    let step = match (&user.two_factor_secret, user.has_totp()) {
        (Some(secret), false) => totp::verify(secret, &form.code, unix_now(), None),
        _ => return Ok(Redirect::back()),
    };
    let Some(step) = step else {
        invalid!(code => "That code didn't match. Try again.");
    };

    update!(user {
        two_factor_confirmed_at: laravel::now(),
        two_factor_last_used_step: Some(step)
    })
    .await?;
    sudo::close(&session);
    session.put(PASSED, true);
    session.flash(
        "status",
        "Authenticator app added. If you lose it, run auth:reset-2fa on the server.",
    );

    Ok(Redirect::back())
}

/// Abandons a pairing that was never confirmed.
pub async fn cancel_totp(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Redirect> {
    if !user.has_totp() && user.two_factor_secret.is_some() {
        update!(user {
            two_factor_secret: None::<String>
        })
        .await?;
    }
    Ok(Redirect::back())
}

/// Removes the authenticator app. Needs the password, not the sudo window.
pub async fn disable_totp(
    auth: Auth<User>,
    Authenticated(mut user): Authenticated<User>,
    session: Session,
    form: ValidRequest<ConfirmPassword>,
) -> laravel::Result<Redirect> {
    if !auth.check_password(&form.password).await? {
        invalid!(password => "That password isn't right.");
    }
    update!(user {
        two_factor_secret: None::<String>,
        two_factor_confirmed_at: None::<Timestamp>,
        two_factor_last_used_step: None::<i64>,
    })
    .await?;
    session.flash("status", "Authenticator app removed.");

    Ok(Redirect::back())
}
