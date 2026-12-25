//! Money: the expense ledger. Expenses come from pasted bank SMS, receipts and typed spends and
//! wait as pending until the owner logs them. Amounts are integer minor units; totals count only
//! logged rows whose BDT amount is known.

pub mod fx;
pub mod stats;

use laravel::db::{self, Json};
use laravel::model::{create, update};
use laravel::time::Timestamp;
use laravel::time::civil::{Date, Time};
use laravel::time::tz::TimeZone;

use crate::models::{Expense, ExpenseCategory, MerchantRule, PaymentSource};
use crate::money::merchant::merchant_key;

pub const STATUSES: &[&str] = &["pending", "logged", "discarded"];
pub const KINDS: &[(&str, &str)] = &[
    ("purchase", "Purchase"),
    ("bill", "Bill"),
    ("withdrawal", "Withdrawal"),
    ("cash_spend", "Cash spend"),
];
pub const ORIGINS: &[(&str, &str)] = &[
    ("sms", "Bank SMS"),
    ("receipt", "Receipt"),
    ("text", "Typed"),
    ("manual", "Added here"),
    ("email", "Email"),
];
pub const DISCARD_REASONS: &[(&str, &str)] = &[
    ("not_expense", "Not an expense"),
    ("self_transfer", "Moved to my own account"),
    ("cash", "Cash withdrawal"),
    ("duplicate", "Duplicate"),
];
pub const SOURCE_KINDS: &[(&str, &str)] = &[
    ("card", "Card"),
    ("account", "Account"),
    ("wallet", "Wallet"),
    ("cash", "Cash"),
];
/// The most a single expense may be, in BDT: a typo guard, not a policy.
pub const MAX_MAJOR: i64 = 100_000_000;
pub const PAGE: u64 = 30;

/// The seeded categories and the words that place an expense in them.
const SEED: &[(&str, &str, &[&str])] = &[
    (
        "Food & Dining",
        "fork",
        &["restaurant", "cafe", "resort", "foodpanda", "lunch", "dinner", "tea"],
    ),
    (
        "Groceries",
        "basket",
        &["shwapno", "meena bazar", "agora", "unimart", "bazar"],
    ),
    (
        "Transport",
        "car",
        &["uber", "pathao", "rickshaw", "cng", "bus", "fuel"],
    ),
    (
        "Bills & Utilities",
        "bolt",
        &["breb", "palli bidyut", "desco", "dpdc", "wasa", "titas", "internet"],
    ),
    ("Health", "heart", &["pharma", "hospital", "clinic", "doctime", "lab"]),
    ("Shopping", "bag", &[]),
    (
        "Subscriptions",
        "repeat",
        &["netflix", "spotify", "openai", "chatgpt", "youtube", "icloud"],
    ),
    ("Family", "people", &[]),
    ("Rent", "home", &[]),
    ("Education", "book", &[]),
    ("Entertainment", "film", &[]),
    ("Travel", "plane", &[]),
    ("Other", "dots", &[]),
];

pub fn config() -> crate::config::money::Money {
    laravel::config().section::<crate::config::money::Money>().clone()
}

pub fn today(zone: &TimeZone) -> Date {
    Timestamp::now().to_zoned_datetime(zone.clone()).date()
}

/// Adds the seeded categories and the Cash source when they are missing. Safe to run again.
pub async fn seed() -> laravel::Result<()> {
    for (sort, (name, _icon, words)) in SEED.iter().enumerate() {
        let keywords: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
        let keywords = Json(keywords);
        let sort = sort as i32;
        let name: &str = name;
        db::query!(
            "INSERT INTO expense_categories (name, keywords, sort, created_at, updated_at)
             VALUES ({name}, {keywords}, {sort}, now(), now())
             ON CONFLICT (name) DO NOTHING"
        )
        .insert()
        .await?;
    }
    db::query!(
        "INSERT INTO payment_sources (issuer, mask, label, kind, created_at, updated_at)
         VALUES ('Cash', '', 'Cash', 'cash', now(), now())
         ON CONFLICT (issuer, mask) DO NOTHING"
    )
    .insert()
    .await?;
    Ok(())
}

/// Active categories in the owner's order, seeding them the first time.
pub async fn categories() -> laravel::Result<Vec<ExpenseCategory>> {
    let mut found = active_categories().await?;
    if found.is_empty() && ExpenseCategory::query().count().await? == 0 {
        seed().await?;
        found = active_categories().await?;
    }
    Ok(found)
}

async fn active_categories() -> laravel::Result<Vec<ExpenseCategory>> {
    ExpenseCategory::query()
        .filter(ExpenseCategory::archived_at.is_null())
        .order_by(ExpenseCategory::sort)
        .order_by(ExpenseCategory::id)
        .get()
        .await
}

