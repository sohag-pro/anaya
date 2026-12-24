use app::models::User;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_home_page_renders_the_overview(app: Application) -> laravel::Result<()> {
    let user = create!(User {
        name: "Operator",
        email: "operator@example.com",
        password: "Correct-horse-9"
    })
    .await?;

    app.get("/")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Home");
    Ok(())
}
