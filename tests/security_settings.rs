mod support;

use app::models::User;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::*;

fn sudo_session() -> Value {
    json!({
        "two_factor": { "passed": true },
        "auth": { "password_confirmed_at": laravel::now().timestamp().as_second() },
    })
}

async fn reload(user: &User) -> laravel::Result<User> {
    Ok(User::find(user.id).await?.expect("the operator"))
}

#[laravel::test]
async fn the_password_opens_the_sudo_window(app: Application) -> laravel::Result<()> {
    let user = operator().await?;

    app.post("/settings/security/confirm-password")
        .acting_as(&user)
        .form([("password", PASSWORD)])
        .await
        .assert_redirect()
        .assert_session_present("auth.password_confirmed_at");

    app.post("/settings/security/confirm-password")
        .acting_as(&user)
        .from("/settings/security")
        .form([("password", "wrong")])
        .await
        .assert_redirect_back_with_errors(&["password"]);
    Ok(())
}

#[laravel::test]
async fn pairing_needs_the_sudo_window(app: Application) -> laravel::Result<()> {
    let user = operator().await?;

    app.post("/settings/security/totp")
        .acting_as(&user)
        .from("/settings/security")
        .await
        .assert_redirect_back_with_errors(&["password"]);

    assert!(reload(&user).await?.two_factor_secret.is_none());
    Ok(())
}

#[laravel::test]
async fn the_operator_pairs_an_authenticator_app(app: Application) -> laravel::Result<()> {
    let user = operator().await?;

    let started = app
        .post("/settings/security/totp")
        .acting_as(&user)
        .with_session(sudo_session())
        .await;
    started.assert_redirect();

    let pending = reload(&user).await?;
    assert!(!pending.has_totp());
    let secret = pending
        .two_factor_secret
        .as_deref()
        .expect("a pending secret")
        .to_owned();

    app.get("/settings/security")
        .acting_as(&pending)
        .with_session(sudo_session())
        .await
        .assert_inertia()
        .equals("totp.enrolling.secret", &secret)
        .has("totp.enrolling.qrSvg");

    let now = u64::try_from(laravel::now().timestamp().as_second()).unwrap();
    let code = app::two_factor::totp::code_at(&secret, now).unwrap();
    app.post("/settings/security/totp/confirm")
        .acting_as(&pending)
        .with_session(sudo_session())
        .form([("code", code.as_str())])
        .await
        .assert_redirect()
        .assert_session_missing("auth.password_confirmed_at");

    assert!(reload(&user).await?.has_totp());
    Ok(())
}

#[laravel::test]
async fn a_wrong_pairing_code_is_rejected(app: Application) -> laravel::Result<()> {
    let user = operator().await?;
    app.post("/settings/security/totp")
        .acting_as(&user)
        .with_session(sudo_session())
        .await;
    let user = reload(&user).await?;

    app.post("/settings/security/totp/confirm")
        .acting_as(&user)
        .from("/settings/security")
        .with_session(sudo_session())
        .form([("code", "000000")])
        .await
        .assert_redirect_back_with_errors(&["code"]);

    assert!(!reload(&user).await?.has_totp());
    Ok(())
}

#[laravel::test]
async fn cancelling_drops_the_pending_secret(app: Application) -> laravel::Result<()> {
    let user = operator().await?;
    app.post("/settings/security/totp")
        .acting_as(&user)
        .with_session(sudo_session())
        .await;
    let user = reload(&user).await?;

    app.delete("/settings/security/totp/pending")
        .acting_as(&user)
        .await
        .assert_redirect();

    assert!(reload(&user).await?.two_factor_secret.is_none());
    Ok(())
}

#[laravel::test]
async fn removing_the_app_needs_the_password(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;

    app.delete("/settings/security/totp")
        .acting_as(&user)
        .from("/settings/security")
        .with_session(passed_session())
        .form([("password", "wrong")])
        .await
        .assert_redirect_back_with_errors(&["password"]);
    assert!(reload(&user).await?.has_totp());

    app.delete("/settings/security/totp")
        .acting_as(&user)
        .with_session(passed_session())
        .form([("password", PASSWORD)])
        .await
        .assert_redirect();
    assert!(!reload(&user).await?.has_totp());
    Ok(())
}
