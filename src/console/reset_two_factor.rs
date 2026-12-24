use laravel::console::{Console, command};
use laravel::model::update;
use laravel::time::Timestamp;

use crate::models::{Passkey, TrustedDevice, User};

/// Remove every second factor from an account and forget its trusted browsers, for when the
/// authenticator app is lost. The operator then signs in with the password and enrolls again.
#[command("auth:reset-2fa")]
pub async fn reset_two_factor(
    /// The account's email address.
    email: String,
    /// Skip the confirmation question.
    #[arg(long)]
    force: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    let email = email.trim().to_lowercase();
    let Some(mut user) = User::query().filter(User::email.eq(&email)).first().await? else {
        console.error(format!("No account uses {email}."));
        return Ok(1);
    };

    if !force
        && !console
            .confirm(format!("Remove every second factor from {email}?"))
            .default(false)
            .await?
    {
        console.info("Nothing changed.");
        return Ok(1);
    }

    update!(user {
        two_factor_secret: None::<String>,
        two_factor_confirmed_at: None::<Timestamp>,
        two_factor_last_used_step: None::<i64>,
    })
    .await?;
    let passkeys = Passkey::query().filter(Passkey::user_id.eq(user.id)).delete().await?;
    let forgotten = TrustedDevice::query()
        .filter(TrustedDevice::user_id.eq(user.id))
        .delete()
        .await?;

    console.success(format!(
        "Removed the authenticator app and {passkeys} passkeys from {email}, and forgot {forgotten} trusted browsers."
    ));
    Ok(0)
}
