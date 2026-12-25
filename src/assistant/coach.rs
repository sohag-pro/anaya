//! The limit coach. It reads the Claude plan limits the probe keeps, says how each window stands
//! and where it is heading, and warns once per window and cycle as use passes 85%, 95% and the
//! limit itself. Background Claude work already waits at the levels set in Settings, Claude.

use laravel::cache;
use laravel::time::{Timestamp, ToSpan};
use serde_json::json;

use crate::claude::limits::{self, Forecast, Kind, Window};
use crate::models::AssistantRole;
use crate::push::{self, Notification};

use super::answer::Reply;

/// A warning level, lowest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// At 85%, or projected to reach the limit before the reset.
    High,
    Critical,
    Maxed,
}

impl Level {
    pub fn key(self) -> &'static str {
        match self {
            Level::High => "high",
            Level::Critical => "critical",
            Level::Maxed => "maxed",
        }
    }

    const ALL: [Level; 3] = [Level::High, Level::Critical, Level::Maxed];
}

/// The level a window has reached, if any.
pub fn level(window: &Window, forecast: &Forecast) -> Option<Level> {
    if window.used >= 100.0 {
        Some(Level::Maxed)
    } else if window.used >= 95.0 {
        Some(Level::Critical)
    } else if window.used >= 85.0 || matches!(forecast, Forecast::Hit { .. }) {
        Some(Level::High)
    } else {
        None
    }
}

/// "2h 10m", "35m" or "3d 4h".
pub fn span(seconds: i64) -> String {
    let minutes = (seconds.max(0) + 59) / 60;
    let (days, hours, minutes) = (minutes / 1440, minutes % 1440 / 60, minutes % 60);
    match (days, hours) {
        (0, 0) => format!("{minutes}m"),
        (0, _) => format!("{hours}h {minutes}m"),
        _ => format!("{days}d {hours}h"),
    }
}

/// One line per window: how much is used, when it resets, and where it is heading.
pub fn line(window: &Window, forecast: &Forecast, now: Timestamp) -> String {
    let mut text = format!("{}: {:.0}% used", window.label, window.used);
    if let Some(resets) = window.resets_at.filter(|at| *at > now) {
        text.push_str(&format!(", resets in {}", span(resets.as_second() - now.as_second())));
    }
    match forecast {
        Forecast::Maxed => text.push_str(". Used up until the reset."),
        Forecast::Hit { eta, rate_per_hour } => text.push_str(&format!(
            ", burning {rate_per_hour:.0}% an hour. On pace to run out in {}.",
            span(eta.as_second() - now.as_second())
        )),
        Forecast::Safe {
            at_reset,
            rate_per_hour,
        } if window.kind != Kind::Spend => text.push_str(&format!(
            ", burning {rate_per_hour:.0}% an hour. On pace for {at_reset:.0}% at the reset."
        )),
        _ => text.push('.'),
    }
    text
}

/// Every window with its forecast, from the stored snapshot.
pub async fn read() -> laravel::Result<Option<Vec<(Window, Forecast)>>> {
    let Some(snapshot) = limits::snapshot().await? else {
        return Ok(None);
    };
    if snapshot.windows.is_empty() {
        return Ok(None);
    }
    let now = laravel::now().timestamp();
    let mut out = Vec::new();
    for window in snapshot.windows {
        let samples = limits::samples(&window.id, now - 12.hours()).await?;
        let forecast = limits::forecast(&window, &samples, now);
        out.push((window, forecast));
    }
    Ok(Some(out))
}

/// The limit outlook, as a reply.
pub async fn outlook() -> laravel::Result<Reply> {
    let Some(windows) = read().await? else {
        return Ok(Reply::new(
            "coach",
            "Claude limits are not being read yet. Set up the limits login in Settings, Claude.",
        ));
    };
    let now = laravel::now().timestamp();
    let lines: Vec<String> = windows
        .iter()
        .map(|(window, forecast)| line(window, forecast, now))
        .collect();
    let payload = json!({
        "windows": windows.iter().map(|(window, forecast)| json!({
            "label": window.label,
            "used": window.used,
            "resetsAt": window.resets_at,
            "forecast": forecast,
            "level": level(window, forecast).map(Level::key),
        })).collect::<Vec<_>>(),
    });
    Ok(Reply::new("coach", lines.join("\n")).payload(payload))
}

