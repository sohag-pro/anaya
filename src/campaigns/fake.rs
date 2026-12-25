//! A scripted engineer lane for tests: queue outcomes, then read back the jobs it got.

use std::collections::VecDeque;
use std::sync::Mutex;

use async_trait::async_trait;

use crate::models::{LaneResult, TestMode, Tests};

use super::engine::{Lane, LaneJob, LaneOutcome};

#[derive(Default)]
pub struct FakeLane {
    outcomes: Mutex<VecDeque<LaneOutcome>>,
    jobs: Mutex<Vec<LaneJob>>,
}

impl FakeLane {
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues the next run's outcome. With none queued, a run succeeds inside its scope.
    pub fn then(&self, outcome: LaneOutcome) -> &Self {
        self.outcomes.lock().unwrap().push_back(outcome);
        self
    }

    pub fn jobs(&self) -> Vec<LaneJob> {
        self.jobs.lock().unwrap().clone()
    }
}

/// A run that changed one file in the task's scope and passed the full suite.
pub fn done(job: &LaneJob) -> LaneOutcome {
    let base = job
        .scope
        .first()
        .map(|entry| entry.trim_end_matches('/').to_owned())
        .unwrap_or_else(|| "src".into());
    LaneOutcome::Done {
        head_sha: format!("{:0>40}", format!("{}{}", job.number, job.attempt)),
        result: LaneResult {
            files: vec![format!("{base}/change_{}.rs", job.number)],
            tests: Tests {
                mode: TestMode::Full,
                ..Tests::default()
            },
            summary: format!("Did {}.", job.title),
        },
        cost_usd: 0.5,
    }
}

#[async_trait]
impl Lane for FakeLane {
    async fn work(&self, job: &LaneJob) -> LaneOutcome {
        self.jobs.lock().unwrap().push(job.clone());
        let next = self.outcomes.lock().unwrap().pop_front();
        next.unwrap_or_else(|| done(job))
    }
}
