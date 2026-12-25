use laravel::db::Json;
use laravel::model::model;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, Time};

#[model(table = "expense_categories")]
pub struct ExpenseCategory {
    pub id: u64,
    pub name: String,
    pub icon: Option<String>,
    pub monthly_budget_minor: Option<i64>,
    pub keywords: Option<Json<Vec<String>>>,
    pub sort: i32,
    pub archived_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "payment_sources")]
pub struct PaymentSource {
    pub id: u64,
    pub issuer: String,
    pub mask: String,
    pub label: Option<String>,
    pub kind: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "merchant_rules")]
pub struct MerchantRule {
    pub id: u64,
    pub match_key: String,
    pub category_id: Option<u64>,
    pub tags: Option<Json<Vec<String>>>,
    pub fuel: Option<bool>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Expense {
    pub id: u64,
    pub status: String,
    pub discard_reason: Option<String>,
    pub kind: String,
    pub origin: String,
    pub channel: String,
    pub spent_on: Date,
    pub spent_time: Option<Time>,
    pub merchant: Option<String>,
    pub merchant_raw: Option<String>,
    pub amount_minor: i64,
    pub currency: String,
    pub amount_bdt_minor: Option<i64>,
    pub fee_bdt_minor: i64,
    pub fx_rate: Option<String>,
    pub fx_source: String,
    pub category_id: Option<u64>,
    pub category_suggestions: Option<Json<Vec<u64>>>,
    pub tags: Option<Json<Vec<String>>>,
    pub payment_source_id: Option<u64>,
    pub note_id: Option<u64>,
    pub note: Option<String>,
    pub source_text: Option<String>,
    pub batch_key: Option<String>,
    pub parser: Option<String>,
    pub trx_id: Option<String>,
    pub dedupe_hash: Option<String>,
    pub possible_duplicate_of: Option<u64>,
    pub merged_into_id: Option<u64>,
    pub vehicle_id: Option<u64>,
    pub logged_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "budget_alerts")]
pub struct BudgetAlert {
    pub id: u64,
    pub category_id: u64,
    pub month: String,
    pub threshold: i16,
    pub sent_at: Timestamp,
    pub channel: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl PaymentSource {
    /// The label, else the issuer and mask.
    pub fn display(&self) -> String {
        match self.label.as_deref().map(str::trim).filter(|label| !label.is_empty()) {
            Some(label) => label.to_owned(),
            None => format!("{} {}", self.issuer, self.mask).trim().to_owned(),
        }
    }
}

impl Expense {
    /// What the expense adds to totals, in BDT minor units, or None while no rate is known.
    pub fn total_bdt(&self) -> Option<i64> {
        self.amount_bdt_minor.map(|amount| amount + self.fee_bdt_minor)
    }

    pub fn tag_list(&self) -> Vec<String> {
        self.tags.as_ref().map(|tags| tags.0.clone()).unwrap_or_default()
    }
}