fn cycle(window: &Window) -> String {
    match window.resets_at {
        Some(at) => (at.as_second() / 600).to_string(),
        None => laravel::now().timestamp().strftime("%Y%m").to_string(),
    }
}

/// Warns about each window that reached a new level this cycle. Returns how many warnings went out.
pub async fn watch() -> laravel::Result<usize> {
    if !crate::settings::get_bool("assistant.coach").await? {
        return Ok(0);
    }
    let Some(owner) = crate::internet::alerts::owner().await? else {
        return Ok(0);
    };
    let Some(windows) = read().await? else {
        return Ok(0);
    };
    let now = laravel::now().timestamp();
    let mut sent = 0;
    for (window, forecast) in windows {
        let Some(reached) = level(&window, &forecast) else {
            continue;
        };
        let key = |level: Level| format!("assistant.coach.{}.{}.{}", window.id, cycle(&window), level.key());
        if !cache::add(&key(reached), true, 8.days()).await? {
            continue;
        }
        for lower in Level::ALL.into_iter().filter(|lower| *lower < reached) {
            cache::add(&key(lower), true, 8.days()).await?;
        }
        let text = line(&window, &forecast, now);
        let mut session = super::active(owner.id).await?;
        let reply = Reply::new("coach", text.clone()).payload(json!({ "level": reached.key(), "window": window.id }));
        super::post(
            &mut session,
            AssistantRole::Assistant,
            &text,
            super::Channel::Web,
            Some(&reply),
        )
        .await?;
        // A used-up window is already announced by the limits probe...
        if reached != Level::Maxed {
            let title = match reached {
                Level::Critical => format!("Claude {} limit almost used up", window.label.to_lowercase()),
                _ => format!("Claude {} limit running high", window.label.to_lowercase()),
            };
            let notification = Notification::new(title, text, "/assistant").tag("assistant-coach", &window.id);
            push::notify(owner.id, &notification).await;
        }
        sent += 1;
    }
    Ok(sent)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(used: f64, resets_in: i64, now: Timestamp) -> Window {
        Window {
            id: "session".into(),
            label: "Session".into(),
            kind: Kind::Session,
            used,
            resets_at: Some(now + resets_in.minutes()),
        }
    }

    #[test]
    fn levels_climb_with_use_and_forecast() {
        let now = Timestamp::now();
        let safe = Forecast::Safe {
            at_reset: 50.0,
            rate_per_hour: 2.0,
        };
        let hit = Forecast::Hit {
            eta: now + 30.minutes(),
            rate_per_hour: 20.0,
        };
        assert_eq!(level(&window(40.0, 60, now), &safe), None);
        assert_eq!(level(&window(40.0, 60, now), &hit), Some(Level::High));
        assert_eq!(level(&window(86.0, 60, now), &safe), Some(Level::High));
        assert_eq!(level(&window(96.0, 60, now), &safe), Some(Level::Critical));
        assert_eq!(level(&window(100.0, 60, now), &Forecast::Maxed), Some(Level::Maxed));
    }

    #[test]
    fn lines_read_plainly() {
        let now = Timestamp::now();
        let hit = Forecast::Hit {
            eta: now + 45.minutes(),
            rate_per_hour: 21.4,
        };
        assert_eq!(
            line(&window(72.0, 130, now), &hit, now),
            "Session: 72% used, resets in 2h 10m, burning 21% an hour. On pace to run out in 45m."
        );
        assert_eq!(span(3 * 86_400 + 4 * 3600), "3d 4h");
    }
}
