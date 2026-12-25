mod backups;
mod engineer_kit;
mod internet;
mod power;
mod push_vapid;
mod reset_two_factor;
mod server;
mod uptime;
mod user_create;
mod watcher;

use laravel::schedule::{self, Schedule};
use laravel::time::ToSpan;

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
    schedule
        .call(sweep_lan)
        .name("internet-sweep")
        .every_minute()
        .without_overlapping();
    schedule
        .call(watch_uplinks)
        .name("internet-watch")
        .every_minute()
        .without_overlapping();
    schedule
        .call(test_speed)
        .name("internet-speedtest")
        .cron("*/30 * * * *")
        .without_overlapping();
    schedule.call(send_device_digest).cron("5 */3 * * *");
    schedule.call(prune_wan_checks).daily();
    schedule
        .call(roll_up_power)
        .name("power-rollup")
        .every_minute()
        .without_overlapping();
    schedule
        .call(crate::power::watchdog)
        .name("power-watchdog")
        .every_minute();
    schedule.call(crate::power::prune).daily();
    schedule
        .call(hourly_backup)
        .name("backups-run")
        .cron("0 * * * *")
        .without_overlapping();
    schedule.call(backup_health).name("backups-health").cron("40 * * * *");
    schedule
        .call(poll_car)
        .name("car-tick")
        .cron("*/3 * * * *")
        .without_overlapping();
    schedule.call(sync_car).name("car-sync").cron("30 2 * * *");
    schedule
        .call(roll_up_car)
        .name("car-rollup")
        .cron("45 2 * * *")
        .without_overlapping();
    schedule.call(watch_car).name("car-watch").cron("5 * * * *");
    schedule
        .call(remind_people)
        .name("people-reminders")
        .cron("10 * * * *")
        .without_overlapping();
    schedule.call(purge_people).name("people-purge").cron("22 3 * * *");
    schedule.call(purge_notes).name("notes-purge").cron("17 3 * * *");
    schedule.call(crate::ops::prune).name("ops-prune").cron("33 3 * * *");
    schedule.call(probe_github).name("github-probe").every_fifteen_minutes();
    schedule
        .call(sync_repositories)
        .name("repositories-sync")
        .cron("17 4 * * *");
    // A no-op while live updates are off.
    schedule.call(crate::live::tick).name("live-tick").every_minute();
    schedule.call(purge_sms).name("sms-purge").cron("27 3 * * *");
    schedule
        .call(crate::whatsapp::remind_window)
        .name("whatsapp-window")
        .every_minute()
        .without_overlapping();
    schedule.call(purge_whatsapp).name("whatsapp-purge").cron("29 3 * * *");
    schedule
        .call(poll_mail)
        .name("mail-poll")
        .every_thirty_seconds()
        .without_overlapping_for(5.minutes());
    schedule
        .call(send_mail_digest)
        .name("mail-digest")
        .hourly()
        .without_overlapping();
    schedule.call(prune_mail).name("mail-prune").cron("37 3 * * *");
    schedule
        .call(probe_claude_limits)
        .name("claude-limits")
        .every_minute()
        .without_overlapping_for(5.minutes());
    // Security: the scan runs on the cadence from Settings, a full scan nightly, the CISA
    // catalog daily and the digest at 09:00 and 17:00 in the owner's timezone.
    schedule
        .call(crate::security::tick)
        .name("security-scan")
        .every_five_minutes();
    schedule
        .call(scan_all_security)
        .name("security-scan-all")
        .cron("5 3 * * *");
    schedule
        .call(refresh_kev)
        .name("security-kev")
        .cron("15 3 * * *")
        .without_overlapping();
    schedule
        .call(send_security_digest)
        .name("security-digest")
        .hourly()
        .without_overlapping();
    schedule
        .call(reap_runner)
        .name("runner-reap")
        .cron("*/10 * * * *")
        .without_overlapping();
    schedule
        .call(crate::claude::limits::prune)
        .name("claude-prune")
        .cron("47 3 * * *");
    schedule
        .call(crate::reviews::resume)
        .name("reviews-resume")
        .every_five_minutes()
        .without_overlapping();
    schedule
        .call(assistant_sweep)
        .name("assistant-sweep")
        .cron("*/5 * * * *")
        .without_overlapping();
    // Hourly; the brief checks the owner's local weekday and hour itself.
    schedule.call(assistant_brief).name("assistant-brief").cron("0 * * * *");
    // Watcher: a no-op while it is off in Settings. Queued so a hung gh never holds up the
    // scheduler.
    schedule
        .call(crate::watcher::scheduled)
        .name("watcher-tick")
        .every_five_minutes();
    // Campaigns: lapsed lanes, limit pauses and branch reviews every minute; reviewer feedback
    // every five; card reminders and the closed-issue guard every ten; the cost check every
    // fifteen. The issue watch is queued so a hung gh never holds up the scheduler.
    schedule
        .call(crate::campaigns::tick::minute)
        .name("campaigns-tick")
        .every_minute()
        .without_overlapping();
    schedule
        .call(watch_issues)
        .name("campaigns-issue-watch")
        .every_five_minutes();
    schedule
        .call(crate::campaigns::tick::feedback)
        .name("campaigns-feedback")
        .every_five_minutes()
        .without_overlapping();
    schedule
        .call(crate::campaigns::tick::ten_minutes)
        .name("campaigns-cards")
        .cron("*/10 * * * *")
        .without_overlapping();
    schedule
        .call(crate::campaigns::tick::cost_check)
        .name("campaigns-cost")
        .cron("*/15 * * * *")
        .without_overlapping();
}

