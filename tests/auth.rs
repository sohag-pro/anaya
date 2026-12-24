use app::models::User;
use laravel::model::create;
use laravel::testing::prelude::*;

const PASSWORD: &str = "Correct-horse-9";

async fn operator() -> laravel::Result<User> {
    create!(User {
        name: "Operator",
        email: "operator@example.com",
        password: PASSWORD
    })
    .await
}

fn credentials(password: &str) -> [(&'static str, String); 2] {
    [("email", "operator@example.com".into()), ("password", password.into())]
}

#[laravel::test]
async fn guests_are_sent_to_sign_in(app: Application) {
    app.get("/").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn the_sign_in_page_renders(app: Application) {
    app.get("/login")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Auth/Login");
}

#[laravel::test]
async fn the_operator_signs_in_and_lands_home(app: Application) -> laravel::Result<()> {
    let user = operator().await?;

    app.post("/login")
        .form(credentials(PASSWORD))
        .await
        .assert_redirect_to("/")
        .assert_authenticated_as(&user);
    Ok(())
}

#[laravel::test]
async fn the_email_is_matched_whatever_its_case(app: Application) -> laravel::Result<()> {
    let user = operator().await?;

    app.post("/login")
        .form([("email", "Operator@Example.com"), ("password", PASSWORD)])
        .await
        .assert_authenticated_as(&user);
    Ok(())
}

#[laravel::test]
async fn a_wrong_password_is_rejected(app: Application) -> laravel::Result<()> {
    operator().await?;

    app.post("/login")
        .from("/login")
        .form(credentials("wrong"))
        .await
        .assert_redirect_back_with_errors(&["email"])
        .assert_session_missing_input("password")
        .assert_guest();
    Ok(())
}

#[laravel::test]
async fn five_failures_from_one_network_lock_the_form(app: Application) -> laravel::Result<()> {
    operator().await?;
    for _ in 0..5 {
        app.post("/login").from("/login").form(credentials("wrong")).await;
    }

    app.post("/login")
        .from("/login")
        .form(credentials(PASSWORD))
        .follow_redirects()
        .await
        .assert_inertia()
        .component("Auth/Login")
        .has("errors.email");
    app.get("/").await.assert_redirect_to("/login");
    Ok(())
}

#[laravel::test]
async fn twenty_failures_lock_the_account_from_every_network(app: Application) -> laravel::Result<()> {
    operator().await?;
    for attempt in 0..20u8 {
        app.post("/login")
            .with_ip([203, 0, 113, attempt])
            .from("/login")
            .form(credentials("wrong"))
            .await;
    }

    app.post("/login")
        .with_ip([198, 51, 100, 1])
        .from("/login")
        .form(credentials(PASSWORD))
        .await
        .assert_redirect_back_with_errors(&["email"])
        .assert_guest();
    Ok(())
}

#[laravel::test]
async fn signing_out_ends_the_session(app: Application) -> laravel::Result<()> {
    let user = operator().await?;

    app.post("/logout")
        .acting_as(&user)
        .await
        .assert_redirect_to("/login")
        .assert_guest();
    Ok(())
}

#[laravel::test]
async fn signed_in_visitors_skip_the_sign_in_page(app: Application) -> laravel::Result<()> {
    let user = operator().await?;

    app.get("/login").acting_as(&user).await.assert_redirect_to("/");
    Ok(())
}

#[laravel::test]
async fn the_privacy_policy_is_public(app: Application) {
    app.get("/privacy")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Privacy");
}
