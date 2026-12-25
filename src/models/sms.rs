use laravel::crypt::Encrypted;
use laravel::db::Json;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// Where an SMS went. `Pending` until the routing job has read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SmsClass {
    Pending,
    Expense,
    Otp,
    Important,
    Ignored,
}

impl SmsClass {
    pub const ALL: [SmsClass; 5] = [
        SmsClass::Pending,
        SmsClass::Expense,
        SmsClass::Otp,
        SmsClass::Important,
        SmsClass::Ignored,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            SmsClass::Pending => "pending",
            SmsClass::Expense => "expense",
            SmsClass::Otp => "otp",
            SmsClass::Important => "important",
            SmsClass::Ignored => "ignored",
        }
    }

    pub fn parse(value: &str) -> Option<SmsClass> {
        SmsClass::ALL.into_iter().find(|class| class.as_str() == value)
    }
}

/// What routing did with an SMS. Each field belongs to one route.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmsOutcome {
    /// The expenses a bank SMS created or matched.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub expense_ids: Vec<u64>,
    /// The SMS looked like a bank message but no template could read it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub recognized_unparsed: bool,
    /// Whether the code's web push was sent. Saved before any later leg, so a retry never pushes
    /// twice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web_push_sent: Option<bool>,
    /// How the code was delivered: `push`, `no_browsers` or `disabled`. Set means done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub otp_delivery: Option<String>,
    /// The note an important SMS was filed as.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note_id: Option<u64>,
}

#[model(table = "sms_messages")]
pub struct SmsMessage {
    pub id: u64,
    pub sender: Option<String>,
    #[serde(skip)]
    pub body: Encrypted<String>,
    pub sim: Option<String>,
    pub sent_at: Option<Timestamp>,
    pub received_at: Option<Timestamp>,
    pub dedup_hash: String,
    pub classification: SmsClass,
    pub outcome: Option<Json<SmsOutcome>>,
    pub battery: Option<i32>,
    pub power: Option<String>,
    pub network: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl SmsMessage {
    pub fn routing(&self) -> SmsOutcome {
        self.outcome
            .as_ref()
            .map(|outcome| outcome.0.clone())
            .unwrap_or_default()
    }
}
