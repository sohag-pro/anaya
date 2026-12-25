//! Live updates. A write touches one or more topics; each touched topic broadcasts an empty
//! `changed` signal on the private channel of the same name, and pages listening on it reload.
//! Signals carry no data, so a missed one costs only freshness. Touches are debounced per topic.

use laravel::broadcast;
use laravel::event::{Event, listener};
use laravel::model::{Created, Deleted, Updated};
use laravel::queue::{Queueable, job};
use serde_json::json;

use crate::config::live::Live;
use crate::models::{
    AssistantMessage, AssistantSession, BackupRun, Campaign, CampaignCard, CampaignEvent, CampaignFeedback,
    CampaignTask, ContactEvent, DeadlineEvent, Expense, GridOutage, GridState, MailMessage, NetworkDevice, Note,
    NotePacket, Person, PromptVersion, RepoLesson, Repository, Review, ReviewFinding, ReviewRun, RunnerEnvironment,
    RunnerRun, SecurityAlert, ServerSnapshot, SmsMessage, Specialist, Task, UptimeMonitor, VehicleDocument,
    VehicleService, WanOutage, WanSpeedTest, WatcherRun, WhatsAppMessage,
};

/// Every topic a page may listen on. Channel authorisation refuses anything else.
pub const TOPICS: &[&str] = &[
    "badges",
    "tasks",
    "calendar",
    "notes",
    "people",
    "money",
    "sms",
    "mail",
    "power",
    "internet",
    "car",
    "server",
    "services",
    "backups",
    "ops",
    "whatsapp",
    "tick",
    "repositories",
    "security",
    "reviews",
    "assistant",
    "runner",
    "campaigns",
    "inbox",
];

/// The job name the ops log skips, or every flush would log a row.
pub const FLUSH_JOB: &str = "FlushLive";

pub fn enabled() -> bool {
    laravel::config().section::<Live>().enabled
}

/// Marks `topics` changed. Never fails the caller: a broken queue only costs freshness.
pub async fn touch(topics: &[&str]) {
    if !enabled() {
        return;
    }
    for topic in topics.iter().chain(std::iter::once(&"badges")) {
        if let Err(error) = (FlushLive {
            topic: (*topic).to_owned(),
        })
        .dispatch()
        .await
        {
            tracing::warn!(%error, topic, "live signal could not be queued");
            return;
        }
    }
}

/// Broadcasts one topic's signal, after the debounce window so a burst of writes sends one.
#[derive(Queueable)]
pub struct FlushLive {
    pub topic: String,
}

#[job(tries = 1, debounce_for = 1.seconds(), max_wait = 3.seconds())]
impl FlushLive {
    fn debounce_id(&self) -> String {
        self.topic.clone()
    }

    async fn handle(self) -> laravel::Result<()> {
        broadcast::private(self.topic.clone())
            .send_now("changed", json!({}))
            .await?;
        Ok(())
    }
}

/// The minute tick, so pages whose text depends on the clock stay fresh.
pub async fn tick() -> laravel::Result<()> {
    touch(&["tick"]).await;
    Ok(())
}

/// One listener per model event, mapped to the topics that show the model.
macro_rules! signals {
    ($($name:ident: $model:ident => [$($topic:literal),+]),+ $(,)?) => {
        $(
            mod $name {
                use super::*;

                #[listener]
                pub async fn created(_event: Event<Created<$model>>) {
                    touch(&[$($topic),+]).await;
                }

                #[listener]
                pub async fn updated(_event: Event<Updated<$model>>) {
                    touch(&[$($topic),+]).await;
                }

                #[listener]
                pub async fn deleted(_event: Event<Deleted<$model>>) {
                    touch(&[$($topic),+]).await;
                }
            }
        )+
    };
}

signals! {
    task: Task => ["tasks", "calendar"],
    deadline_event: DeadlineEvent => ["tasks", "calendar"],
    note: Note => ["notes"],
    note_packet: NotePacket => ["notes"],
    person: Person => ["people"],
    contact_event: ContactEvent => ["people"],
    expense: Expense => ["money"],
    sms_message: SmsMessage => ["sms"],
    mail_message: MailMessage => ["mail"],
    grid_state: GridState => ["power"],
    grid_outage: GridOutage => ["power"],
    network_device: NetworkDevice => ["internet"],
    wan_outage: WanOutage => ["internet"],
    wan_speed_test: WanSpeedTest => ["internet"],
    vehicle_document: VehicleDocument => ["car"],
    vehicle_service: VehicleService => ["car"],
    server_snapshot: ServerSnapshot => ["server"],
    uptime_monitor: UptimeMonitor => ["services"],
    backup_run: BackupRun => ["backups"],
    repository: Repository => ["repositories", "security"],
    repo_lesson: RepoLesson => ["repositories"],
    whatsapp_message: WhatsAppMessage => ["whatsapp"],
    security_alert: SecurityAlert => ["security"],
    review: Review => ["reviews", "inbox"],
    review_run: ReviewRun => ["reviews"],
    review_finding: ReviewFinding => ["reviews"],
    specialist: Specialist => ["reviews"],
    prompt_version: PromptVersion => ["reviews"],
    assistant_session: AssistantSession => ["assistant"],
    assistant_message: AssistantMessage => ["assistant"],
    watcher_run: WatcherRun => ["reviews"],
    runner_environment: RunnerEnvironment => ["runner", "repositories"],
    runner_run: RunnerRun => ["runner", "repositories"],
    campaign: Campaign => ["campaigns", "inbox"],
    campaign_task: CampaignTask => ["campaigns"],
    campaign_card: CampaignCard => ["campaigns", "inbox"],
    campaign_event: CampaignEvent => ["campaigns"],
    campaign_feedback: CampaignFeedback => ["campaigns"],
}
