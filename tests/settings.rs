mod support;

use laravel::testing::prelude::*;
use serde_json::json;
use support::*;

#[laravel::test]
async fn the_settings_list_renders(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;

    app.get("/settings")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Settings/Index");
    Ok(())
}

#[laravel::test]
async fn appearance_shows_the_defaults_until_something_is_saved(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;

    app.get("/settings/appearance")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Settings/Appearance")
        .equals("values.mode", "system")
        .equals("values.accent", "blue")
        .equals("values.text_size", "default")
        .equals("values.reduce_motion", false)
        .equals("appearance.appearance", "system");
    Ok(())
}

#[laravel::test]
async fn saving_appearance_keeps_the_fields_it_did_not_send(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;

    app.put("/settings/appearance")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "mode": "dark", "accent": "green" }))
        .await
        .assert_redirect()
        .assert_session_has("status", "Saved.");

    app.put("/settings/appearance")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "reduce_motion": true }))
        .await
        .assert_redirect();

    app.get("/settings/appearance")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .equals("values.mode", "dark")
        .equals("values.accent", "green")
        .equals("values.reduce_motion", true)
        .equals("appearance.reduceMotion", true);
    Ok(())
}

#[laravel::test]
async fn appearance_rejects_values_outside_the_registry(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;

    app.put("/settings/appearance")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "mode": "sepia", "reduce_motion": "yes", "accent": "green" }))
        .await
        .assert_status(422)
        .assert_json_path("errors.mode", json!(["Choose one of the options."]))
        .assert_json_path("errors.reduce_motion", json!(["Choose on or off."]));

    // Nothing in a failed form is saved, not even the valid field.
    app.get("/settings/appearance")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .equals("values.accent", "blue");
    Ok(())
}

#[laravel::test]
async fn the_first_paint_carries_the_saved_appearance(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    app::settings::put("appearance.mode", &json!("dark"), Some(user.id)).await?;
    app::settings::put("appearance.accent", &json!("purple"), Some(user.id)).await?;
    app::settings::put("appearance.increase_contrast", &json!(true), Some(user.id)).await?;

    let response = app.get("/").acting_as(&user).with_session(passed_session()).await;
    response.assert_ok();
    let html = response.text();
    assert!(html.contains(r#"data-accent="purple""#), "{html}");
    assert!(html.contains(r#"data-contrast="more""#));
    assert!(html.contains(r#"<meta name="color-scheme" content="dark">"#));
    assert!(!html.contains("data-text-size"));
    Ok(())
}

#[laravel::test]
async fn appearance_needs_a_signed_in_owner(app: Application) -> laravel::Result<()> {
    app.put("/settings/appearance")
        .json(json!({ "mode": "dark" }))
        .await
        .assert_status(401);
    Ok(())
}

#[laravel::test]
async fn the_timezone_must_be_a_real_one(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;

    app.put("/settings/general")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "timezone": "Mars/Olympus" }))
        .await
        .assert_status(422);

    app.put("/settings/general")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "timezone": "Asia/Dhaka" }))
        .await
        .assert_redirect();

    app.get("/settings/general")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .component("Settings/General")
        .equals("values.timezone", "Asia/Dhaka");
    Ok(())
}

#[laravel::test]
async fn an_unknown_section_is_not_found(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    app.put("/settings/billing")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "plan": "pro" }))
        .await
        .assert_status(404);
    Ok(())
}
