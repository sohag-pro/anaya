//! Ops: a log of every queued job the worker ran, the jobs that failed for good, and a way to
//! run them again. The `sync` connection sends no queue events, so tests and synchronous work
//! leave no rows.

use laravel::db;
use laravel::event::{Event, listener};
use laravel::process::Process;
use laravel::queue::events::{JobFailed, JobOutcome, JobProcessed};
use laravel::time::{Timestamp, ToSpan};

/// Days a finished job stays in the log.
pub const KEEP_DAYS: i64 = 30;
/// Days a failure stays in the log.
pub const KEEP_FAILED_DAYS: i64 = 90;
const ERROR_CHARS: usize = 2_000;

pub fn outcome_key(outcome: JobOutcome) -> &'static str {
    match outcome {
        JobOutcome::Succeeded => "succeeded",
        JobOutcome::Released => "released",
        JobOutcome::Deleted => "deleted",
        JobOutcome::Debounced => "debounced",
        JobOutcome::MissingModels => "missing_models",
        JobOutcome::Retrying => "retrying",
        JobOutcome::Failed => "failed",
        _ => "other",
    }
}

/// The job's short name: `app::notes::ingest::IngestNote` reads as `IngestNote`.
pub fn short_name(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

fn clip(text: &str) -> String {
    text.chars().take(ERROR_CHARS).collect()
}

/// One attempt of a queued job.
pub struct Attempt<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub queue: &'a str,
    pub connection: &'a str,
    pub status: &'a str,
    pub attempts: u32,
    pub duration_ms: i64,
    pub error: Option<String>,
}

/// Records one attempt. Never fails the queue.
pub async fn record(attempt: Attempt<'_>) {
    let Attempt {
        id,
        name,
        queue,
        connection,
        status,
        attempts,
        duration_ms,
        error,
    } = attempt;
    let attempts = attempts as i32;
    let result = db::query!(
        "INSERT INTO job_events (job_id, name, queue, connection, status, attempts, duration_ms, error, created_at, updated_at)
         VALUES ({id}, {name}, {queue}, {connection}, {status}, {attempts}, {duration_ms}, {error}, now(), now())
         ON CONFLICT (job_id) DO UPDATE SET status = EXCLUDED.status, attempts = EXCLUDED.attempts,
           duration_ms = job_events.duration_ms + EXCLUDED.duration_ms,
           error = coalesce(EXCLUDED.error, job_events.error), updated_at = now()"
    )
    .insert()
    .await;
    if let Err(error) = result {
        tracing::warn!(%error, "couldn't record a job event");
    }
    crate::live::touch(&["ops"]).await;
}

#[listener]
pub async fn log_job(event: Event<JobProcessed>) {
    let job = &event.job;
    // Live signals run after every write; logging them would bury the real work and loop.
    if short_name(&job.name) == crate::live::FLUSH_JOB {
        return;
    }
    let id = job.id.to_string();
    record(Attempt {
        id: &id,
        name: &job.name,
        queue: &job.queue,
        connection: &job.connection,
        status: outcome_key(event.outcome),
        attempts: job.attempt,
        duration_ms: event.duration.as_millis() as i64,
        error: event.error.as_ref().map(|error| clip(&error.to_string())),
    })
    .await;
}

#[listener]
pub async fn tell_about_failure(event: Event<JobFailed>) {
    let job = &event.job;
    if !crate::settings::get_bool("ops.notify_failed").await.unwrap_or(true) {
        return;
    }
    let Ok(Some(owner)) = crate::internet::alerts::owner().await else {
        return;
    };
    let body: String = event.error.to_string().chars().take(160).collect();
    let notification =
        crate::push::Notification::new(format!("{} failed", short_name(&job.name)), body, "/settings/activity")
            .tag("job", job.id);
    crate::push::notify(owner.id, &notification).await;
}

/// Deletes old rows: finished jobs after 30 days, failures after 90.
pub async fn prune() -> laravel::Result<()> {
    let now = Timestamp::now();
    let done = now - (KEEP_DAYS * 24).hours();
    let failed = now - (KEEP_FAILED_DAYS * 24).hours();
    db::query!("DELETE FROM job_events WHERE status <> 'failed' AND updated_at < {done}")
        .statement()
        .await?;
    db::query!("DELETE FROM job_events WHERE status = 'failed' AND updated_at < {failed}")
        .statement()
        .await?;
    Ok(())
}

/// Puts a failed job back on its queue with the framework's own `queue:retry`.
pub async fn retry(id: &str) -> laravel::Result<Result<(), String>> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Ok(Err("That isn't a job id.".into()));
    }
    let exe = std::env::current_exe()?;
    let result = Process::new([exe.to_string_lossy().into_owned(), "queue:retry".into(), id.to_owned()])
        .timeout(30.seconds())
        .run()
        .await?;
    if result.successful() {
        Ok(Ok(()))
    } else {
        Ok(Err("The job couldn't be put back on its queue.".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_read_short() {
        assert_eq!(short_name("app::notes::ingest::IngestNote"), "IngestNote");
        assert_eq!(short_name("notes.ingest"), "notes.ingest");
    }
}
