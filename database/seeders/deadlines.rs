//! Sample deadlines for development and screenshots: `anaya db:seed deadlines`. Fictional data,
//! timed from now, for the first account. The feed address is a placeholder that never syncs.

use laravel::db::seeder;
use laravel::model::create;
use laravel::time::ToSpan;

use crate::deadlines::{Rules, reminders};
use crate::models::{DeadlineEvent, DeadlineFeed, Override, SyncStatus, User};

#[seeder]
pub async fn deadlines() -> laravel::Result<()> {
    let Some(user) = User::query().order_by(User::id).first().await? else {
        return Ok(());
    };
    let now = laravel::now().timestamp();
    let feed = create!(DeadlineFeed {
        user_id: user.id,
        name: "Sample coursework".to_owned(),
        url: "https://calendar.example.edu/sample.ics",
        source_timezone: crate::settings::get_str("general.timezone").await?,
        active: false,
        last_synced_at: Some(now - 2.hours()),
        last_sync_status: Some(SyncStatus::Ok),
        event_count: 7,
    })
    .await?;
    let rules = Rules::load().await?;
    let samples = [
        ("Discussion post 4 - due", "PHI 1101 Unit 4", 1, false),
        ("Graded quiz: unit 4", "MAT 1201 Unit 4", 20, false),
        ("Essay 2 - due", "HIS 1010 Week 5", 74, false),
        ("Learning journal 5 - due", "PHI 1101 Unit 5", 150, false),
        ("Guest talk on research methods", "Online", 52, false),
        ("Last day to request withdrawal", "", 240, true),
        ("Self-quiz 3", "MAT 1201 Unit 3", -30, false),
    ];
    for (index, (summary, location, hours, all_day)) in samples.into_iter().enumerate() {
        let due = now + hours.hours();
        let event = create!(DeadlineEvent {
            deadline_feed_id: feed.id,
            uid: format!("sample-{index}@example.edu"),
            summary: summary.to_owned(),
            location: (!location.is_empty()).then(|| location.to_owned()),
            starts_at: due,
            all_day: all_day,
            due_at: due,
            sequence: 0,
            is_deadline: rules.is_deadline(summary),
            raw_hash: format!("sample-{index}"),
        })
        .await?;
        if summary.starts_with("Guest talk") {
            let mut event = event;
            reminders::set_override(&mut event, Override::Muted).await?;
        } else {
            reminders::schedule(&event, now).await?;
        }
    }
    Ok(())
}