async fn watch_issues() -> laravel::Result<()> {
    if crate::settings::get_bool(crate::campaigns::ISSUE_WATCH).await? {
        let _ = crate::campaigns::issues::WatchIssues.dispatch().await?;
    }
    Ok(())
}

async fn assistant_sweep() -> laravel::Result<()> {
    crate::assistant::sweep().await?;
    crate::assistant::coach::watch().await.map(|_| ())
}

async fn assistant_brief() -> laravel::Result<()> {
    crate::assistant::brief::tick().await.map(|_| ())
}

async fn reap_runner() -> laravel::Result<()> {
    // Off, or with no host set, the runner is left alone.
    if crate::runner::enabled() {
        let _ = crate::runner::jobs::ReapRunner.dispatch().await?;
    }
    Ok(())
}

async fn probe_claude_limits() -> laravel::Result<()> {
    // A failed probe is saved in the snapshot for the Claude screen; only database errors fail the run.
    crate::claude::limits::probe().await.map(|_| ())
}

async fn scan_all_security() -> laravel::Result<()> {
    if !crate::security::enabled().await? {
        return Ok(());
    }
    // Queued so a hung gh never holds up the scheduler.
    crate::security::ScanSecurity {
        scope: crate::security::Scope::All,
    }
    .dispatch()
    .await
    .map(|_| ())
}

async fn refresh_kev() -> laravel::Result<()> {
    if !crate::security::enabled().await? {
        return Ok(());
    }
    crate::security::kev::refresh().await.map(|_| ())
}

async fn send_security_digest() -> laravel::Result<()> {
    crate::security::notify::digest(false).await.map(|_| ())
}

async fn poll_mail() -> laravel::Result<()> {
    // An IMAP failure is saved on its account; only database errors fail the run.
    crate::mail::poll().await.map(|_| ())
}

async fn send_mail_digest() -> laravel::Result<()> {
    crate::mail::digest::run(false).await.map(|_| ())
}

async fn prune_mail() -> laravel::Result<()> {
    crate::mail::prune().await.map(|_| ())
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

async fn sweep_lan() -> laravel::Result<()> {
    // A router failure only skips this minute; only database errors fail the run.
    let _ = crate::internet::poll().await?;
    Ok(())
}

async fn watch_uplinks() -> laravel::Result<()> {
    let _ = crate::internet::watch().await?;
    Ok(())
}

async fn test_speed() -> laravel::Result<()> {
    let config = crate::internet::config();
    if config.configured() {
        let router = crate::internet::router();
        let _ = crate::internet::speed::maybe_run(&router, &config, crate::internet::speed::Trigger::Auto).await?;
    }
    Ok(())
}

async fn send_device_digest() -> laravel::Result<()> {
    crate::internet::alerts::send_digest().await.map(|_| ())
}

async fn prune_wan_checks() -> laravel::Result<()> {
    crate::internet::wan::prune(&crate::internet::config())
        .await
        .map(|_| ())
}

async fn roll_up_power() -> laravel::Result<()> {
    let config = crate::power::config();
    if config.configured() {
        crate::power::rollup(&config.device).await?;
    }
    Ok(())
}

async fn backup_health() -> laravel::Result<()> {
    crate::backups::expire_stale().await?;
    crate::backups::health().await.map(|_| ())
}

async fn hourly_backup() -> laravel::Result<()> {
    // Unarmed backups stand down silently; a failed run is recorded and alerts on its own.
    crate::backups::run::backup(crate::models::RunTrigger::Schedule, None)
        .await
        .map(|_| ())
}

async fn poll_car() -> laravel::Result<()> {
    // A tracker failure only skips this poll; only database errors fail the run.
    let _ = crate::car::tick().await?;
    Ok(())
}

async fn sync_car() -> laravel::Result<()> {
    let _ = crate::car::sync().await?;
    Ok(())
}

async fn roll_up_car() -> laravel::Result<()> {
    crate::car::trips::nightly().await.map(|_| ())
}

async fn watch_car() -> laravel::Result<()> {
    // Papers and services alert in daytime only; the brief checks its own hour.
    let zone = crate::settings::timezone().await?;
    let hour = laravel::time::Timestamp::now().to_zoned_datetime(zone).hour();
    if (8..22).contains(&hour) {
        crate::car::alerts::watch().await?;
    }
    crate::car::alerts::brief().await.map(|_| ())
}

async fn remind_people() -> laravel::Result<()> {
    crate::people::reminders::tick().await.map(|_| ())
}

async fn purge_notes() -> laravel::Result<()> {
    crate::notes::purge_trash().await.map(|_| ())
}

async fn purge_people() -> laravel::Result<()> {
    crate::people::purge_trash().await.map(|_| ())
}

async fn purge_whatsapp() -> laravel::Result<()> {
    crate::whatsapp::purge().await.map(|_| ())
}

async fn purge_sms() -> laravel::Result<()> {
    crate::sms::purge().await.map(|_| ())
}

async fn probe_github() -> laravel::Result<()> {
    // Queued so a hung gh never holds up the scheduler.
    crate::github::ProbeGithub.dispatch().await.map(|_| ())
}

async fn sync_repositories() -> laravel::Result<()> {
    crate::repositories::SyncRepositories.dispatch().await.map(|_| ())
}
