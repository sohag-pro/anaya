//! The Money screens: the month so far, budgets, expenses waiting to be logged, the filtered
//! ledger and its export, and the categories, payment sources and merchant rules behind them.

use std::collections::HashMap;

use laravel::db::{self, Json as DbJson, col};
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::civil::{Date, Time};
use laravel::validation::{InvalidInput, ValidRequest};
use serde_json::{Value, json};

use crate::expenses::stats::{self, Filter};
use crate::expenses::{self, DISCARD_REASONS, Draft, KINDS, ORIGINS, PAGE, SOURCE_KINDS, Saved};
use crate::models::{Expense, ExpenseCategory, MerchantRule, PaymentSource};
use crate::money::amount::{exponent, format_minor, parse_amount};

fn checked(errors: InvalidInput) -> laravel::Result<()> {
    if errors.is_empty() { Ok(()) } else { Err(errors.into()) }
}

fn clean(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn ids(value: &Option<String>) -> Vec<u64> {
    value
        .as_deref()
        .unwrap_or("")
        .split(',')
        .filter_map(|id| id.trim().parse().ok())
        .collect()
}

fn words(value: &Option<String>) -> Vec<String> {
    value
        .as_deref()
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

fn options(list: &[(&str, &str)]) -> Vec<Value> {
    list.iter()
        .map(|(value, label)| json!({ "value": value, "label": label }))
        .collect()
}

struct Lookups {
    categories: HashMap<u64, ExpenseCategory>,
    sources: HashMap<u64, PaymentSource>,
}

async fn lookups() -> laravel::Result<Lookups> {
    expenses::categories().await?;
    Ok(Lookups {
        categories: ExpenseCategory::query()
            .get()
            .await?
            .into_iter()
            .map(|c| (c.id, c))
            .collect(),
        sources: PaymentSource::query()
            .get()
            .await?
            .into_iter()
            .map(|s| (s.id, s))
            .collect(),
    })
}

fn expense_json(expense: &Expense, lookups: &Lookups) -> Value {
    let category = expense.category_id.and_then(|id| lookups.categories.get(&id));
    let source = expense.payment_source_id.and_then(|id| lookups.sources.get(&id));
    json!({
        "id": expense.id,
        "status": expense.status,
        "discardReason": expense.discard_reason,
        "kind": expense.kind,
        "origin": expense.origin,
        "spentOn": expense.spent_on.to_string(),
        "spentTime": expense.spent_time.map(|time| time.strftime("%H:%M").to_string()),
        "merchant": expense.merchant,
        "amount": expense.amount_minor,
        "currency": expense.currency,
        "amountText": format_minor(expense.amount_minor, &expense.currency),
        "amountBdt": expense.amount_bdt_minor,
        "fee": expense.fee_bdt_minor,
        "total": expense.total_bdt(),
        "fxSource": expense.fx_source,
        "category": category.map(|c| json!({ "id": c.id, "name": c.name, "icon": c.icon })),
        "suggestions": expense.category_suggestions.as_ref().map(|s| s.0.clone()).unwrap_or_default(),
        "tags": expense.tag_list(),
        "source": source.map(|s| json!({ "id": s.id, "label": s.display(), "kind": s.kind })),
        "noteId": expense.note_id,
        "note": expense.note,
        "sourceText": expense.source_text,
        "parser": expense.parser,
        "possibleDuplicateOf": expense.possible_duplicate_of,
    })
}

fn category_json(category: &ExpenseCategory) -> Value {
    json!({
        "id": category.id,
        "name": category.name,
        "icon": category.icon,
        "budget": category.monthly_budget_minor,
        "keywords": category.keywords.as_ref().map(|k| k.0.clone()).unwrap_or_default(),
        "archived": category.archived_at.is_some(),
    })
}

#[laravel::query]
pub struct IndexQuery {
    period: Option<String>,
    from: Option<Date>,
    to: Option<Date>,
    category: Option<String>,
    tag: Option<String>,
    source: Option<String>,
    origin: Option<String>,
    min: Option<String>,
    max: Option<String>,
    q: Option<String>,
    discarded: Option<bool>,
    page: Option<u64>,
    focus: Option<u64>,
}

/// The period chips: this month by default.
fn period(query: &IndexQuery, today: Date) -> (String, Date, Date) {
    use laravel::time::ToSpan;
    let key = query.period.clone().unwrap_or_else(|| "month".into());
    match key.as_str() {
        "last_month" => {
            let start = stats::month_start(today).saturating_sub(1.month());
            (key, start, stats::month_end(start))
        }
        "90d" => (key, today.saturating_sub(89.days()), today),
        "year" => (key, today.first_of_year(), today),
        "custom" => {
            let from = query.from.unwrap_or_else(|| stats::month_start(today));
            let to = query.to.unwrap_or(today).max(from);
            (key, from, to)
        }
        _ => ("month".into(), stats::month_start(today), stats::month_end(today)),
    }
}

fn major_to_minor(text: &Option<String>) -> Option<i64> {
    clean(text).and_then(|text| parse_amount(&text, "BDT"))
}

fn filter_from(query: &IndexQuery, today: Date) -> (String, Filter) {
    let (key, from, to) = period(query, today);
    let origin = clean(&query.origin).filter(|origin| ORIGINS.iter().any(|(value, _)| value == origin));
    (
        key,
        Filter {
            from: Some(from),
            to: Some(to),
            categories: ids(&query.category),
            tags: words(&query.tag),
            sources: ids(&query.source),
            origin,
            min: major_to_minor(&query.min),
            max: major_to_minor(&query.max),
            q: clean(&query.q),
            discarded: query.discarded.unwrap_or(false),
        },
    )
}

async fn tags_in_use() -> laravel::Result<Vec<String>> {
    let rows = db::query!(
        "SELECT DISTINCT jsonb_array_elements_text(tags) AS tag FROM expenses WHERE tags IS NOT NULL ORDER BY tag LIMIT 200"
    )
    .select()
    .await?;
    Ok(rows
        .iter()
        .filter_map(|row| row.try_get::<String>("tag").ok())
        .collect())
}

/// `GET /money`.
pub async fn index(Query(query): Query<IndexQuery>) -> laravel::Result<Page> {
    let zone = crate::settings::timezone().await?;
    let today = expenses::today(&zone);
    let lookups = lookups().await?;
    let (period_key, filter) = filter_from(&query, today);
    let page = query.page.unwrap_or(1).clamp(1, 1000);
    let base = || filter.apply(db::table("expenses"));
    let total_rows = base().count().await?;
    let wanted = base()
        .order_by(col("spent_on").desc())
        .order_by(db::raw!("coalesce(spent_time, '00:00'::time)").desc())
        .order_by(col("id").desc())
        .for_page(page, PAGE)
        .pluck::<i64>("id")
        .await?;
    let rows: Vec<Expense> = Expense::query().filter(col("id").is_in(&wanted)).get().await?;
    let mut rows = rows;
    rows.sort_by_key(|e| std::cmp::Reverse((e.spent_on, e.spent_time, e.id)));
    let pending = Expense::query()
        .filter(Expense::status.eq("pending"))
        .order_by(Expense::id.desc())
        .limit(50)
        .get()
        .await?;
    let budgets: Vec<Value> = stats::budgets(today).await?.iter().map(stats::budget_json).collect();
    let mut categories: Vec<&ExpenseCategory> = lookups
        .categories
        .values()
        .filter(|c| c.archived_at.is_none())
        .collect();
    categories.sort_by_key(|c| (c.sort, c.id));
    let mut sources: Vec<&PaymentSource> = lookups.sources.values().collect();
    sources.sort_by_key(|s| (s.kind != "cash", s.display()));
    Ok(inertia::render(
        "Money/Index",
        props! {
            today => today.to_string(),
            summary => stats::summary(today).await?,
            budgets => budgets,
            pending => pending.iter().map(|e| expense_json(e, &lookups)).collect::<Vec<_>>(),
            expenses => rows.iter().map(|e| expense_json(e, &lookups)).collect::<Vec<_>>(),
            pagination => json!({ "page": page, "perPage": PAGE, "total": total_rows }),
            breakdown => stats::breakdown(&filter).await?,
            filters => json!({
                "period": period_key,
                "from": filter.from.map(|d| d.to_string()),
                "to": filter.to.map(|d| d.to_string()),
                "category": filter.categories,
                "tag": filter.tags,
                "source": filter.sources,
                "origin": filter.origin,
                "min": clean(&query.min),
                "max": clean(&query.max),
                "q": filter.q,
                "discarded": filter.discarded,
                "count": filter.count(),
            }),
            focus => query.focus,
            categories => categories.iter().map(|c| category_json(c)).collect::<Vec<_>>(),
            sources => sources.iter().map(|s| json!({ "id": s.id, "label": s.display(), "kind": s.kind })).collect::<Vec<_>>(),
            tags => tags_in_use().await?,
            kinds => options(KINDS),
            origins => options(ORIGINS),
            reasons => options(DISCARD_REASONS),
        },
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct ExpenseForm {
    #[validate(required.message("Enter how much it was."))]
    amount: String,
    currency: Option<String>,
    /// The amount in BDT, when it differs from the rate.
    amount_bdt: Option<String>,
    #[validate(required.message("Choose the day."))]
    spent_on: Date,
    spent_time: Option<Time>,
    #[validate(max_length(200))]
    merchant: Option<String>,
    kind: Option<String>,
    category_id: Option<u64>,
    tags: Option<Vec<String>>,
    payment_source_id: Option<u64>,
    #[validate(max_length(2000))]
    note: Option<String>,
    /// Remember this category for the merchant.
    remember: Option<bool>,
    /// Log it as well as saving.
    log: Option<bool>,
}

struct Parsed {
    amount_minor: i64,
    currency: String,
    amount_bdt: Option<i64>,
}

async fn parse_form(form: &ExpenseForm, today: Date) -> laravel::Result<Parsed> {
    let mut errors = InvalidInput::new();
    let currency = clean(&form.currency).unwrap_or_else(|| "BDT".into()).to_uppercase();
    if currency.len() != 3 || !currency.chars().all(|c| c.is_ascii_uppercase()) {
        errors.add("currency", "Enter a three-letter currency code, such as BDT or USD.");
    }
    let amount = parse_amount(form.amount.trim(), &currency).filter(|amount| *amount > 0);
    let limit = expenses::MAX_MAJOR * 10_i64.pow(exponent(&currency));
    match amount {
        None => {
            errors.add("amount", "Enter an amount above zero, such as 1,250 or 99.50.");
        }
        Some(amount) if amount > limit => {
            errors.add("amount", "That amount is too large.");
        }
        _ => {}
    }
    let amount_bdt = clean(&form.amount_bdt).map(|text| parse_amount(&text, "BDT").filter(|amount| *amount > 0));
    if let Some(None) = amount_bdt {
        errors.add("amount_bdt", "Enter the BDT amount, or leave it empty to use the rate.");
    }
    if form.spent_on > today {
        errors.add("spent_on", "Choose a day that has already happened.");
    }
    if let Some(kind) = &form.kind
        && !KINDS.iter().any(|(value, _)| value == kind)
    {
        errors.add("kind", "Choose one of the kinds.");
    }
    if let Some(id) = form.category_id
        && ExpenseCategory::find(id).await?.is_none()
    {
        errors.add("category_id", "Choose one of the categories.");
    }
    if let Some(id) = form.payment_source_id
        && PaymentSource::find(id).await?.is_none()
    {
        errors.add("payment_source_id", "Choose how it was paid.");
    }
    checked(errors)?;
    Ok(Parsed {
        amount_minor: amount.unwrap_or(0),
        currency,
        amount_bdt: amount_bdt.flatten(),
    })
}

/// `POST /money`: an expense added by hand, logged straight away.
pub async fn store(form: ValidRequest<ExpenseForm>) -> laravel::Result<Redirect> {
    let zone = crate::settings::timezone().await?;
    let parsed = parse_form(&form, expenses::today(&zone)).await?;
    let mut draft = Draft::manual(form.spent_on, parsed.amount_minor, &parsed.currency);
    draft.amount_bdt_minor = parsed.amount_bdt.filter(|_| parsed.currency != "BDT");
    draft.spent_time = form.spent_time;
    draft.merchant = clean(&form.merchant);
    draft.kind = form.kind.clone().unwrap_or_else(|| "purchase".into());
    draft.category_id = form.category_id;
    draft.tags = form.tags.clone().unwrap_or_default();
    draft.payment_source_id = form.payment_source_id;
    draft.note = clean(&form.note);
    if parsed.amount_bdt.is_some() && parsed.currency != "BDT" {
        draft.amount_bdt_minor = parsed.amount_bdt;
    }
    let saved = expenses::save(draft).await?;
    let Saved::Created(expense) = saved else {
        return Ok(Redirect::back().with("error", "That expense is already in Money."));
    };
    if form.remember.unwrap_or(false)
        && let (Some(merchant), Some(category)) = (expense.merchant.as_deref(), expense.category_id)
    {
        expenses::remember(merchant, category, &expense.tag_list()).await?;
    }
    let message = match expense.amount_bdt_minor {
        Some(_) => "Expense logged.",
        None => "Expense logged. It needs a BDT amount before it counts.",
    };
    Ok(Redirect::back().with("status", message))
}

async fn expense(id: u64) -> laravel::Result<Expense> {
    Expense::find(id).await?.or_abort(404)
}

/// `PUT /money/{id}`: every field. A manual BDT amount sets the rate from it.
pub async fn update(Params(id): Params<u64>, form: ValidRequest<ExpenseForm>) -> laravel::Result<Redirect> {
    let mut found = expense(id).await?;
    let zone = crate::settings::timezone().await?;
    let parsed = parse_form(&form, expenses::today(&zone)).await?;
    let changed_money = parsed.amount_minor != found.amount_minor || parsed.currency != found.currency;
    let (amount_bdt, rate, fx_source) = if parsed.currency == "BDT" {
        (Some(parsed.amount_minor), Some("1".to_owned()), "native".to_owned())
    } else if let Some(bdt) = parsed.amount_bdt {
        (
            Some(bdt),
            Some(manual_rate(bdt, parsed.amount_minor, &parsed.currency)),
            "manual".to_owned(),
        )
    } else if changed_money || found.amount_bdt_minor.is_none() {
        let (bdt, rate, source) = expenses::convert(parsed.amount_minor, &parsed.currency, None).await;
        (bdt, rate, source.to_owned())
    } else {
        (found.amount_bdt_minor, found.fx_rate.clone(), found.fx_source.clone())
    };
    let tags = expenses::clean_tags(&form.tags.clone().unwrap_or_default());
    let category_changed = form.category_id != found.category_id;
    let log = form.log.unwrap_or(false) && found.status == "pending";
    update!(found {
        amount_minor: parsed.amount_minor,
        currency: parsed.currency.clone(),
        amount_bdt_minor: amount_bdt,
        fx_rate: rate,
        fx_source: fx_source,
        spent_on: form.spent_on,
        spent_time: form.spent_time,
        merchant: clean(&form.merchant),
        kind: form.kind.clone().unwrap_or_else(|| found.kind.clone()),
        category_id: form.category_id,
        tags: Some(DbJson(tags.clone())),
        payment_source_id: form.payment_source_id.or(found.payment_source_id),
        note: clean(&form.note),
    })
    .await?;
    if category_changed
        && form.remember.unwrap_or(false)
        && let (Some(merchant), Some(category)) = (found.merchant.clone(), found.category_id)
    {
        expenses::remember(&merchant, category, &tags).await?;
    }
    if log {
        expenses::log(found, None).await?;
        return Ok(Redirect::back().with("status", "Expense saved and logged."));
    }
    if found.status == "logged" {
        stats::watch(&found).await;
    }
    Ok(Redirect::back().with("status", "Expense saved."))
}

/// The rate a manual BDT amount implies, as a decimal string.
fn manual_rate(bdt_minor: i64, amount_minor: i64, currency: &str) -> String {
    let scale = 10_f64.powi(exponent(currency) as i32);
    let rate = (bdt_minor as f64 / 100.0) / (amount_minor as f64 / scale);
    format!("{rate:.6}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

#[laravel::input]
#[validate(authenticated)]
pub struct LogForm {
    category_id: Option<u64>,
    remember: Option<bool>,
}

async fn pending(id: u64) -> laravel::Result<Result<Expense, Redirect>> {
    let found = expense(id).await?;
    if found.status != "pending" {
        let word = if found.status == "logged" {
            "logged"
        } else {
            "discarded"
        };
        return Ok(Err(
            Redirect::back().with("error", format!("Expense #{id} is already {word}."))
        ));
    }
    Ok(Ok(found))
}

/// `POST /money/{id}/log`, optionally into a category, which the merchant then remembers.
pub async fn log(Params(id): Params<u64>, form: ValidRequest<LogForm>) -> laravel::Result<Redirect> {
    let found = match pending(id).await? {
        Ok(found) => found,
        Err(redirect) => return Ok(redirect),
    };
    if let Some(category) = form.category_id {
        ExpenseCategory::find(category).await?.or_abort(422)?;
    }
    let category = form.category_id.or(found.category_id);
    if category.is_none() {
        return Ok(Redirect::back().with("error", "Choose a category first."));
    }
    let logged = expenses::log(found, category).await?;
    if form.category_id.is_some()
        && form.remember.unwrap_or(true)
        && let (Some(merchant), Some(category)) = (logged.merchant.as_deref(), logged.category_id)
    {
        expenses::remember(merchant, category, &logged.tag_list()).await?;
    }
    Ok(Redirect::back().with("status", logged_line(&logged).await?))
}

/// `Logged #142 · Health · ৳3,250 of ৳5,000`, with the budget part when the category has one.
async fn logged_line(expense: &Expense) -> laravel::Result<String> {
    let mut line = format!("Logged #{}.", expense.id);
    if let Some(category) = expense.category_id {
        for budget in stats::budgets(expense.spent_on).await? {
            if budget.category.id == category {
                let money = |minor| format!("৳{}", format_minor(minor, "BDT"));
                line = format!(
                    "Logged #{}. {} has spent {} of {} this month.",
                    expense.id,
                    budget.category.name,
                    money(budget.spent),
                    money(budget.category.monthly_budget_minor.unwrap_or(0)),
                );
            }
        }
    }
    Ok(line)
}

/// `POST /money/log-ready`: every pending expense that has a category, no duplicate flag and is
/// not a withdrawal.
pub async fn log_ready() -> laravel::Result<Redirect> {
    let ready = Expense::query()
        .filter(Expense::status.eq("pending"))
        .filter(!Expense::category_id.is_null())
        .filter(Expense::possible_duplicate_of.is_null())
        .filter(Expense::kind.ne("withdrawal"))
        .get()
        .await?;
    let count = ready.len();
    for found in ready {
        expenses::log(found, None).await?;
    }
    Ok(match count {
        0 => Redirect::back().with("error", "Nothing is ready: give each expense a category first."),
        1 => Redirect::back().with("status", "Logged 1 expense."),
        n => Redirect::back().with("status", format!("Logged {n} expenses.")),
    })
}

#[laravel::input]
#[validate(authenticated)]
pub struct DiscardForm {
    reason: Option<String>,
}

/// `POST /money/{id}/discard`.
pub async fn discard(Params(id): Params<u64>, form: ValidRequest<DiscardForm>) -> laravel::Result<Redirect> {
    let found = expense(id).await?;
    if found.status == "discarded" {
        return Ok(Redirect::back().with("error", format!("Expense #{id} is already discarded.")));
    }
    let reason = form
        .reason
        .clone()
        .filter(|reason| DISCARD_REASONS.iter().any(|(value, _)| value == reason))
        .unwrap_or_else(|| "not_expense".into());
    expenses::discard(found, &reason).await?;
    Ok(Redirect::back().with("status", format!("Expense #{id} discarded.")))
}

/// `POST /money/{id}/restore`.
pub async fn restore(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let found = expense(id).await?;
    if found.status != "discarded" {
        return Ok(Redirect::back().with("error", format!("Expense #{id} isn't discarded.")));
    }
    let restored = expenses::restore(found).await?;
    Ok(Redirect::back().with("status", format!("Expense #{} restored and logged.", restored.id)))
}

/// `POST /money/{id}/merge`: folds this expense into the one it looks like.
pub async fn merge(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let found = match pending(id).await? {
        Ok(found) => found,
        Err(redirect) => return Ok(redirect),
    };
    let Some(older) = found.possible_duplicate_of else {
        return Ok(Redirect::back().with("error", "This expense doesn't look like another one."));
    };
    let older = expense(older).await?;
    let merged = expenses::merge(found, older).await?;
    Ok(Redirect::back().with("status", format!("Merged into #{}.", merged.id)))
}

/// `POST /money/{id}/separate`: the two look-alikes are different spends.
pub async fn separate(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let found = expense(id).await?;
    expenses::separate(found).await?;
    Ok(Redirect::back().with("status", "Kept as a separate expense."))
}

/// A CSV cell, quoted, with formula starters defused.
fn cell(value: &str) -> String {
    let defused = match value.chars().next() {
        Some('=' | '+' | '-' | '@' | '\t' | '\r') => format!("'{value}"),
        _ => value.to_owned(),
    };
    format!("\"{}\"", defused.replace('"', "\"\""))
}

fn major(minor: Option<i64>, currency: &str) -> String {
    let Some(minor) = minor else { return String::new() };
    let exp = exponent(currency);
    if exp == 0 {
        return minor.to_string();
    }
    let scale = 10_i64.pow(exp);
    let sign = if minor < 0 { "-" } else { "" };
    format!(
        "{sign}{}.{:0width$}",
        minor.abs() / scale,
        minor.abs() % scale,
        width = exp as usize
    )
}

/// `GET /money/export.csv`: the filtered ledger.
pub async fn export(Query(query): Query<IndexQuery>) -> laravel::Result<Response> {
    let zone = crate::settings::timezone().await?;
    let today = expenses::today(&zone);
    let (_, filter) = filter_from(&query, today);
    let lookups = lookups().await?;
    let wanted = filter
        .apply(db::table("expenses"))
        .order_by(col("spent_on"))
        .order_by(col("id"))
        .limit(20_000)
        .pluck::<i64>("id")
        .await?;
    let mut rows = Expense::query().filter(col("id").is_in(&wanted)).get().await?;
    rows.sort_by_key(|e| (e.spent_on, e.id));
    let base = laravel::config().app.url.trim_end_matches('/').to_owned();
    let mut out = String::from(
        "\u{feff}id,date,time,merchant,category,tags,paid_via,origin,amount,currency,amount_bdt,fee_bdt,total_bdt,fx_rate,fx_source,note,receipt_url,trx_id\n",
    );
    for e in &rows {
        let category = e
            .category_id
            .and_then(|id| lookups.categories.get(&id))
            .map(|c| c.name.clone());
        let source = e
            .payment_source_id
            .and_then(|id| lookups.sources.get(&id))
            .map(|s| s.display());
        let receipt = e.note_id.map(|id| format!("{base}/notes/{id}"));
        let fields = [
            e.id.to_string(),
            e.spent_on.to_string(),
            e.spent_time
                .map(|t| t.strftime("%H:%M").to_string())
                .unwrap_or_default(),
            e.merchant.clone().unwrap_or_default(),
            category.unwrap_or_default(),
            e.tag_list().join(" "),
            source.unwrap_or_default(),
            e.origin.clone(),
            major(Some(e.amount_minor), &e.currency),
            e.currency.clone(),
            major(e.amount_bdt_minor, "BDT"),
            major(Some(e.fee_bdt_minor), "BDT"),
            major(e.total_bdt(), "BDT"),
            e.fx_rate.clone().unwrap_or_default(),
            e.fx_source.clone(),
            e.note.clone().unwrap_or_default(),
            receipt.unwrap_or_default(),
            e.trx_id.clone().unwrap_or_default(),
        ];
        out.push_str(&fields.iter().map(|field| cell(field)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    let name = format!(
        "anaya-money_{}_{}.csv",
        filter.from.map(|d| d.to_string()).unwrap_or_default(),
        filter.to.map(|d| d.to_string()).unwrap_or_default()
    );
    let mut response = out.into_response();
    let headers = response.headers_mut();
    headers.insert(
        "content-type",
        laravel::http::HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    if let Ok(value) = laravel::http::HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")) {
        headers.insert("content-disposition", value);
    }
    Ok(response)
}

/// `GET /settings/money`.
pub async fn settings() -> laravel::Result<Page> {
    expenses::categories().await?;
    let categories = ExpenseCategory::query()
        .order_by(ExpenseCategory::sort)
        .order_by(ExpenseCategory::id)
        .get()
        .await?;
    let sources = PaymentSource::query().order_by(PaymentSource::issuer).get().await?;
    let names: HashMap<u64, String> = categories.iter().map(|c| (c.id, c.name.clone())).collect();
    let rules = MerchantRule::query().order_by(MerchantRule::match_key).get().await?;
    Ok(inertia::render(
        "Settings/Money",
        props! {
            categories => categories.iter().map(category_json).collect::<Vec<_>>(),
            sources => sources.iter().map(|s| json!({
                "id": s.id, "issuer": s.issuer, "mask": s.mask, "label": s.label, "kind": s.kind, "display": s.display(),
            })).collect::<Vec<_>>(),
            rules => rules.iter().map(|r| json!({
                "id": r.id,
                "key": r.match_key,
                "categoryId": r.category_id,
                "category": r.category_id.and_then(|id| names.get(&id).cloned()),
                "tags": r.tags.as_ref().map(|t| t.0.clone()).unwrap_or_default(),
            })).collect::<Vec<_>>(),
            sourceKinds => options(SOURCE_KINDS),
            settings => Value::Object(crate::settings::section("money").await?),
        },
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct CategoryForm {
    #[validate(required.message("Name the category."), max_length(60))]
    name: String,
    #[validate(max_length(40))]
    icon: Option<String>,
    budget: Option<String>,
    keywords: Option<Vec<String>>,
}

fn category_fields(form: &CategoryForm) -> laravel::Result<(String, Option<i64>, Vec<String>)> {
    let mut errors = InvalidInput::new();
    let name = form.name.trim().to_owned();
    if name.is_empty() {
        errors.add("name", "Name the category.");
    }
    let budget = match clean(&form.budget) {
        None => None,
        Some(text) => match parse_amount(&text, "BDT").filter(|b| *b > 0) {
            Some(budget) => Some(budget),
            None => {
                errors.add("budget", "Enter a monthly budget above zero, or leave it empty.");
                None
            }
        },
    };
    let keywords: Vec<String> = form
        .keywords
        .clone()
        .unwrap_or_default()
        .iter()
        .map(|word| word.trim().to_lowercase())
        .filter(|word| !word.is_empty() && word.chars().count() <= 40)
        .take(40)
        .collect();
    checked(errors)?;
    Ok((name, budget, keywords))
}

async fn name_taken(name: &str, except: Option<u64>) -> laravel::Result<bool> {
    let lower = name.to_lowercase();
    Ok(ExpenseCategory::query()
        .filter(db::raw!("lower(name) = {lower}"))
        .get()
        .await?
        .iter()
        .any(|c| Some(c.id) != except))
}

/// `POST /settings/money/categories`.
pub async fn store_category(form: ValidRequest<CategoryForm>) -> laravel::Result<Redirect> {
    let (name, budget, keywords) = category_fields(&form)?;
    if name_taken(&name, None).await? {
        let mut errors = InvalidInput::new();
        errors.add("name", "There is already a category with that name.");
        checked(errors)?;
    }
    let sort = ExpenseCategory::query().max::<i32>("sort").await?.unwrap_or(0) + 1;
    create!(ExpenseCategory {
        name: name,
        icon: clean(&form.icon),
        monthly_budget_minor: budget,
        keywords: Some(DbJson(keywords)),
        sort: sort,
        archived_at: None::<laravel::time::Timestamp>,
    })
    .await?;
    Ok(Redirect::back().with("status", "Category added."))
}

/// `PUT /settings/money/categories/{id}`.
pub async fn update_category(Params(id): Params<u64>, form: ValidRequest<CategoryForm>) -> laravel::Result<Redirect> {
    let mut found = ExpenseCategory::find(id).await?.or_abort(404)?;
    let (name, budget, keywords) = category_fields(&form)?;
    if name_taken(&name, Some(id)).await? {
        let mut errors = InvalidInput::new();
        errors.add("name", "There is already a category with that name.");
        checked(errors)?;
    }
    update!(found {
        name: name,
        icon: clean(&form.icon),
        monthly_budget_minor: budget,
        keywords: Some(DbJson(keywords))
    })
    .await?;
    Ok(Redirect::back().with("status", "Category saved."))
}

/// `POST /settings/money/categories/{id}/archive`: archives or brings back. Never deletes, so old
/// expenses keep their category.
pub async fn archive_category(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let mut found = ExpenseCategory::find(id).await?.or_abort(404)?;
    let archived = found.archived_at.is_some();
    let at = if archived {
        None
    } else {
        Some(laravel::time::Timestamp::now())
    };
    update!(found { archived_at: at }).await?;
    Ok(Redirect::back().with(
        "status",
        if archived {
            "Category brought back."
        } else {
            "Category archived."
        },
    ))
}

/// `POST /settings/money/categories/{id}/move/{direction}`: up or down one place.
pub async fn move_category(Params((id, direction)): Params<(u64, String)>) -> laravel::Result<Redirect> {
    let mut list = ExpenseCategory::query()
        .order_by(ExpenseCategory::sort)
        .order_by(ExpenseCategory::id)
        .get()
        .await?;
    let Some(at) = list.iter().position(|c| c.id == id) else {
        return Err(laravel::abort(404));
    };
    let other = match direction.as_str() {
        "up" if at > 0 => at - 1,
        "down" if at + 1 < list.len() => at + 1,
        _ => return Ok(Redirect::back()),
    };
    list.swap(at, other);
    for (sort, category) in list.iter_mut().enumerate() {
        if category.sort != sort as i32 {
            let sort = sort as i32;
            update!(category { sort: sort }).await?;
        }
    }
    Ok(Redirect::back())
}

#[laravel::input]
#[validate(authenticated)]
pub struct SourceForm {
    #[validate(max_length(60))]
    label: Option<String>,
    kind: String,
}

/// `PUT /settings/money/sources/{id}`.
pub async fn update_source(Params(id): Params<u64>, form: ValidRequest<SourceForm>) -> laravel::Result<Redirect> {
    let mut found = PaymentSource::find(id).await?.or_abort(404)?;
    if !SOURCE_KINDS.iter().any(|(value, _)| *value == form.kind) {
        let mut errors = InvalidInput::new();
        errors.add("kind", "Choose card, account, wallet or cash.");
        checked(errors)?;
    }
    update!(found {
        label: clean(&form.label),
        kind: form.kind.clone()
    })
    .await?;
    Ok(Redirect::back().with("status", "Payment source saved."))
}

#[laravel::input]
#[validate(authenticated)]
pub struct RuleForm {
    category_id: Option<u64>,
    tags: Option<Vec<String>>,
}

/// `PUT /settings/money/rules/{id}`.
pub async fn update_rule(Params(id): Params<u64>, form: ValidRequest<RuleForm>) -> laravel::Result<Redirect> {
    let mut found = MerchantRule::find(id).await?.or_abort(404)?;
    if let Some(category) = form.category_id {
        ExpenseCategory::find(category).await?.or_abort(422)?;
    }
    let tags = expenses::clean_tags(&form.tags.clone().unwrap_or_default());
    update!(found {
        category_id: form.category_id,
        tags: Some(DbJson(tags))
    })
    .await?;
    Ok(Redirect::back().with("status", "Merchant rule saved."))
}

/// `DELETE /settings/money/rules/{id}`.
pub async fn destroy_rule(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let found = MerchantRule::find(id).await?.or_abort(404)?;
    found.delete().await?;
    Ok(Redirect::back().with("status", "Merchant rule removed."))
}
