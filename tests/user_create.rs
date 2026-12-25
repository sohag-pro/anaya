use laravel::testing::prelude::*;

const PASSWORD: &str = "Correct-horse-9";

#[laravel::test]
async fn the_command_creates_the_operator(app: Application) -> laravel::Result<()> {
    app.command_args(["user:create", "Operator@Example.com", "--password", PASSWORD])
        .await
        .assert_successful();

    app.assert_database_has("users", json!({ "email": "operator@example.com", "name": "Operator" }))
        .await;
    Ok(())
}

#[laravel::test]
async fn the_command_refuses_a_weak_password(app: Application) -> laravel::Result<()> {
    app.command_args(["user:create", "operator@example.com", "--password", "short"])
        .await
        .assert_failed();

    app.assert_database_empty("users").await;
    Ok(())
}
