//! Telling the owner. After each scan, actively exploited and critical alerts push at once;
//! everything else that pages waits for the digest at 09:00 and 17:00 in the owner's timezone.
//! A repository's first scan records levels silently, except for urgent alerts, so a new
//! repository never floods. Each alert pages again only when its reason rises.

use std::collections::BTreeMap;

use laravel::model::update;
use laravel::time::Timestamp;

use super::policy::{self, Decision, Facts, Reason};
use crate::models::{AlertState, Repository, SecurityAlert, Severity, User};
use crate::push::{self, Notification};
use crate::settings;

/// Local hours the digest goes out.
pub const DIGEST_HOURS: [i8; 2] = [9, 17];
/// Urgent alerts in one repository that still push one by one; more group into one push.
const SINGLE_MAX: usize = 3;
const DIGEST_LINES: usize = 6;

pub fn board_url(repo: &Repository) -> String {
    format!("/security/{}", repo.id)
}

fn label(reason: Reason) -> &'static str {
    match reason {
        Reason::Kev => "actively exploited",
        Reason::Epss => "likely to be exploited",
        Reason::Critical => "critical",
        Reason::High => "high",
        Reason::Unknown => "unrated",
        Reason::Medium => "medium",
        Reason::Low => "low",
    }
}

/// "2 exploited, 1 critical, 3 high": exploited counts only as exploited, unknown folds into high.
pub fn buckets<'a>(alerts: impl IntoIterator<Item = &'a SecurityAlert>) -> String {
    let mut counts: BTreeMap<u8, (usize, &'static str)> = BTreeMap::new();
    for alert in alerts {
        let (order, word) = if alert.kev {
            (0, "exploited")
        } else {
            match alert.severity {
                Severity::Critical => (1, "critical"),
                Severity::High | Severity::Unknown => (2, "high"),
                Severity::Medium => (3, "medium"),
                Severity::Low => (4, "low"),
            }
        };
        counts.entry(order).or_insert((0, word)).0 += 1;
    }
    counts
        .values()
        .map(|(count, word)| format!("{count} {word}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The push for urgent alerts found in one repository.
pub fn urgent_push(repo: &Repository, items: &[(&SecurityAlert, Reason)]) -> Option<Notification> {
    match items {
        [] => None,
        [(alert, reason)] => Some(single(repo, alert, *reason)),
        _ => {
            let alerts: Vec<&SecurityAlert> = items.iter().map(|(alert, _)| *alert).collect();
            Some(
                Notification::new(
                    format!("{} urgent security alerts in {}", items.len(), repo.name),
                    buckets(alerts),
                    board_url(repo),
                )
                .tag("security", format!("repo-{}", repo.id))
                .urgent(),
            )
        }
    }
}

fn single(repo: &Repository, alert: &SecurityAlert, reason: Reason) -> Notification {
    let fix = match &alert.fixed_version {
        Some(version) => format!("Fixed in {version}."),
        None => "No fix released yet.".to_owned(),
    };
    Notification::new(
        format!("{} {} in {}", capitalized(label(reason)), alert.canonical_id, repo.name),
        format!("{} in {}. {fix}", alert.package_name, repo.full_name()),
        format!("{}?alert={}", board_url(repo), alert.id),
    )
    .tag("security", alert.id)
    .urgent()
}

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

async fn deliver(notification: &Notification) -> laravel::Result<usize> {
    let mut delivered = 0;
    for user in User::query().get().await? {
        delivered += push::notify(user.id, notification).await;
    }
    Ok(delivered)
}

/// Decides every live alert of a repository after its scan: urgent ones push now, the rest
/// queue for the digest, a first scan records quietly. A push that reached no browser is tried
/// again after the next scan.
pub async fn after_scan(repo: &Repository, baseline: bool) -> laravel::Result<()> {
    let rules = super::rules().await?;
    let quiet = !settings::get_bool("vulnerabilities.alerts").await?;
    let now = laravel::now().timestamp();
    let mut alerts = SecurityAlert::query()
        .filter(SecurityAlert::repository_id.eq(repo.id))
        .filter(SecurityAlert::state.eq(AlertState::Open))
        .filter(SecurityAlert::dismissed_at.is_null())
        .get()
        .await?;
    let mut urgent: Vec<(usize, Reason)> = Vec::new();
    for (index, alert) in alerts.iter_mut().enumerate() {
        let notified = alert.notified_level.as_deref().and_then(Reason::parse);
        // While alerts are off everything is recorded quietly, urgent alerts too, so turning
        // alerts back on doesn't replay them.
        match policy::decide(&Facts::from(&*alert), notified, baseline || quiet, &rules) {
            None => {}
            Some(Decision::Silent(reason)) => record(alert, reason, false, now).await?,
            Some(Decision::Page(reason)) if reason.is_urgent() && !quiet => urgent.push((index, reason)),
            Some(Decision::Page(reason)) => record(alert, reason, !quiet, now).await?,
        }
    }
    if urgent.is_empty() {
        return Ok(());
    }
    let pushes: Vec<Notification> = if urgent.len() <= SINGLE_MAX && !baseline {
        urgent
            .iter()
            .map(|(index, reason)| single(repo, &alerts[*index], *reason))
            .collect()
    } else {
        let items: Vec<(&SecurityAlert, Reason)> = urgent
            .iter()
            .map(|(index, reason)| (&alerts[*index], *reason))
            .collect();
        urgent_push(repo, &items).into_iter().collect()
    };
    let mut delivered = 0;
    for notification in &pushes {
        delivered += deliver(notification).await?;
    }
    if delivered == 0 {
        return Ok(());
    }
    for (index, reason) in urgent {
        record(&mut alerts[index], reason, false, now).await?;
    }
    Ok(())
}

async fn record(alert: &mut SecurityAlert, reason: Reason, digest: bool, now: Timestamp) -> laravel::Result<()> {
    update!(alert {
        notified_level: Some(reason.as_str().to_owned()),
        notified_at: Some(now),
        digest_pending: digest || alert.digest_pending,
    })
    .await
}

/// One repository's line in the digest.
#[derive(Debug, Clone, PartialEq)]
pub struct DigestRow {
    pub name: String,
    pub count: usize,
    pub kev: usize,
    pub buckets: String,
}

/// The digest push for these rows, busiest first. `None` when there is nothing to say.
pub fn digest_push(rows: &[DigestRow]) -> Option<Notification> {
    let total: usize = rows.iter().map(|row| row.count).sum();
    if total == 0 {
        return None;
    }
    let title = match rows {
        [one] if one.count == 1 => format!("1 new security alert in {}", one.name),
        [one] => format!("{} new security alerts in {}", one.count, one.name),
        _ => format!("{total} new security alerts in {} repositories", rows.len()),
    };
    let mut lines: Vec<String> = rows
        .iter()
        .take(DIGEST_LINES)
        .map(|row| format!("{} · {}", row.name, row.buckets))
        .collect();
    if rows.len() > DIGEST_LINES {
        lines.push(format!("and {} more", rows.len() - DIGEST_LINES));
    }
    Some(Notification::new(title, lines.join("\n"), "/security").tag("security", "digest"))
}

/// Sends the digest at its hours, or now when `force`. Alerts dismissed, acknowledged or fixed
/// while waiting are left out. Returns whether a push went out.
pub async fn digest(force: bool) -> laravel::Result<bool> {
    let zone = settings::timezone().await?;
    let hour = laravel::now().timestamp().to_zoned_datetime(zone).hour();
    if !force && !DIGEST_HOURS.contains(&hour) {
        return Ok(false);
    }
    if !super::enabled().await? || !settings::get_bool("vulnerabilities.alerts").await? {
        return Ok(false);
    }
    let pending = SecurityAlert::query()
        .filter(SecurityAlert::digest_pending.eq(true))
        .get()
        .await?;
    let (live, stale): (Vec<SecurityAlert>, Vec<SecurityAlert>) = pending
        .into_iter()
        .partition(|alert| alert.is_live() && alert.acknowledged_at.is_none());
    for mut alert in stale {
        update!(alert { digest_pending: false }).await?;
    }
    let mut by_repo: BTreeMap<u64, Vec<&SecurityAlert>> = BTreeMap::new();
    for alert in &live {
        by_repo.entry(alert.repository_id).or_default().push(alert);
    }
    let mut rows = Vec::new();
    for (repo_id, alerts) in &by_repo {
        let name = match Repository::find(*repo_id).await? {
            Some(repo) => repo.name,
            None => continue,
        };
        rows.push(DigestRow {
            name,
            count: alerts.len(),
            kev: alerts.iter().filter(|alert| alert.kev).count(),
            buckets: buckets(alerts.iter().copied()),
        });
    }
    rows.sort_by(|a, b| b.kev.cmp(&a.kev).then(b.count.cmp(&a.count)).then(a.name.cmp(&b.name)));
    let Some(notification) = digest_push(&rows) else {
        return Ok(false);
    };
    if deliver(&notification).await? == 0 {
        // Kept for the next digest.
        return Ok(false);
    }
    for mut alert in live {
        update!(alert { digest_pending: false }).await?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_digest_names_one_repository_or_counts_them() {
        let row = |name: &str, count, buckets: &str| DigestRow {
            name: name.into(),
            count,
            kev: 0,
            buckets: buckets.into(),
        };
        let one = digest_push(&[row("example-app", 1, "1 high")]).unwrap();
        assert_eq!(one.title, "1 new security alert in example-app");
        assert_eq!(one.body, "example-app · 1 high");
        assert_eq!(one.url, "/security");
        let many = digest_push(&[
            row("example-app", 3, "2 high, 1 medium"),
            row("example-api", 1, "1 medium"),
        ])
        .unwrap();
        assert_eq!(many.title, "4 new security alerts in 2 repositories");
        assert_eq!(many.body, "example-app · 2 high, 1 medium\nexample-api · 1 medium");
        assert!(digest_push(&[]).is_none());
    }
}
