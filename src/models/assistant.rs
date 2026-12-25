use laravel::db::Json;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[model(table = "assistant_sessions")]
pub struct AssistantSession {
    pub id: u64,
    pub user_id: u64,
    pub title: Option<String>,
    pub summary: Option<String>,
    pub last_message_at: Option<Timestamp>,
    pub archived_at: Option<Timestamp>,
    pub hidden_at: Option<Timestamp>,
    pub message_count: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AssistantRole {
    Owner,
    Assistant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AssistantStatus {
    Pending,
    Done,
    Failed,
}

#[model(table = "assistant_messages")]
pub struct AssistantMessage {
    pub id: u64,
    pub session_id: u64,
    pub role: AssistantRole,
    pub body: String,
    pub status: AssistantStatus,
    /// chat, notes, mixed, general, brief, plan, capture, coach or error.
    pub mode: String,
    /// The records the reply cites, as `{kind, id, title}`.
    pub sources: Option<Json<Value>>,
    /// A card's state: a capture proposal, a day plan and what applying it changed.
    pub payload: Option<Json<Value>>,
    /// web or whatsapp.
    pub channel: String,
    pub wamid: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl AssistantMessage {
    pub fn payload_value(&self) -> Value {
        self.payload
            .as_ref()
            .map(|payload| payload.0.clone())
            .unwrap_or(Value::Null)
    }

    pub fn sources_value(&self) -> Value {
        self.sources
            .as_ref()
            .map(|sources| sources.0.clone())
            .unwrap_or_else(|| Value::Array(Vec::new()))
    }
}

#[model(table = "assistant_briefs")]
pub struct AssistantBrief {
    pub id: u64,
    pub user_id: u64,
    /// morning or evening.
    pub kind: String,
    pub day: Date,
    pub body: String,
    pub data: Option<Json<Value>>,
    pub message_id: Option<i64>,
    pub delivered_at: Option<Timestamp>,
    pub seen_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
