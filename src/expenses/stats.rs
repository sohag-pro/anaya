//! Money figures: the month so far, budgets, the filtered ledger and its breakdown. Totals count
//! only logged expenses whose BDT amount is known.

use laravel::db::{self, Builder, col};
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::{Value, json};

use crate::models::{Expense, ExpenseCategory};
use crate::money::budget::{Meter, MeterState, meter};

/// What a sum counts: logged, with a known BDT amount.
fn counting(query: Builder) -> Builder {
    query.filter(col("status").eq("logged") & !col("amount_bdt_minor").is_null())
}

fn total_expr() -> db::Raw {
    db::raw!("coalesce(sum(amount_bdt_minor + fee_bdt_minor), 0)::bigint")
}

#[derive(db::FromRow)]
struct Total {
    total: i64,
}

#[derive(db::FromRow)]
struct CategoryTotal {
    category_id: Option<i64>,
    total: i64,
    count: i64,
}

#[derive(db::FromRow, serde::Serialize)]
struct MerchantTotal {
    merchant: Option<String>,
    total: i64,
    count: i64,
}

async fn total(query: Builder) -> laravel::Result<i64> {
    let rows = counting(query)
        .select([total_expr().alias("total")])
        .get::<Total>()
        .await?;
    Ok(rows.first().map(|row| row.total).unwrap_or(0))
}

fn between(query: Builder, from: Date, to: Date) -> Builder {
    query.filter(col("spent_on").between(from, to))
}

/// What was spent from `from` to `to`, both days included.
pub async fn spent_between(from: Date, to: Date) -> laravel::Result<i64> {
    total(between(db::table("expenses"), from, to)).await
}

pub fn month_start(day: Date) -> Date {
    day.first_of_month()
}

pub fn month_end(day: Date) -> Date {
    day.last_of_month()
}

/// The same day of the previous month, clamped to that month's length.
fn same_day_last_month(day: Date) -> Date {
    let first = day.first_of_month().saturating_sub(laravel::time::ToSpan::months(1));
    let last = first.last_of_month();
    first.with().day(day.day().min(last.day())).build().unwrap_or(last)
}

/// The strip at the top of Money and the Overview card.
pub async fn summary(today: Date) -> laravel::Result<Value> {
    let start = month_start(today);
    let month = total(between(db::table("expenses"), start, today)).await?;
    let last_point = same_day_last_month(today);
    let previous = total(between(db::table("expenses"), month_start(last_point), last_point)).await?;
    let day = total(between(db::table("expenses"), today, today)).await?;
    let pending = db::table("expenses")
        .filter(col("status").eq("pending"))
        .count()
        .await?;
    let rate_needed = db::table("expenses")
        .filter(col("status").eq("logged") & col("amount_bdt_minor").is_null())
        .count()
        .await?;
    let top = counting(between(db::table("expenses"), start, today))
        .filter(!col("category_id").is_null())
        .select((
            "category_id",
            total_expr().alias("total"),
            col("*").count().alias("count"),
        ))
        .group_by(["category_id"])
        .order_by(total_expr().desc())
        .limit(1)
        .get::<CategoryTotal>()
        .await?;
    let top = match top.first() {
        Some(row) => ExpenseCategory::find(row.category_id.unwrap_or(0) as u64).await?.map(
            |category| json!({ "id": category.id, "name": category.name, "icon": category.icon, "total": row.total }),
        ),
        None => None,
    };
    let change = (previous > 0).then(|| ((month - previous) as f64 / previous as f64 * 100.0).round() as i64);
    Ok(json!({
        "month": month,
        "previous": previous,
        "change": change,
        "today": day,
        "pending": pending,
        "rateNeeded": rate_needed,
        "top": top,
    }))
}

pub struct BudgetLine {
    pub category: ExpenseCategory,
    pub spent: i64,
    pub meter: Meter,
}

/// Every budgeted category and what it has spent in the month that holds `day`.
pub async fn budgets(day: Date) -> laravel::Result<Vec<BudgetLine>> {
    let (start, end) = (month_start(day), month_end(day));
    let mut lines = Vec::new();
    for category in super::categories().await? {
        let Some(budget) = category.monthly_budget_minor.filter(|budget| *budget > 0) else {
            continue;
        };
        let spent =
            total(between(db::table("expenses"), start, end).filter(col("category_id").eq(category.id))).await?;
        lines.push(BudgetLine {
            meter: meter(spent, budget),
            spent,
            category,
        });
    }
    Ok(lines)
}

pub fn budget_json(line: &BudgetLine) -> Value {
    json!({
        "categoryId": line.category.id,
        "name": line.category.name,
        "icon": line.category.icon,
        "budget": line.category.monthly_budget_minor,
        "spent": line.spent,
        "percent": line.meter.percent,
        "state": match line.meter.state {
            MeterState::Ok => "ok",
            MeterState::Warn => "warn",
            MeterState::Over => "over",
        },
    })
}

/// After a change that moves a category's month total, announces the 80% and 100% marks once.
/// Never fails the caller.
pub async fn watch(expense: &Expense) {
    if let Err(error) = try_watch(expense).await {
        tracing::warn!(%error, "budget watch failed");
    }
}

