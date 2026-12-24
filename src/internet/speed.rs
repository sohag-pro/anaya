//! Speed tests from the Anaya host against Cloudflare's speed endpoints, so a result belongs to
//! whichever uplink is active. Automatic tests wait until they're due and the uplink is idle.

use std::time::{Duration, Instant};

use laravel::http::client::reqwest;
use laravel::model::create;
use laravel::time::{Timestamp, ToSpan};

use super::router::Router;
use crate::config::internet::Internet;
use crate::models::{WanCheck, WanSpeedTest};

const DOWN_BYTES: usize = 25_000_000;
const UP_BYTES: usize = 8_000_000;
const LATENCY_SAMPLES: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    Auto,
    Manual,
}

impl Trigger {
    fn as_str(self) -> &'static str {
        match self {
            Trigger::Auto => "auto",
            Trigger::Manual => "manual",
        }
    }
}

/// Why an automatic test didn't run.
#[derive(Debug, Clone, PartialEq)]
pub enum Skipped {
    Disabled,
    NotDue,
    NoUplink,
    Busy(f64),
}

impl Skipped {
    pub fn message(&self) -> String {
        match self {
            Skipped::Disabled => "Speed tests are off.".to_owned(),
            Skipped::NotDue => "The last test was recent.".to_owned(),
            Skipped::NoUplink => "No uplink is active.".to_owned(),
            Skipped::Busy(mbps) => format!("The uplink is busy: {mbps:.1} Mb/s in use."),
        }
    }
}

/// Median latency and jitter (the mean gap between consecutive sorted samples), dropping the
/// first sample, which pays for the connection.
pub fn latency(samples: &[f64]) -> (f64, f64) {
    let mut rest: Vec<f64> = samples.iter().skip(1).copied().collect();
    if rest.is_empty() {
        return (0.0, 0.0);
    }
    rest.sort_by(f64::total_cmp);
    let median = rest[rest.len() / 2];
    let gaps: Vec<f64> = rest.windows(2).map(|pair| (pair[1] - pair[0]).abs()).collect();
    let jitter = if gaps.is_empty() {
        0.0
    } else {
        gaps.iter().sum::<f64>() / gaps.len() as f64
    };
    ((median * 10.0).round() / 10.0, (jitter * 10.0).round() / 10.0)
}

pub fn mbps(bytes: usize, seconds: f64) -> f64 {
    let seconds = seconds.max(0.001);
    ((bytes as f64 * 8.0 / seconds / 1e6) * 100.0).round() / 100.0
}

struct Measured {
    ping: f64,
    jitter: f64,
    down: f64,
    up: f64,
    bytes_down: usize,
}

async fn measure(base: &str) -> Result<Measured, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|_| "Couldn't start the speed test.".to_owned())?;
    let fail = |_| "The speed test server didn't answer.".to_owned();
    let mut samples = Vec::with_capacity(LATENCY_SAMPLES);
    for _ in 0..LATENCY_SAMPLES {
        let started = Instant::now();
        let response = client
            .get(format!("{base}/__down?bytes=0"))
            .send()
            .await
            .map_err(fail)?;
        samples.push(started.elapsed().as_secs_f64() * 1000.0);
        let _ = response.bytes().await;
    }
    let (ping, jitter) = latency(&samples);

    // Time the transfer only: from the first byte to the last.
    let response = client
        .get(format!("{base}/__down?bytes={DOWN_BYTES}"))
        .send()
        .await
        .map_err(fail)?
        .error_for_status()
        .map_err(fail)?;
    let started = Instant::now();
    let body = response.bytes().await.map_err(fail)?;
    let down = mbps(body.len(), started.elapsed().as_secs_f64());

    let started = Instant::now();
    client
        .post(format!("{base}/__up"))
        .header("content-type", "application/octet-stream")
        .body(vec![b'0'; UP_BYTES])
        .send()
        .await
        .map_err(fail)?
        .error_for_status()
        .map_err(fail)?;
    // The round trip that carried the body includes one latency to subtract.
    let up = mbps(UP_BYTES, started.elapsed().as_secs_f64() - ping / 1000.0);
    Ok(Measured {
        ping,
        jitter,
        down,
        up,
        bytes_down: body.len(),
    })
}

