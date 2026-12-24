mod support;

use app::models::{TrustedDevice, User};
use laravel::db::{self, col, values};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use support::*;

/// Passes the challenge with "trust this browser" ticked and returns the trust cookie.
async fn trust_a_browser(app: &Application, user: &User) -> String {
    app.post("/login/two-factor")
        .with_session(pending_session(user))
        .form([("code", current_code().as_str()), ("trust", "true")])
        .await
        .cookie("anaya_td")
        .expect("the trust cookie")
}

async fn another_session(user: &User) -> laravel::Result<()> {
    db::table("sessions")
        .insert(values! {
            id: "another-browser",
            user_id: user.id,
            ip_address: "203.0.113.9",
            user_agent: "Another browser",
            payload: "",
            last_activity: laravel::now(),
        })
        .await?;
    Ok(())
}

#[laravel::test]
async fn the_page_lists_browsers_and_marks_this_one(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let token = trust_a_browser(&app, &user).await;
    another_session(&user).await?;

    app.get("/settings/security")
        .acting_as(&user)
        .with_session(passed_session())
        .cookie("anaya_td", &token)
        .await
        .assert_inertia()
        .has_count("trustedBrowsers", 1)
        .equals("trustedBrowsers.0.current", true)
        .equals("sessions.0.userAgent", "Another browser")
        .missing("sessions.0.id");
    Ok(())
}

#[laravel::test]
async fn a_trusted_browser_can_be_forgotten(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let token = trust_a_browser(&app, &user).await;
    let device = TrustedDevice::query().first().await?.expect("the trusted browser");

    app.delete(format!("/settings/security/trusted-browsers/{}", device.id))
        .acting_as(&user)
        .with_session(passed_session())
        .cookie("anaya_td", &token)
        .await
        .assert_redirect()
        .assert_cookie_expired("anaya_td");

    app.assert_database_empty("trusted_devices").await;
    Ok(())
}

#[laravel::test]
async fn another_accounts_browser_is_out_of_reach(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    trust_a_browser(&app, &user).await;
    let device = TrustedDevice::query().first().await?.expect("the trusted browser");
    let stranger = laravel::model::create!(User {
        name: "Stranger",
        email: "stranger@example.com",
        password: PASSWORD
    })
    .await?;

    app.delete(format!("/settings/security/trusted-browsers/{}", device.id))
        .acting_as(&stranger)
        .with_session(passed_session())
        .await
        .assert_status(404);
    Ok(())
}

#[laravel::test]
async fn signing_out_other_browsers_keeps_this_one(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let mine = trust_a_browser(&app, &user).await;
    app.travel(31.seconds());
    trust_a_browser(&app, &user).await;
    another_session(&user).await?;

    app.post("/settings/security/sign-out-others")
        .acting_as(&user)
        .with_session(passed_session())
        .cookie("anaya_td", &mine)
        .form([("password", PASSWORD)])
        .await
        .assert_redirect();

    assert_eq!(TrustedDevice::query().count().await?, 1);
    let others: u64 = db::table("sessions")
        .filter(col("id").eq("another-browser"))
        .count()
        .await?;
    assert_eq!(others, 0);
    Ok(())
}

#[laravel::test]
async fn signing_out_other_browsers_needs_the_password(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    another_session(&user).await?;

    app.post("/settings/security/sign-out-others")
        .acting_as(&user)
        .from("/settings/security")
        .with_session(passed_session())
        .form([("password", "wrong")])
        .await
        .assert_redirect_back_with_errors(&["password"]);

    let others: u64 = db::table("sessions")
        .filter(col("id").eq("another-browser"))
        .count()
        .await?;
    assert_eq!(others, 1);
    Ok(())
}
