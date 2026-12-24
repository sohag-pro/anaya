mod push_vapid;
mod reset_two_factor;
mod user_create;

use laravel::schedule::{self, Schedule};

use crate::tasks::reminders;
use crate::two_factor::trusted;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.call(trusted::prune_expired).daily();
    schedule.call(send_task_reminders).every_minute();
}

async fn send_task_reminders() -> laravel::Result<()> {
    reminders::tick().await.map(|_| ())
}