pub async fn cash_source() -> laravel::Result<PaymentSource> {
    if let Some(cash) = PaymentSource::query()
        .filter(PaymentSource::kind.eq("cash"))
        .first()
        .await?
    {
        return Ok(cash);
    }
    seed().await?;
    PaymentSource::query()
        .filter(PaymentSource::kind.eq("cash"))
        .first()
        .await?
        .ok_or_else(|| laravel::Error::msg("the Cash source is missing"))
}

/// The source for an issuer and card or account mask, made the first time it is seen.
pub async fn source_for(issuer: &str, mask: &str, kind: &str) -> laravel::Result<PaymentSource> {
    let found = PaymentSource::query()
        .filter(PaymentSource::issuer.eq(issuer))
        .filter(PaymentSource::mask.eq(mask))
        .first()
        .await?;
    if let Some(found) = found {
        return Ok(found);
    }
    create!(PaymentSource {
        issuer: issuer.to_owned(),
        mask: mask.to_owned(),
        label: None::<String>,
        kind: kind.to_owned()
    })
    .await
}

pub fn clean_tags(tags: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tag in tags {
        let slug: String = tag
            .trim()
            .trim_start_matches('#')
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .split('-')
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        if !slug.is_empty() && slug.chars().count() <= 40 && !out.contains(&slug) {
            out.push(slug);
        }
        if out.len() == 12 {
            break;
        }
    }
    out
}

/// The category a merchant or text points to: the merchant rule first, then category keywords.
pub async fn guess_category(merchant: Option<&str>, text: Option<&str>) -> laravel::Result<Option<(u64, Vec<String>)>> {
    if let Some(merchant) = merchant.filter(|merchant| !merchant.trim().is_empty()) {
        let key = merchant_key(merchant);
        if !key.is_empty()
            && let Some(rule) = MerchantRule::query()
                .filter(MerchantRule::match_key.eq(key))
                .first()
                .await?
            && let Some(category) = rule.category_id
        {
            return Ok(Some((category, rule.tags.map(|tags| tags.0).unwrap_or_default())));
        }
    }
    let haystack = format!("{} {}", merchant.unwrap_or(""), text.unwrap_or("")).to_lowercase();
    if haystack.trim().is_empty() {
        return Ok(None);
    }
    for category in categories().await? {
        let words = category.keywords.map(|words| words.0).unwrap_or_default();
        if words.iter().any(|word| contains_word(&haystack, &word.to_lowercase())) {
            return Ok(Some((category.id, Vec::new())));
        }
    }
    Ok(None)
}

