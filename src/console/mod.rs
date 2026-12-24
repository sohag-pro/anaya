mod push_vapid;
mod reset_two_factor;
mod user_create;

use laravel::schedule::{self, Schedule};

use crate::two_factor::trusted;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.call(trusted::prune_expired).daily();
}
