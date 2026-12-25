mod support;

use laravel::testing::prelude::*;
use support::*;

fn sign_in() -> [(&'static str, &'static str); 2] {
    [("email", EMAIL), ("password", PASSWORD)]
}

#[laravel::test]
async fn an_enrolled_operator_is_asked_for_a_code_after_the_password(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;

    app.post("/login")
        .form(sign_in())
        .await
        .assert_redirect_to("/login/two-factor")
        .assert_session_has("two_factor.pending_user", user.id)
        .assert_guest();
    Ok(())
}

#[laravel::test]
async fn the_challenge_needs_a_pending_sign_in(app: Application) {
    app.get("/login/two-factor").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn the_challenge_page_names_the_account(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;

    app.get("/login/two-factor")
        .with_session(pending_session(&user))
        .await
        .assert_ok()
        .assert_inertia()
        .component("Auth/TwoFactor")
        .equals("email", EMAIL);
    Ok(())
}

#[laravel::test]
async fn a_good_code_signs_in_and_trusts_the_browser(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;

    app.post("/login/two-factor")
        .with_session(pending_session(&user))
        .form([("code", current_code().as_str()), ("trust", "true")])
        .await
        .assert_redirect_to("/")
        .assert_authenticated_as(&user)
        .assert_cookie_present("anaya_td");

    app.assert_database_has("trusted_devices", json!({ "user_id": user.id }))
        .await;
    Ok(())
}

#[laravel::test]
async fn an_untrusted_sign_in_sets_no_cookie(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;

    app.post("/login/two-factor")
        .with_session(pending_session(&user))
        .form([("code", current_code().as_str())])
        .await
        .assert_authenticated_as(&user)
        .assert_cookie_missing("anaya_td");

    app.assert_database_empty("trusted_devices").await;
    Ok(())
}

#[laravel::test]
async fn a_code_works_only_once(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let code = current_code();

    app.post("/login/two-factor")
        .with_session(pending_session(&user))
        .form([("code", code.as_str())])
        .await
        .assert_authenticated_as(&user);

    app.post("/login/two-factor")
        .from("/login/two-factor")
        .with_session(pending_session(&user))
        .form([("code", code.as_str())])
        .await
        .assert_redirect_back_with_errors(&["code"])
        .assert_guest();
    Ok(())
}

#[laravel::test]
async fn five_wrong_codes_lock_the_challenge(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;

    for _ in 0..5 {
        app.post("/login/two-factor")
            .with_session(pending_session(&user))
            .form([("code", "000000")])
            .await;
    }

    app.post("/login/two-factor")
        .from("/login/two-factor")
        .with_session(pending_session(&user))
        .form([("code", current_code().as_str())])
        .await
        .assert_redirect_back_with_errors(&["code"])
        .assert_guest();
    Ok(())
}

#[laravel::test]
async fn a_trusted_browser_skips_the_code(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let trusted = app
        .post("/login/two-factor")
        .with_session(pending_session(&user))
        .form([("code", current_code().as_str()), ("trust", "true")])
        .await;
    let token = trusted.cookie("anaya_td").expect("the trust cookie");

    app.post("/login")
        .cookie("anaya_td", &token)
        .form(sign_in())
        .await
        .assert_redirect_to("/")
        .assert_authenticated_as(&user);
    Ok(())
}

#[laravel::test]
async fn an_account_without_a_factor_must_enroll_first(app: Application) -> laravel::Result<()> {
    let user = operator().await?;

    app.get("/")
        .acting_as(&user)
        .await
        .assert_redirect_to("/settings/security");
    app.get("/settings/security")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Settings/Security");
    Ok(())
}

#[laravel::test]
async fn a_session_that_skipped_the_code_is_sent_back(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;

    app.get("/")
        .acting_as(&user)
        .await
        .assert_redirect_to("/login/two-factor")
        .assert_session_has("two_factor.pending_user", user.id)
        .assert_guest();
    Ok(())
}

#[laravel::test]
#[laravel::test]
async fn signing_out_forgets_the_trusted_browser(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let trusted = app
        .post("/login/two-factor")
        .with_session(pending_session(&user))
        .form([("code", current_code().as_str()), ("trust", "true")])
        .await;

    app.post("/logout")
        .with_cookies_from(&trusted)
        .await
        .assert_redirect_to("/login")
        .assert_cookie_expired("anaya_td");

    app.assert_database_empty("trusted_devices").await;
    Ok(())
}

#[laravel::test]
async fn form_posts_are_gated_too(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;

    app.post("/settings/security/totp")
        .acting_as(&user)
        .await
        .assert_redirect_to("/login/two-factor");
    Ok(())
}
