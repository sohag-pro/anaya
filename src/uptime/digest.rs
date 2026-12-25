//! The Services digest: every few hours, one push that sums up what went down and what came
//! back since the last one. Each flagged event goes out once.

use std::collections::BTreeMap;

use laravel::time::tz::TimeZone;
use laravel::time::{Timestamp, ToSpan};

use crate::models::{AlertKind, MonitorState, UptimeEvent, UptimeMonitor, User};
use crate::push::{self, Notification};

/// Periods this close together read as one outage.
const MERGE_SECONDS: i64 = 5;
const LINES_MAX: usize = 4;

#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub from: Timestamp,
    pub to: Option<Timestamp>,
    pub offline: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub name: String,
    pub down_now: bool,
    pub offline: bool,
    pub spans: Vec<Span>,
    pub down_seconds: i64,
}

/// Joins periods that touch, keeping the worse status.
pub fn merge(mut spans: Vec<Span>) -> Vec<Span> {
    spans.sort_by_key(|span| span.from);
    let mut out: Vec<Span> = Vec::new();
    for span in spans {
        if let Some(last) = out.last_mut() {
            let reaches = match last.to {
                None => true,
                Some(to) => span.from <= to + MERGE_SECONDS.seconds(),
            };
            if reaches {
                last.to = match (last.to, span.to) {
                    (None, _) | (_, None) => None,
                    (Some(a), Some(b)) => Some(a.max(b)),
                };
                last.offline |= span.offline;
                continue;
            }
        }
        out.push(span);
    }
    out
}

fn duration_words(seconds: i64) -> String {
    let minutes = (seconds + 30) / 60;
    match minutes {
        0 => "under a minute".to_owned(),
        m if m < 60 => format!("{m} min"),
        m if m < 1_440 => {
            let (h, rest) = (m / 60, m % 60);
            if rest == 0 {
                format!("{h} h")
            } else {
                format!("{h} h {rest} min")
            }
        }
        m => format!("{} d {} h", m / 1_440, (m % 1_440) / 60),
    }
}

fn clock(at: Timestamp, tz: &TimeZone) -> String {
    at.to_zoned_datetime(tz.clone()).strftime("%H:%M").to_string()
}

fn line(row: &Row, now: Timestamp, tz: &TimeZone) -> String {
    if row.down_now {
        let since = row
            .spans
            .iter()
            .rev()
            .find(|span| span.to.is_none())
            .map(|span| span.from)
            .unwrap_or(now);
        let word = if row.offline { "Offline" } else { "Degraded" };
        return format!(
            "{} · {word} since {} ({})",
            row.name,
            clock(since, tz),
            duration_words(now.duration_since(since).as_secs())
        );
    }
    let outages = match row.spans.len() {
        1 => "1 outage".to_owned(),
        n => format!("{n} outages"),
    };
    format!(
        "{} · {outages}, {} down, back up",
        row.name,
        duration_words(row.down_seconds)
    )
}

/// The push for these rows, worst first. None when there is nothing to say.
pub fn notification(rows: &[Row], now: Timestamp, tz: &TimeZone) -> Option<Notification> {
    if rows.is_empty() {
        return None;
    }
    let down: Vec<&Row> = rows.iter().filter(|row| row.down_now).collect();
    let title = match (down.as_slice(), rows) {
        ([one], _) => format!("{} is down", one.name),
        ([], [one]) => format!("{} was down, now back up", one.name),
        ([], all) => format!("{} services had outages, all back up", all.len()),
        (many, _) => format!("{} services are down", many.len()),
    };
    let mut lines: Vec<String> = rows.iter().take(LINES_MAX).map(|row| line(row, now, tz)).collect();
    if rows.len() > LINES_MAX {
        lines.push(format!("and {} more", rows.len() - LINES_MAX));
    }
    Some(
        Notification::new(title, lines.join("\n"), "/services".to_owned())
            .tag("services", "digest")
            .urgent(),
    )
}

