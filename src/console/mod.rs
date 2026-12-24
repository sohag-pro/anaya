mod push_vapid;
mod reset_two_factor;
mod server;
mod uptime;
mod user_create;

use laravel::schedule::{self, Schedule};

use crate::deadlines;
use crate::tasks::reminders;
use crate::two_factor::trusted;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.call(trusted::prune_expired).daily();
    schedule.call(send_task_reminders).every_minute();
    schedule
        .call(deadlines::sync_all)
        .name("deadlines-sync")
        .cron("17 */6 * * *")
        .without_overlapping();
    schedule.call(send_deadline_reminders).every_minute();
    schedule.call(send_deadline_digest).hourly();
    schedule
        .call(sync_services)
        .name("uptime-sync")
        .every_minute()
        .without_overlapping();
    schedule.call(send_services_digest).hourly();
    schedule
        .call(refresh_server)
        .name("server-refresh")
        .cron("*/5 * * * *")
        .without_overlapping();
}

async fn send_task_reminders() -> laravel::Result<()> {
    reminders::tick().await.map(|_| ())
}

async fn send_deadline_reminders() -> laravel::Result<()> {
    deadlines::reminders::tick().await.map(|_| ())
}

async fn send_deadline_digest() -> laravel::Result<()> {
    deadlines::reminders::digest().await.map(|_| ())
}

async fn sync_services() -> laravel::Result<()> {
    // A OneUptime failure is saved for the Services screen; only database errors fail the run.
    let _ = crate::uptime::sync().await?;
    Ok(())
}

async fn send_services_digest() -> laravel::Result<()> {
    crate::uptime::digest::run(false).await.map(|_| ())
}

async fn refresh_server() -> laravel::Result<()> {
    // A TrueNAS failure is saved for the Server screen; only database errors fail the run.
    let _ = crate::server::refresh().await?;
    Ok(())
}
