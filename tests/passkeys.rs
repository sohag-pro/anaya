mod support;

use app::models::{Passkey, User};
use laravel::testing::prelude::*;
use support::*;

#[laravel::test]
async fn adding_a_passkey_needs_the_sudo_window(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;

    app.post("/settings/security/passkeys/options")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_status(423);
    Ok(())
}

#[laravel::test]
async fn the_registration_challenge_names_this_site(app: Application) -> laravel::Result<()> {
    let user = operator().await?;

    app.post("/settings/security/passkeys/options")
        .acting_as(&user)
        .with_session(sudo_session())
        .await
        .assert_ok()
        .assert_json_path("publicKey.rp.name", "Anaya")
        .assert_json_path("publicKey.authenticatorSelection.userVerification", "required")
        .assert_session_present("webauthn.registration");
    Ok(())
}

#[laravel::test]
async fn a_forged_registration_is_refused(app: Application) -> laravel::Result<()> {
    let user = operator().await?;

    app.post("/settings/security/passkeys")
        .acting_as(&user)
        .with_session(sudo_session())
        .json(json!({ "name": "Laptop", "credential": { "id": "x" } }))
        .await
        .assert_status(422);

    app.assert_database_empty("passkeys").await;
    Ok(())
}

#[laravel::test]
async fn a_passkey_counts_as_a_second_factor(app: Application) -> laravel::Result<()> {
    let user = operator().await?;
    stored_passkey(&user).await?;

    app.post("/login")
        .form([("email", EMAIL), ("password", PASSWORD)])
        .await
        .assert_redirect_to("/login/two-factor");

    app.get("/login/two-factor")
        .with_session(pending_session(&user))
        .await
        .assert_inertia()
        .component("Auth/TwoFactor")
        .equals("hasPasskey", true)
        .equals("hasTotp", false);
    Ok(())
}

#[laravel::test]
async fn removing_a_passkey_needs_the_sudo_window(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let passkey = stored_passkey(&user).await?;
    let path = format!("/settings/security/passkeys/{}", passkey.id);

    app.delete(&path)
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_status(423);
    app.delete(&path)
        .acting_as(&user)
        .with_session(sudo_session())
        .await
        .assert_redirect();

    app.assert_database_empty("passkeys").await;
    Ok(())
}

#[laravel::test]
async fn another_accounts_passkey_is_out_of_reach(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let passkey = stored_passkey(&user).await?;
    let stranger = laravel::model::create!(User {
        name: "Stranger",
        email: "stranger@example.com",
        password: PASSWORD
    })
    .await?;

    app.delete(format!("/settings/security/passkeys/{}", passkey.id))
        .acting_as(&stranger)
        .with_session(sudo_session())
        .await
        .assert_status(404);
    assert_eq!(Passkey::query().count().await?, 1);
    Ok(())
}

#[laravel::test]
async fn passkey_sign_in_needs_an_account_with_one(app: Application) -> laravel::Result<()> {
    operator().await?;

    app.post("/login/passkey/options")
        .json(json!({}))
        .await
        .assert_status(422);
    app.post("/login/passkey/options")
        .json(json!({ "email": EMAIL }))
        .await
        .assert_status(422)
        .assert_json_path("message", "No passkey is set up for that account.");
    Ok(())
}

#[laravel::test]
async fn a_forged_sign_in_is_refused_and_throttled(app: Application) -> laravel::Result<()> {
    enrolled_operator().await?;

    for _ in 0..10 {
        app.post("/login/passkey")
            .json(json!({ "credential": {} }))
            .await
            .assert_status(422);
    }
    app.post("/login/passkey")
        .json(json!({ "credential": {} }))
        .await
        .assert_status(429)
        .assert_guest();
    Ok(())
}

#[laravel::test]
async fn the_reset_command_removes_passkeys(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    stored_passkey(&user).await?;

    app.command_args(["auth:reset-2fa", EMAIL, "--force"])
        .await
        .assert_successful();

    app.assert_database_empty("passkeys").await;
    Ok(())
}