/// The flagged events not yet sent, with the rows they make.
pub async fn pending(stale_hours: i64) -> laravel::Result<(Vec<UptimeEvent>, Vec<Row>)> {
    let now = laravel::now().timestamp();
    let events = UptimeEvent::query()
        .filter(UptimeEvent::alert_kind.is_not_null())
        .filter(UptimeEvent::alerted_at.is_null())
        .filter(UptimeEvent::created_at.ge(now - stale_hours.max(1).hours()))
        .order_by(UptimeEvent::started_at)
        .get()
        .await?;
    let mut by_monitor: BTreeMap<u64, Vec<&UptimeEvent>> = BTreeMap::new();
    for event in &events {
        by_monitor.entry(event.uptime_monitor_id).or_default().push(event);
    }

    let mut rows = Vec::new();
    for (monitor_id, flagged) in by_monitor {
        let Some(monitor) = UptimeMonitor::find(monitor_id).await? else {
            continue;
        };
        let mut spans: Vec<Span> = Vec::new();
        for event in flagged {
            if event.alert_kind == Some(AlertKind::Up) {
                // The outage this recovery ends: every bad period since the good one before it.
                let previous_up = UptimeEvent::query()
                    .filter(UptimeEvent::uptime_monitor_id.eq(monitor_id))
                    .filter(UptimeEvent::operational.eq(true))
                    .filter(UptimeEvent::started_at.lt(event.started_at))
                    .order_by(UptimeEvent::started_at.desc())
                    .first()
                    .await?;
                let mut query = UptimeEvent::query()
                    .filter(UptimeEvent::uptime_monitor_id.eq(monitor_id))
                    .filter(UptimeEvent::operational.eq(false))
                    .filter(UptimeEvent::started_at.lt(event.started_at));
                if let Some(previous_up) = previous_up {
                    query = query.filter(UptimeEvent::started_at.gt(previous_up.started_at));
                }
                for bad in query.get().await? {
                    spans.push(Span {
                        from: bad.started_at,
                        to: Some(bad.ended_at.unwrap_or(event.started_at)),
                        offline: bad.offline,
                    });
                }
            } else {
                spans.push(Span {
                    from: event.started_at,
                    to: event.ended_at,
                    offline: event.offline,
                });
            }
        }
        let spans = merge(spans);
        let down_now = matches!(monitor.state(), MonitorState::Offline | MonitorState::Degraded);
        let down_seconds = spans
            .iter()
            .map(|span| span.to.unwrap_or(now).duration_since(span.from).as_secs().max(0))
            .sum();
        rows.push(Row {
            name: monitor.name.clone(),
            down_now,
            offline: monitor.offline || spans.iter().any(|span| span.offline),
            spans,
            down_seconds,
        });
    }
    rows.sort_by(|a, b| {
        let rank = |row: &Row| match (row.down_now, row.offline) {
            (true, true) => 0,
            (true, false) => 1,
            _ => 2,
        };
        rank(a)
            .cmp(&rank(b))
            .then(b.down_seconds.cmp(&a.down_seconds))
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok((events, rows))
}

/// Sends the digest when one is due. Runs hourly; goes out every `digest_every_hours` hours.
pub async fn run(force: bool) -> laravel::Result<bool> {
    let config = super::config();
    let tz = crate::settings::timezone().await?;
    let now = laravel::now().timestamp();
    let every = config.digest_every_hours.clamp(1, 12);
    let hour = i64::from(now.to_zoned_datetime(tz.clone()).hour());
    if !force && hour % every != 0 {
        return Ok(false);
    }
    let (events, rows) = pending(config.digest_stale_hours).await?;
    let Some(notification) = notification(&rows, now, &tz) else {
        return Ok(false);
    };
    let mut delivered = 0;
    for user in User::query().get().await? {
        delivered += push::notify(user.id, &notification).await;
    }
    if delivered == 0 {
        // Kept for the next digest, until it goes stale.
        return Ok(false);
    }
    for mut event in events {
        laravel::model::update!(event { alerted_at: Some(now) }).await?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    #[test]
    fn touching_periods_merge_and_the_worse_status_wins() {
        let spans = merge(vec![
            Span {
                from: at("2027-01-10T10:00:00Z"),
                to: Some(at("2027-01-10T10:05:00Z")),
                offline: false,
            },
            Span {
                from: at("2027-01-10T10:05:03Z"),
                to: Some(at("2027-01-10T10:09:00Z")),
                offline: true,
            },
            Span {
                from: at("2027-01-10T11:00:00Z"),
                to: None,
                offline: false,
            },
        ]);
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].to, Some(at("2027-01-10T10:09:00Z")));
        assert!(spans[0].offline);
        assert_eq!(spans[1].to, None);
    }

    #[test]
    fn the_title_leads_with_what_is_still_down() {
        let tz = TimeZone::UTC;
        let now = at("2027-01-10T12:00:00Z");
        let down = Row {
            name: "Website".into(),
            down_now: true,
            offline: true,
            spans: vec![Span {
                from: at("2027-01-10T11:48:00Z"),
                to: None,
                offline: true,
            }],
            down_seconds: 720,
        };
        let back = Row {
            name: "API".into(),
            down_now: false,
            offline: true,
            spans: vec![Span {
                from: at("2027-01-10T09:00:00Z"),
                to: Some(at("2027-01-10T09:06:00Z")),
                offline: true,
            }],
            down_seconds: 360,
        };
        let digest = notification(&[down.clone(), back.clone()], now, &tz).unwrap();
        assert_eq!(digest.title, "Website is down");
        assert_eq!(
            digest.body,
            "Website · Offline since 11:48 (12 min)\nAPI · 1 outage, 6 min down, back up"
        );
        assert_eq!(
            notification(&[back], now, &tz).unwrap().title,
            "API was down, now back up"
        );
        assert!(notification(&[], now, &tz).is_none());
    }
}
