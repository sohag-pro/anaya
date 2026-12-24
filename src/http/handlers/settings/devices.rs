//! The browsers signed in to the account and the browsers it trusts, on Settings → Security.

use laravel::auth::{Auth, Authenticated};
use laravel::db::{self, col};
use laravel::hash::Password;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::{ValidRequest, invalid};
use serde_json::{Value, json};

use crate::models::{TrustedDevice, User};
use crate::two_factor::trusted;

#[derive(db::FromRow)]
struct SessionRow {
    id: String,
    ip_address: Option<String>,
    user_agent: Option<String>,
    last_activity: Timestamp,
}

/// Signed-in browsers, newest first. Session ids stay on the server.
pub async fn sessions(user: &User, session: &Session) -> laravel::Result<Vec<Value>> {
    let rows: Vec<SessionRow> = db::table("sessions")
        .filter(col("user_id").eq(user.id))
        .order_by(col("last_activity").desc())
        .get()
        .await?;
    let current = session.id();

    Ok(rows
        .into_iter()
        .map(|row| {
            json!({
                "userAgent": row.user_agent,
                "ipAddress": row.ip_address,
                "lastActiveAt": row.last_activity,
                "current": row.id == current,
            })
        })
        .collect())
}

/// Trusted browsers that have not expired, most recently used first.
pub async fn trusted_browsers(user: &User, request: &Request) -> laravel::Result<Vec<Value>> {
    let devices = TrustedDevice::query()
        .filter(TrustedDevice::user_id.eq(user.id))
        .filter(TrustedDevice::expires_at.gt(laravel::now()))
        .order_by(TrustedDevice::updated_at.desc())
        .get()
        .await?;
    let current = trusted::current_hash(request);

    Ok(devices
        .into_iter()
        .map(|device| {
            json!({
                "id": device.id,
                "userAgent": device.user_agent,
                "ipAddress": device.ip_address,
                "lastUsedAt": device.last_used_at.unwrap_or(device.created_at),
                "expiresAt": device.expires_at,
                "current": current.as_deref() == Some(device.token_hash.as_str()),
            })
        })
        .collect())
}

/// Stops trusting one browser. It asks for a code at its next sign-in.
pub async fn forget_browser(
    user: Authenticated<User>,
    Params(id): Params<u64>,
    request: Request,
) -> laravel::Result<Redirect> {
    let device = TrustedDevice::query()
        .filter(TrustedDevice::id.eq(id))
        .filter(TrustedDevice::user_id.eq(user.id))
        .first()
        .await?;
    let Some(device) = device else {
        laravel::abort!(404);
    };

    let was_current = trusted::current_hash(&request).as_deref() == Some(device.token_hash.as_str());
    device.delete().await?;

    let redirect = Redirect::back().with("status", "That browser will ask for a code next time.");
    Ok(if was_current {
        redirect.without_cookie(trusted::COOKIE)
    } else {
        redirect
    })
}

#[laravel::input]
#[validate(authenticated)]
pub struct ConfirmPassword {
    #[validate(required)]
    password: Password,
}

/// Signs out every other browser and stops trusting them, keeping this one.
pub async fn sign_out_others(
    auth: Auth<User>,
    user: Authenticated<User>,
    session: Session,
    form: ValidRequest<ConfirmPassword>,
) -> laravel::Result<Redirect> {
    if !auth.check_password(&form.password).await? {
        invalid!(password => "That password isn't right.");
    }

    // A new password hash invalidates every other session and remember cookie.
    auth.update_password(&form.password).await?;
    db::table("sessions")
        .filter(col("user_id").eq(user.id) & col("id").ne(session.id()))
        .delete()
        .await?;

    let mut others = TrustedDevice::query().filter(TrustedDevice::user_id.eq(user.id));
    if let Some(current) = trusted::current_hash(form.request()) {
        others = others.filter(TrustedDevice::token_hash.ne(current));
    }
    others.delete().await?;

    Ok(Redirect::back().with("status", "Signed out of your other browsers."))
}
