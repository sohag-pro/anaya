//! What the runner looks like now, for the Settings screen. Web requests never SSH: they read the
//! snapshot a queued [`ProbeRunner`](super::jobs::ProbeRunner) job saves, and queue a new probe
//! when it is older than [`FRESH_SECONDS`].

use laravel::cache;
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};

use super::engine::{Disk, Health};
use super::orphans::Reason;
use super::{engine, reaper};

pub const KEY: &str = "runner:telemetry";
/// A snapshot younger than this is shown without a new probe.
pub const FRESH_SECONDS: i64 = 20;

/// One container on the runner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContainerRow {
    pub id: String,
    pub name: String,
    pub image: String,
    pub status: String,
    /// healthy, unhealthy, starting, or None without a healthcheck.
    pub health: Option<String>,
    pub project: Option<String>,
    pub service: Option<String>,
    pub cpu: Option<f64>,
    pub mem: Option<u64>,
    /// The environment that owns it, when one does.
    pub environment_id: Option<u64>,
    pub orphan: Option<Reason>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub at: Timestamp,
    pub health: Health,
    pub disk: Option<Disk>,
    pub containers: Vec<ContainerRow>,
    /// Why the containers couldn't be read, when the host answered the health check.
    pub error: Option<String>,
}

impl Snapshot {
    pub fn fresh(&self, now: Timestamp) -> bool {
        now.as_second() - self.at.as_second() < FRESH_SECONDS
    }
}

pub async fn snapshot() -> laravel::Result<Option<Snapshot>> {
    Ok(cache::get::<Snapshot>(KEY).await.unwrap_or(None))
}

/// Asks the runner and saves the answer. Never fails on the runner's account.
pub async fn probe() -> laravel::Result<Snapshot> {
    let engine = engine().await?;
    let health = engine.health().await;
    let mut snapshot = Snapshot {
        at: laravel::now().timestamp(),
        health,
        disk: None,
        containers: Vec::new(),
        error: None,
    };
    if snapshot.health.reachable {
        snapshot.disk = engine.disk_usage().await.ok();
        match engine.list().await {
            Ok(containers) => {
                let stats = engine.stats().await.unwrap_or_default();
                let orphans = reaper::find_orphans(&containers).await?;
                let environments = reaper::environments_by_project().await?;
                snapshot.containers = containers
                    .iter()
                    .map(|container| {
                        let stat = stats.get(&container.id);
                        ContainerRow {
                            id: container.id.clone(),
                            name: container.name.clone(),
                            image: container.image.clone(),
                            status: container.status.clone(),
                            health: container.health().map(str::to_owned),
                            project: container.project().map(str::to_owned),
                            service: container.service().map(str::to_owned),
                            cpu: stat.map(|stat| stat.cpu),
                            mem: stat.map(|stat| stat.mem),
                            environment_id: container
                                .project()
                                .and_then(|project| environments.get(project))
                                .map(|env| env.id),
                            orphan: orphans
                                .iter()
                                .find(|orphan| orphan.container.id == container.id)
                                .map(|orphan| orphan.reason),
                        }
                    })
                    .collect();
            }
            Err(error) => snapshot.error = Some(error.to_string()),
        }
    }
    cache::put(KEY, &snapshot, 1.days()).await?;
    crate::live::touch(&["runner"]).await;
    Ok(snapshot)
}
