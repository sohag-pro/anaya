use laravel::cookie::Cookie;
use laravel::http::Request;
use laravel::model::{create, update};
use laravel::time::ToSpan;
use sha2::{Digest, Sha256};

use crate::models::{TrustedDevice, User};

/// The cookie that marks a trusted browser.
pub const COOKIE: &str = "anaya_td";

const TOKEN_LENGTH: usize = 48;
const TRUST_DAYS: i64 = 30;

fn hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// The stored hash of this browser's trust token, if it sent one.
pub fn current_hash(request: &Request) -> Option<String> {
    request.cookie(COOKIE).map(|token| hash(&token))
}

/// Trusts this browser for 30 days and returns the cookie that proves it.
pub async fn trust(user: &User, request: &Request) -> laravel::Result<Cookie> {
    let token = laravel::str::random(TOKEN_LENGTH);
    let user_agent = request
        .header("user-agent")
        .map(|agent| agent.chars().take(255).collect::<String>());

    create!(TrustedDevice {
        user_id: user.id,
        token_hash: hash(&token),
        user_agent,
        ip_address: Some(request.ip().to_string()),
        expires_at: laravel::now() + TRUST_DAYS.days(),
    })
    .await?;

    Ok(Cookie::new(COOKIE, token).max_age(TRUST_DAYS.days()))
}

/// Whether this browser carries an unexpired trust cookie for `user`. A match records its use.
pub async fn is_trusted(user: &User, request: &Request) -> laravel::Result<bool> {
    let Some(token) = request.cookie(COOKIE) else {
        return Ok(false);
    };
    let device = TrustedDevice::query()
        .filter(TrustedDevice::token_hash.eq(hash(&token)))
        .filter(TrustedDevice::user_id.eq(user.id))
        .filter(TrustedDevice::expires_at.gt(laravel::now()))
        .first()
        .await?;

    match device {
        Some(mut device) => {
            update!(device {
                last_used_at: laravel::now()
            })
            .await?;
            Ok(true)
        }
        None => Ok(false),
    }
}

/// Forgets this browser's trust, if it had any. The caller removes the cookie.
pub async fn forget(request: &Request) -> laravel::Result<()> {
    if let Some(token) = request.cookie(COOKIE) {
        TrustedDevice::query()
            .filter(TrustedDevice::token_hash.eq(hash(&token)))
            .delete()
            .await?;
    }
    Ok(())
}

/// Deletes trusted browsers whose 30 days have run out.
pub async fn prune_expired() -> laravel::Result<()> {
    TrustedDevice::query()
        .filter(TrustedDevice::expires_at.le(laravel::now()))
        .delete()
        .await?;
    Ok(())
}