/// The active uplink's name and interface: from the router, else from the last minute's checks.
async fn active(router: &Router) -> laravel::Result<Option<(String, Option<String>)>> {
    if let Ok(routes) = router.routes().await {
        return Ok(routes
            .into_iter()
            .find(|route| route.active)
            .map(|route| (route.name, route.interface)));
    }
    let since = Timestamp::now() - 5.minutes();
    Ok(WanCheck::query()
        .filter(WanCheck::active.eq(true))
        .filter(WanCheck::checked_at.ge(since))
        .order_by(WanCheck::id.desc())
        .first()
        .await?
        .map(|check| (check.link, check.interface)))
}

/// Runs a test now, or when due for an automatic one. A failure is stored with its error.
pub async fn maybe_run(
    router: &Router,
    config: &Internet,
    trigger: Trigger,
) -> laravel::Result<Result<WanSpeedTest, Skipped>> {
    let auto = trigger == Trigger::Auto;
    if auto && !config.speed_test {
        return Ok(Err(Skipped::Disabled));
    }
    if auto {
        // Failed attempts count too, so a dead speed server isn't asked every half hour.
        let last = WanSpeedTest::query()
            .filter(WanSpeedTest::trigger.eq("auto"))
            .order_by(WanSpeedTest::tested_at.desc())
            .first()
            .await?;
        let due_minutes = 60 * config.speed_test_every_hours.max(1) - 5;
        if last.is_some_and(|last| Timestamp::now().as_second() - last.tested_at.as_second() < due_minutes * 60) {
            return Ok(Err(Skipped::NotDue));
        }
    }
    let Some((link, interface)) = active(router).await? else {
        return Ok(Err(Skipped::NoUplink));
    };
    let load = match &interface {
        Some(interface) => router.traffic(interface).await.ok(),
        None => None,
    };
    if auto
        && let Some((rx, tx)) = load
        && (rx > 1000 * config.idle_down_kbps || tx > 1000 * config.idle_up_kbps)
    {
        return Ok(Err(Skipped::Busy(rx as f64 / 1e6)));
    }
    let base = config.speed_test_url.trim_end_matches('/').to_owned();
    let server = url::Url::parse(&base)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned));
    let load_kbps = load.map(|(rx, tx)| ((rx + tx) / 1000) as i32);
    let now = Timestamp::now();
    let test = match measure(&base).await {
        Ok(result) => {
            create!(WanSpeedTest {
                link: Some(link),
                tested_at: now,
                trigger: trigger.as_str().to_owned(),
                down_mbps: Some(result.down),
                up_mbps: Some(result.up),
                ping_ms: Some(result.ping),
                jitter_ms: Some(result.jitter),
                bytes_down: result.bytes_down as i64,
                bytes_up: UP_BYTES as i64,
                load_kbps: load_kbps,
                server: server,
            })
            .await?
        }
        Err(error) => {
            create!(WanSpeedTest {
                link: Some(link),
                tested_at: now,
                trigger: trigger.as_str().to_owned(),
                bytes_down: 0,
                bytes_up: 0,
                load_kbps: load_kbps,
                server: server,
                error: Some(error),
            })
            .await?
        }
    };
    Ok(Ok(test))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latency_drops_the_warm_up_and_takes_the_median() {
        let (ping, jitter) = latency(&[90.0, 12.0, 10.0, 14.0, 11.0, 13.0]);
        assert_eq!(ping, 12.0);
        assert_eq!(jitter, 1.0);
        assert_eq!(latency(&[5.0]), (0.0, 0.0));
    }

    #[test]
    fn megabits_from_bytes_and_seconds() {
        assert_eq!(mbps(25_000_000, 2.0), 100.0);
        assert_eq!(mbps(1_000_000, 0.0), 8000.0);
    }
}
