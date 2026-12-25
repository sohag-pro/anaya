#![allow(dead_code)]

use app::models::User;
use app::two_factor::totp;
use laravel::model::{create, update};
use serde_json::{Value, json};

pub const EMAIL: &str = "operator@example.com";
pub const PASSWORD: &str = "Correct-horse-9";
pub const SECRET: &str = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP";

/// The operator, with only a password.
pub async fn operator() -> laravel::Result<User> {
    create!(User {
        name: "Operator",
        email: EMAIL,
        password: PASSWORD
    })
    .await
}

/// The operator, with a confirmed authenticator app.
pub async fn enrolled_operator() -> laravel::Result<User> {
    let mut user = operator().await?;
    update!(user {
        two_factor_secret: SECRET,
        two_factor_confirmed_at: laravel::now()
    })
    .await?;
    Ok(user)
}

/// The code the authenticator app shows right now.
pub fn current_code() -> String {
    let now = u64::try_from(laravel::now().timestamp().as_second()).unwrap();
    totp::code_at(SECRET, now).unwrap()
}

/// A session that passed the password step for `user` and waits on a code.
pub fn pending_session(user: &User) -> Value {
    json!({ "two_factor": { "pending_user": user.id, "remember": false } })
}

/// A session that passed both steps.
pub fn passed_session() -> Value {
    json!({ "two_factor": { "passed": true } })
}

/// A passkey row. Its credential is not a real key, so it can't sign in.
pub async fn stored_passkey(user: &User) -> laravel::Result<app::models::Passkey> {
    create!(app::models::Passkey {
        user_id: user.id,
        name: "Laptop",
        credential_id: format!("credential-{}", user.id),
        credential: "{}",
    })
    .await
}

/// A session that passed both steps and has the sudo window open.
pub fn sudo_session() -> Value {
    json!({
        "two_factor": { "passed": true },
        "auth": { "password_confirmed_at": laravel::now().timestamp().as_second() },
    })
}
