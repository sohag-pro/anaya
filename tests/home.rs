mod support;

use laravel::testing::prelude::*;
use support::*;

#[laravel::test]
async fn the_home_page_renders_the_overview(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;

    app.get("/")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Home");
    Ok(())
}

#[laravel::test]
async fn the_more_page_renders(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;

    app.get("/more")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("More");
    Ok(())
}
