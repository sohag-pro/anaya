use laravel::console::{Console, command};

use crate::push;

/// Make a VAPID key pair for web push and print the lines to add to `.env`. Keep the old pair if
/// browsers already subscribed with it: a new pair stops their notifications.
#[command("push:vapid")]
pub async fn push_vapid(console: &mut Console) -> laravel::Result<u8> {
    let (public, private) = push::generate_keys();
    console.line(format!("WEBPUSH_VAPID_PUBLIC_KEY={public}"));
    console.line(format!("WEBPUSH_VAPID_PRIVATE_KEY={private}"));
    console.info("Add these lines to .env and restart the app.");
    Ok(0)
}
