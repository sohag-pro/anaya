mod push_vapid;
mod reset_two_factor;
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
