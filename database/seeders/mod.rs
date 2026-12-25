mod assistant;
mod campaigns;
mod car;
mod claude;
mod deadlines;
mod internet;
mod mail;
mod money;
mod notes;
mod people;
mod power;
mod repositories;
mod reviews;
mod runner;
mod security;
mod server;
mod services;
mod sms;
mod whatsapp;

pub use assistant::assistant;
pub use campaigns::campaigns;
pub use car::car;
pub use claude::claude;
pub use deadlines::deadlines;
pub use internet::internet;
pub use mail::mail;
pub use money::money;
pub use notes::notes;
pub use people::people;
pub use power::power;
pub use repositories::repositories;
pub use reviews::reviews;
pub use runner::runner;
pub use security::security;
pub use server::server;
pub use services::services;
pub use sms::sms;
pub use whatsapp::whatsapp;

use laravel::db::seeder;
use laravel::model::create;

use crate::models::User;

#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    // User::factory().count(10).create().await?;

    create!(User::factory() {
        name: "Test User",
        email: "test@example.com",
    })
    .await?;

    Ok(())
}
