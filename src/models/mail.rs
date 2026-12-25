use laravel::crypt::Encrypted;
use laravel::db::Json;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// How an inbox is reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum MailProvider {
    /// Gmail with an app password, at imap.gmail.com:993.
    Gmail,
    /// Any other IMAP server.
    Imap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum MailEncryption {
    /// TLS from the first byte, usually port 993.
    Ssl,
    /// Plain first, then upgraded with STARTTLS, usually port 143.
    Starttls,
    None,
}

#[model]
pub struct MailAccount {
    pub id: u64,
    pub email: String,
    pub provider: MailProvider,
    pub imap_host: String,
    pub imap_port: i32,
    pub imap_encryption: MailEncryption,
    pub validate_cert: bool,
    #[serde(skip)]
    pub app_password: Encrypted<String>,
    pub enabled: bool,
    pub poll_seconds: i32,
    pub uid_validity: Option<i64>,
    pub last_uid: Option<i64>,
    pub last_checked_at: Option<Timestamp>,
    pub last_error: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Where a mail goes: to the owner now, into the next digest, or nowhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Now,
    Digest,
    Ignore,
}

/// Who decided the verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum VerdictSource {
    Rule,
    Model,
    Fallback,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
    /// Waiting for an alert or the next digest.
    Pending,
    /// Alerted on its own.
    Sent,
    /// Listed in a digest.
    Digested,
    /// Not worth a notification.
    Skipped,
}

/// One thing the owner did with a mail.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailAction {
    pub action: String,
    pub at: Timestamp,
}

#[model]
pub struct MailMessage {
    pub id: u64,
    pub mail_account_id: u64,
    pub uid: i64,
    pub message_id: String,
    pub from_email: Option<String>,
    pub from_name: Option<String>,
    pub subject: Option<String>,
    pub received_at: Timestamp,
    pub body_excerpt: Option<String>,
    pub bulk: bool,
    pub person_id: Option<u64>,
    pub rule: Option<String>,
    pub verdict: Option<Verdict>,
    pub verdict_source: Option<VerdictSource>,
    pub confidence: Option<f64>,
    pub summary: Option<String>,
    pub delivery: Delivery,
    pub delivered_at: Option<Timestamp>,
    pub expense_id: Option<u64>,
    pub task_id: Option<u64>,
    pub actions: Option<Json<Vec<MailAction>>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl MailMessage {
    pub fn action_list(&self) -> Vec<MailAction> {
        self.actions.as_ref().map(|list| list.0.clone()).unwrap_or_default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RuleKind {
    /// Never surface mail from this sender.
    Mute,
    /// Never ignore mail from this sender.
    Vip,
}

#[model]
pub struct MailRule {
    pub id: u64,
    pub kind: RuleKind,
    /// A sender address or an `@domain`, lowercased.
    pub pattern: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