async fn try_watch(expense: &Expense) -> laravel::Result<()> {
    if !crate::settings::get_bool("money.budget_alerts").await? {
        return Ok(());
    }
    let Some(category_id) = expense.category_id else {
        return Ok(());
    };
    let zone = crate::settings::timezone().await?;
    let today = super::today(&zone);
    if month_start(expense.spent_on) != month_start(today) {
        return Ok(());
    }
    let Some(category) = ExpenseCategory::find(category_id).await? else {
        return Ok(());
    };
    let Some(budget) = category.monthly_budget_minor.filter(|budget| *budget > 0) else {
        return Ok(());
    };
    let spent = total(
        between(db::table("expenses"), month_start(today), month_end(today)).filter(col("category_id").eq(category.id)),
    )
    .await?;
    let percent = meter(spent, budget).percent;
    let month = today.strftime("%Y-%m").to_string();
    for threshold in [80_i16, 100] {
        if i64::from(percent) < i64::from(threshold) {
            continue;
        }
        let now = Timestamp::now();
        let inserted = db::query!(
            "INSERT INTO budget_alerts (category_id, month, threshold, sent_at, channel, created_at, updated_at)
             VALUES ({category_id}, {month}, {threshold}, {now}, 'none', now(), now())
             ON CONFLICT (category_id, month, threshold) DO NOTHING"
        )
        .insert()
        .await?;
        if inserted.rows_affected() == 0 {
            continue;
        }
        let money = |minor| format!("৳{}", crate::money::amount::format_minor(minor, "BDT"));
        let (title, body) = if threshold == 100 {
            (
                format!("{} is over budget", category.name),
                format!(
                    "{} of {} spent in {}.",
                    money(spent),
                    money(budget),
                    today.strftime("%B")
                ),
            )
        } else {
            (
                format!("{} is at {percent}% of its budget", category.name),
                format!(
                    "{} of {} spent in {}.",
                    money(spent),
                    money(budget),
                    today.strftime("%B")
                ),
            )
        };
        let url = format!("/money?category={}", category.id);
        let notification = crate::push::Notification::new(title, body, url).tag("money", category.id);
        let sent = match crate::internet::alerts::owner().await? {
            Some(owner) => crate::push::notify(owner.id, &notification).await > 0,
            None => false,
        };
        if sent {
            db::query!(
                "UPDATE budget_alerts SET channel = 'push' WHERE category_id = {category_id} AND month = {month} AND threshold = {threshold}"
            )
            .statement()
            .await?;
        }
    }
    Ok(())
}

/// The ledger filters, all from the query string.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub from: Option<Date>,
    pub to: Option<Date>,
    pub categories: Vec<u64>,
    pub tags: Vec<String>,
    pub sources: Vec<u64>,
    pub origin: Option<String>,
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub q: Option<String>,
    pub discarded: bool,
}

impl Filter {
    pub fn apply(&self, mut query: Builder) -> Builder {
        query = query.filter(col("status").ne("pending"));
        if !self.discarded {
            query = query.filter(col("status").eq("logged"));
        }
        if let Some(from) = self.from {
            query = query.filter(col("spent_on").ge(from));
        }
        if let Some(to) = self.to {
            query = query.filter(col("spent_on").le(to));
        }
        if !self.categories.is_empty() {
            query = query.filter(col("category_id").is_in(&self.categories));
        }
        if !self.sources.is_empty() {
            query = query.filter(col("payment_source_id").is_in(&self.sources));
        }
        if !self.tags.is_empty() {
            query = query.filter(col("tags").json_contains(self.tags.clone()));
        }
        if let Some(origin) = &self.origin {
            query = query.filter(col("origin").eq(origin.clone()));
        }
        if let Some(min) = self.min {
            query = query.filter(col("amount_bdt_minor").ge(min));
        }
        if let Some(max) = self.max {
            query = query.filter(col("amount_bdt_minor").le(max));
        }
        if let Some(q) = self.q.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
            query =
                query.filter(col("merchant").contains(q) | col("note").contains(q) | col("merchant_raw").contains(q));
        }
        query
    }

    /// How many filters differ from the default period.
    pub fn count(&self) -> usize {
        [
            !self.categories.is_empty(),
            !self.tags.is_empty(),
            !self.sources.is_empty(),
            self.origin.is_some(),
            self.min.is_some() || self.max.is_some(),
            self.q.as_deref().is_some_and(|q| !q.trim().is_empty()),
            self.discarded,
        ]
        .into_iter()
        .filter(|on| *on)
        .count()
    }
}

/// The filtered total, count, category breakdown and top five merchants.
pub async fn breakdown(filter: &Filter) -> laravel::Result<Value> {
    let only_logged = Filter {
        discarded: false,
        ..filter.clone()
    };
    let base = || only_logged.apply(db::table("expenses"));
    let sum = total(base()).await?;
    let count = counting(base()).count().await?;
    let hidden = base().filter(col("amount_bdt_minor").is_null()).count().await?;
    let by_category = counting(base())
        .select((
            "category_id",
            total_expr().alias("total"),
            col("*").count().alias("count"),
        ))
        .group_by(["category_id"])
        .order_by(total_expr().desc())
        .get::<CategoryTotal>()
        .await?;
    let categories: std::collections::HashMap<u64, ExpenseCategory> = ExpenseCategory::query()
        .get()
        .await?
        .into_iter()
        .map(|category| (category.id, category))
        .collect();
    let by_category: Vec<Value> = by_category
        .iter()
        .map(|row| {
            let id = row.category_id.map(|id| id as u64);
            let category = id.and_then(|id| categories.get(&id));
            json!({
                "id": id,
                "name": category.map(|category| category.name.clone()).unwrap_or_else(|| "No category".into()),
                "icon": category.and_then(|category| category.icon.clone()),
                "total": row.total,
                "count": row.count,
            })
        })
        .collect();
    let merchants = counting(base())
        .filter(!col("merchant").is_null())
        .select(("merchant", total_expr().alias("total"), col("*").count().alias("count")))
        .group_by(["merchant"])
        .order_by(total_expr().desc())
        .limit(5)
        .get::<MerchantTotal>()
        .await?;
    Ok(json!({
        "total": sum,
        "count": count,
        "rateNeeded": hidden,
        "categories": by_category,
        "merchants": merchants,
    }))
}
