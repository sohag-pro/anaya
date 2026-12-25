use laravel::auth::Authenticated;
use laravel::broadcast::Channels;

use crate::models::User;

/// Live topics. Anaya has one owner, so any signed-in user may listen; guests get a 403.
pub fn routes(channel: &mut Channels) {
    for topic in crate::live::TOPICS {
        channel.private(topic, signed_in);
    }
}

async fn signed_in(_user: Authenticated<User>) -> bool {
    true
}