/// Whether `word` appears in `text` on word boundaries.
fn contains_word(text: &str, word: &str) -> bool {
    if word.is_empty() {
        return false;
    }
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

/// Remembers the category and tags for a merchant, so the next spend there is placed alone.
pub async fn remember(merchant: &str, category_id: u64, tags: &[String]) -> laravel::Result<()> {
    let key = merchant_key(merchant);
    if key.is_empty() {
        return Ok(());
    }
    let tags = Json(tags.to_vec());
    db::query!(
        "INSERT INTO merchant_rules (match_key, category_id, tags, created_at, updated_at)
         VALUES ({key}, {category_id}, {tags}, now(), now())
         ON CONFLICT (match_key) DO UPDATE SET category_id = EXCLUDED.category_id, tags = EXCLUDED.tags, updated_at = now()"
    )
    .insert()
    .await?;
    Ok(())
}

/// A new expense before it is saved.
#[derive(Debug, Clone)]
pub struct Draft {
    pub status: &'static str,
    pub kind: String,
    pub origin: &'static str,
    pub channel: &'static str,
    pub spent_on: Date,
    pub spent_time: Option<Time>,
    pub merchant: Option<String>,
    pub amount_minor: i64,
    pub currency: String,
    /// A BDT amount the source stated, which wins over a looked-up rate.
    pub amount_bdt_minor: Option<i64>,
    pub fee_bdt_minor: i64,
    pub category_id: Option<u64>,
    pub tags: Vec<String>,
    pub payment_source_id: Option<u64>,
    pub note_id: Option<u64>,
    pub note: Option<String>,
    pub source_text: Option<String>,
    pub batch_key: Option<String>,
    pub parser: Option<String>,
    pub trx_id: Option<String>,
    pub dedupe_hash: Option<String>,
}

impl Draft {
    pub fn manual(spent_on: Date, amount_minor: i64, currency: &str) -> Self {
        Self {
            status: "logged",
            kind: "purchase".into(),
            origin: "manual",
            channel: "web",
            spent_on,
            spent_time: None,
            merchant: None,
            amount_minor,
            currency: currency.to_uppercase(),
            amount_bdt_minor: None,
            fee_bdt_minor: 0,
            category_id: None,
            tags: Vec::new(),
            payment_source_id: None,
            note_id: None,
            note: None,
            source_text: None,
            batch_key: None,
            parser: Some("manual".into()),
            trx_id: None,
            dedupe_hash: None,
        }
    }
}

pub enum Saved {
    Created(Expense),
    /// The same transaction was seen before: the earlier expense, in any status.
    Duplicate(Expense),
}

async fn hard_duplicate(draft: &Draft) -> laravel::Result<Option<Expense>> {
    duplicate_of(draft.trx_id.as_deref(), draft.dedupe_hash.as_deref(), draft.note_id).await
}

async fn duplicate_of(trx: Option<&str>, hash: Option<&str>, note: Option<u64>) -> laravel::Result<Option<Expense>> {
    if let Some(trx) = trx
        && let Some(found) = Expense::query().filter(Expense::trx_id.eq(trx)).first().await?
    {
        return Ok(Some(found));
    }
    if let Some(hash) = hash
        && let Some(found) = Expense::query().filter(Expense::dedupe_hash.eq(hash)).first().await?
    {
        return Ok(Some(found));
    }
    if let Some(note) = note
        && let Some(found) = Expense::query().filter(Expense::note_id.eq(note)).first().await?
    {
        return Ok(Some(found));
    }
    Ok(None)
}

/// The BDT amount, the rate written as a decimal string and where the rate came from.
pub async fn convert(
    amount_minor: i64,
    currency: &str,
    stated: Option<i64>,
) -> (Option<i64>, Option<String>, &'static str) {
    if currency == "BDT" {
        return (Some(amount_minor), Some("1".into()), "native");
    }
    if let Some(stated) = stated {
        return (Some(stated), None, "sms");
    }
    match fx::rate(currency).await {
        Some(rate) => (
            crate::money::amount::to_bdt(amount_minor, currency, &rate),
            Some(rate),
            "rate",
        ),
        None => (None, None, "rate"),
    }
}

/// An earlier expense with the same BDT amount from a different source within a couple of days.
async fn soft_duplicate(
    amount_bdt: Option<i64>,
    spent_on: Date,
    origin: &str,
    except: u64,
) -> laravel::Result<Option<u64>> {
    let Some(amount) = amount_bdt else { return Ok(None) };
    let days = config().soft_dup_days;
    let rows = db::query!(
        "SELECT id FROM expenses
         WHERE amount_bdt_minor = {amount} AND origin <> {origin} AND status IN ('pending', 'logged')
           AND id <> {except} AND merged_into_id IS NULL
           AND spent_on BETWEEN ({spent_on}::date - make_interval(days => {days}::int)) AND ({spent_on}::date + make_interval(days => {days}::int))
         ORDER BY id DESC LIMIT 1"
    )
    .select()
    .await?;
    Ok(rows
        .first()
        .and_then(|row| row.try_get::<i64>("id").ok())
        .map(|id| id as u64))
}

/// Saves a draft: dedupes it, converts it to BDT, places it in a category and, when it is
/// logged, checks its budget.
pub async fn save(mut draft: Draft) -> laravel::Result<Saved> {
    if let Some(found) = hard_duplicate(&draft).await? {
        return Ok(Saved::Duplicate(found));
    }
    let mut suggested_tags = Vec::new();
    if draft.category_id.is_none()
        && draft.kind != "withdrawal"
        && let Some((category, tags)) = guess_category(draft.merchant.as_deref(), draft.note.as_deref()).await?
    {
        draft.category_id = Some(category);
        suggested_tags = tags;
    }
    let mut tags = draft.tags.clone();
    tags.extend(suggested_tags);
    let tags = clean_tags(&tags);
    // Bank SMS and alert mail come from a card or account, never from cash.
    if draft.payment_source_id.is_none() && !matches!(draft.origin, "sms" | "email") {
        draft.payment_source_id = Some(cash_source().await?.id);
    }
    let (amount_bdt, rate, fx_source) = convert(draft.amount_minor, &draft.currency, draft.amount_bdt_minor).await;
    let merchant_raw = draft.merchant.clone();
    let merchant = draft
        .merchant
        .as_deref()
        .map(tidy_merchant)
        .filter(|merchant| !merchant.is_empty());
    let logged = draft.status == "logged";
    let keys = (draft.trx_id.clone(), draft.dedupe_hash.clone(), draft.note_id);
    let created = create!(Expense {
        status: draft.status,
        kind: draft.kind,
        origin: draft.origin,
        channel: draft.channel,
        spent_on: draft.spent_on,
        spent_time: draft.spent_time,
        merchant: merchant,
        merchant_raw: merchant_raw,
        amount_minor: draft.amount_minor,
        currency: draft.currency,
        amount_bdt_minor: amount_bdt,
        fee_bdt_minor: draft.fee_bdt_minor,
        fx_rate: rate,
        fx_source: fx_source,
        category_id: draft.category_id,
        category_suggestions: None::<Json<Vec<u64>>>,
        tags: Some(Json(tags)),
        payment_source_id: draft.payment_source_id,
        note_id: draft.note_id,
        note: draft.note,
        source_text: draft.source_text,
        batch_key: draft.batch_key,
        parser: draft.parser,
        trx_id: draft.trx_id,
        dedupe_hash: draft.dedupe_hash,
        possible_duplicate_of: None::<u64>,
        merged_into_id: None::<u64>,
        vehicle_id: None::<u64>,
        logged_at: logged.then(Timestamp::now),
    })
    .await;
    let mut created = match created {
        Ok(created) => created,
        // A unique key raced another channel: the other row wins.
        Err(error) => match duplicate_of(keys.0.as_deref(), keys.1.as_deref(), keys.2).await {
            Ok(Some(found)) => return Ok(Saved::Duplicate(found)),
            _ => return Err(error),
        },
    };
    if let Some(earlier) =
        soft_duplicate(created.amount_bdt_minor, created.spent_on, &created.origin, created.id).await?
    {
        update!(created {
            possible_duplicate_of: Some(earlier)
        })
        .await?;
    }
    if logged {
        stats::watch(&created).await;
    }
    Ok(Saved::Created(created))
}

/// Collapses spaces and drops a trailing merchant id such as `-RM12345`.
pub fn tidy_merchant(raw: &str) -> String {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = match collapsed.rfind('-') {
        Some(at) if collapsed[at + 1..].chars().any(|c| c.is_ascii_digit()) && !collapsed[at + 1..].contains(' ') => {
            collapsed[..at].trim_end().to_owned()
        }
        _ => collapsed,
    };
    trimmed.chars().take(200).collect()
}

/// Logs a pending expense, optionally into a category, and checks its budget.
pub async fn log(mut expense: Expense, category_id: Option<u64>) -> laravel::Result<Expense> {
    let category = category_id.or(expense.category_id);
    update!(expense {
        status: "logged".to_owned(),
        category_id: category,
        discard_reason: None::<String>,
        logged_at: Some(Timestamp::now()),
    })
    .await?;
    stats::watch(&expense).await;
    Ok(expense)
}

pub async fn discard(mut expense: Expense, reason: &str) -> laravel::Result<Expense> {
    update!(expense {
        status: "discarded".to_owned(),
        discard_reason: Some(reason.to_owned())
    })
    .await?;
    Ok(expense)
}

/// Brings a discarded expense back as logged.
pub async fn restore(expense: Expense) -> laravel::Result<Expense> {
    let mut expense = expense;
    update!(expense {
        merged_into_id: None::<u64>
    })
    .await?;
    log(expense, None).await
}

/// Folds `newer` into `older`: the older row keeps the newer one's ids and fills its gaps, and the
/// newer row is discarded as a duplicate.
pub async fn merge(mut newer: Expense, mut older: Expense) -> laravel::Result<Expense> {
    let trx = newer.trx_id.take();
    let hash = newer.dedupe_hash.take();
    let note_id = newer.note_id.take();
    update!(newer {
        trx_id: None::<String>,
        dedupe_hash: None::<String>,
        note_id: None::<u64>,
        status: "discarded".to_owned(),
        discard_reason: Some("duplicate".to_owned()),
        merged_into_id: Some(older.id),
        possible_duplicate_of: None::<u64>,
    })
    .await?;
    update!(older {
        trx_id: older.trx_id.clone().or(trx),
        dedupe_hash: older.dedupe_hash.clone().or(hash),
        note_id: older.note_id.or(note_id),
        payment_source_id: older.payment_source_id.or(newer.payment_source_id),
        source_text: older.source_text.clone().or(newer.source_text.clone()),
        note: older.note.clone().or(newer.note.clone()),
        spent_time: older.spent_time.or(newer.spent_time),
    })
    .await?;
    Ok(older)
}

/// Keeps two look-alike expenses apart.
pub async fn separate(mut expense: Expense) -> laravel::Result<Expense> {
    update!(expense {
        possible_duplicate_of: None::<u64>
    })
    .await?;
    Ok(expense)
}

/// How many expenses wait to be logged.
pub async fn badge() -> laravel::Result<u64> {
    Expense::query().filter(Expense::status.eq("pending")).count().await
}
