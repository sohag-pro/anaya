mod support;

use app::models::User;
use app::two_factor::trusted;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use support::*;

async fn trust_a_browser(app: &Application, user: &User) {
    app.post("/login/two-factor")
        .with_session(pending_session(user))
        .form([("code", current_code().as_str()), ("trust", "true")])
        .await
        .assert_cookie_present("anaya_td");
}

#[laravel::test]
async fn the_command_removes_every_factor(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    trust_a_browser(&app, &user).await;

    app.command_args(["auth:reset-2fa", EMAIL, "--force"])
        .await
        .assert_successful();

    assert!(!User::find(user.id).await?.unwrap().has_totp());
    app.assert_database_empty("trusted_devices").await;
    Ok(())
}

#[laravel::test]
async fn the_command_asks_before_it_resets(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;

    app.command_args(["auth:reset-2fa", EMAIL])
        .expects_confirmation(format!("Remove every second factor from {EMAIL}?"), false)
        .await
        .assert_failed();

    assert!(User::find(user.id).await?.unwrap().has_totp());
    Ok(())
}

#[laravel::test]
async fn the_command_needs_a_known_account(app: Application) {
    app.command_args(["auth:reset-2fa", "nobody@example.com", "--force"])
        .await
        .assert_failed();
}

#[laravel::test]
async fn expired_trusted_browsers_are_pruned(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    trust_a_browser(&app, &user).await;

    trusted::prune_expired().await?;
    app.assert_database_has("trusted_devices", json!({ "user_id": user.id }))
        .await;

    app.travel(31.days());
    trusted::prune_expired().await?;
    app.assert_database_empty("trusted_devices").await;
    Ok(())
}
