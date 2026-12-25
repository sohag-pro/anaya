//! The Runner's queued work. Builds, repairs and actions guard themselves with the environment's
//! build lock rather than job uniqueness, so a repair can queue the next build of the same
//! environment from inside its own job.

use laravel::queue::{Queueable, job};

use super::environments::{self, Action, Failure};
use super::{reaper, repair, telemetry};

/// Builds a queued environment.
#[derive(Queueable)]
pub struct ProvisionEnvironment {
    pub environment_id: u64,
}

#[job(tries = 1, timeout = 45.minutes())]
impl ProvisionEnvironment {
    async fn handle(self) -> laravel::Result<()> {
        environments::provision(self.environment_id).await
    }
}

/// Stops, restarts or destroys an environment.
#[derive(Queueable)]
pub struct EnvironmentAction {
    pub environment_id: u64,
    pub action: Action,
}

#[job(tries = 1, timeout = 20.minutes())]
impl EnvironmentAction {
    async fn handle(self) -> laravel::Result<()> {
        if let Err(why) = environments::act(self.environment_id, self.action).await? {
            tracing::warn!(environment = self.environment_id, ?self.action, %why, "runner action failed");
        }
        Ok(())
    }
}

/// One repair attempt on a failed build.
#[derive(Queueable)]
pub struct RepairEnvironment {
    pub environment_id: u64,
    pub failure: Failure,
}

#[job(tries = 1, timeout = 30.minutes())]
impl RepairEnvironment {
    async fn handle(self) -> laravel::Result<()> {
        repair::repair(self.environment_id, &self.failure).await
    }
}

/// The ten-minute reap.
#[derive(Queueable)]
pub struct ReapRunner;

#[job(unique_for = 30.minutes(), tries = 1, timeout = 25.minutes())]
impl ReapRunner {
    async fn handle(self) -> laravel::Result<()> {
        reaper::reap().await.map(|_| ())
    }
}

/// Refreshes the Settings screen's telemetry.
#[derive(Queueable)]
pub struct ProbeRunner;

#[job(unique_for = 2.minutes(), tries = 1, timeout = 2.minutes())]
impl ProbeRunner {
    async fn handle(self) -> laravel::Result<()> {
        telemetry::probe().await.map(|_| ())
    }
}

/// Removes one orphan the owner picked, after a fresh scan agrees.
#[derive(Queueable)]
pub struct RemoveOrphan {
    pub container_id: String,
}

#[job(unique_for = 5.minutes(), tries = 1, timeout = 5.minutes())]
impl RemoveOrphan {
    fn unique_id(&self) -> String {
        self.container_id.clone()
    }

    async fn handle(self) -> laravel::Result<()> {
        if let Err(why) = reaper::remove_orphan(&self.container_id).await? {
            tracing::warn!(container = %self.container_id, %why, "orphan not removed");
        }
        telemetry::probe().await.map(|_| ())
    }
}
