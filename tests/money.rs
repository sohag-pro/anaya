mod support;

use app::expenses::{self, Draft, Saved};
use app::models::{BudgetAlert, Expense, ExpenseCategory, MerchantRule};
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::civil::Date;
use serde_json::json;
use support::*;

fn today() -> Date {
    laravel::time::Timestamp::now()
        .to_zoned_datetime(laravel::time::tz::TimeZone::UTC)
        .date()
}

async fn category(name: &str) -> laravel::Result<ExpenseCategory> {
    expenses::categories().await?;
    Ok(ExpenseCategory::query()
        .filter(ExpenseCategory::name.eq(name))
        .first()
        .await?
        .expect("seeded"))
}

#[laravel::test]
async fn a_manual_expense_is_logged_and_counted(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let food = category("Food & Dining").await?;
    app.post("/money")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({
            "amount": "1,250.50",
            "spent_on": today().to_string(),
            "merchant": "Sample Cafe",
            "category_id": food.id,
            "tags": ["#Lunch", "lunch", "team"],
            "remember": true,
        }))
        .await
        .assert_redirect();
    let saved = Expense::query().first().await?.expect("saved");
    assert_eq!(saved.status, "logged");
    assert_eq!(saved.amount_minor, 125_050);
    assert_eq!(saved.amount_bdt_minor, Some(125_050));
    assert_eq!(saved.tag_list(), vec!["lunch", "team"]);
    assert!(
        MerchantRule::query().first().await?.is_some(),
        "the merchant is remembered"
    );

    app.get("/money")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Money/Index")
        .equals("summary.month", 125_050)
        .equals("expenses.0.merchant", "Sample Cafe")
        .equals("breakdown.categories.0.name", "Food & Dining");
    Ok(())
}

#[laravel::test]
async fn bad_amounts_and_future_days_are_refused(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let tomorrow = today().tomorrow().unwrap();
    app.post("/money")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "amount": "zero", "spent_on": tomorrow.to_string(), "currency": "dollars" }))
        .await
        .assert_invalid(&["amount", "spent_on", "currency"]);
    assert_eq!(Expense::query().count().await?, 0);
    Ok(())
}

#[laravel::test]
async fn the_next_spend_at_a_known_merchant_finds_its_category(_app: Application) -> laravel::Result<()> {
    let health = category("Health").await?;
    expenses::remember("SAMPLE CLINIC LTD-RM12345", health.id, &["doctor".into()]).await?;
    let mut draft = Draft::manual(today(), 50_000, "BDT");
    draft.status = "pending";
    draft.merchant = Some("Sample Clinic Ltd".into());
    let Saved::Created(saved) = expenses::save(draft).await? else {
        panic!("new")
    };
    assert_eq!(saved.category_id, Some(health.id));
    assert_eq!(saved.tag_list(), vec!["doctor"]);

    // Keywords place a spend with no rule.
    let mut draft = Draft::manual(today(), 20_000, "BDT");
    draft.merchant = Some("Corner Pharma".into());
    let Saved::Created(saved) = expenses::save(draft).await? else {
        panic!("new")
    };
    assert_eq!(saved.category_id, Some(health.id));
    Ok(())
}

#[laravel::test]
async fn the_same_transaction_is_saved_once(_app: Application) -> laravel::Result<()> {
    let mut draft = Draft::manual(today(), 25_000, "BDT");
    draft.origin = "sms";
    draft.trx_id = Some("TRX0FICTION1".into());
    let Saved::Created(first) = expenses::save(draft.clone()).await? else {
        panic!("new")
    };
    let Saved::Duplicate(again) = expenses::save(draft).await? else {
        panic!("a duplicate")
    };
    assert_eq!(first.id, again.id);

    // The same amount from another source a day later only looks like it.
    let mut receipt = Draft::manual(today(), 25_000, "BDT");
    receipt.origin = "receipt";
    receipt.status = "pending";
    let Saved::Created(look_alike) = expenses::save(receipt).await? else {
        panic!("new")
    };
    assert_eq!(look_alike.possible_duplicate_of, Some(first.id));
    Ok(())
}

#[laravel::test]
async fn merging_folds_the_newer_expense_into_the_older(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let mut sms = Draft::manual(today(), 40_000, "BDT");
    sms.origin = "sms";
    sms.trx_id = Some("TRX0FICTION2".into());
    let Saved::Created(older) = expenses::save(sms).await? else {
        panic!("new")
    };
    let mut receipt = Draft::manual(today(), 40_000, "BDT");
    receipt.origin = "receipt";
    receipt.status = "pending";
    receipt.note = Some("Paper receipt".into());
    let Saved::Created(newer) = expenses::save(receipt).await? else {
        panic!("new")
    };

    app.post(format!("/money/{}/merge", newer.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect();
    let newer = Expense::find(newer.id).await?.unwrap();
    let older = Expense::find(older.id).await?.unwrap();
    assert_eq!(newer.status, "discarded");
    assert_eq!(newer.discard_reason.as_deref(), Some("duplicate"));
    assert_eq!(newer.merged_into_id, Some(older.id));
    assert_eq!(older.note.as_deref(), Some("Paper receipt"));
    Ok(())
}

#[laravel::test]
async fn logging_pending_expenses_and_discarding_them(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let transport = category("Transport").await?;
    let mut draft = Draft::manual(today(), 30_000, "BDT");
    draft.status = "pending";
    draft.merchant = Some("Somewhere".into());
    let Saved::Created(pending) = expenses::save(draft).await? else {
        panic!("new")
    };

    app.post(format!("/money/{}/log", pending.id))
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "category_id": transport.id }))
        .await
        .assert_redirect();
    let logged = Expense::find(pending.id).await?.unwrap();
    assert_eq!(logged.status, "logged");
    assert_eq!(logged.category_id, Some(transport.id));

    app.post(format!("/money/{}/log", pending.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_session_has("error", format!("Expense #{} is already logged.", pending.id));

    app.post(format!("/money/{}/discard", pending.id))
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "reason": "not_expense" }))
        .await
        .assert_redirect();
    assert_eq!(Expense::find(pending.id).await?.unwrap().status, "discarded");
    Ok(())
}

#[laravel::test]
async fn a_budget_alert_is_recorded_once_per_threshold(_app: Application) -> laravel::Result<()> {
    let mut food = category("Food & Dining").await?;
    update!(food {
        monthly_budget_minor: Some(100_000)
    })
    .await?;
    for _ in 0..2 {
        let mut draft = Draft::manual(today(), 45_000, "BDT");
        draft.category_id = Some(food.id);
        expenses::save(draft).await?;
    }
    let alerts = BudgetAlert::query().get().await?;
    assert_eq!(alerts.len(), 1, "90% crosses 80 only");
    assert_eq!(alerts[0].threshold, 80);
    let mut draft = Draft::manual(today(), 20_000, "BDT");
    draft.category_id = Some(food.id);
    expenses::save(draft).await?;
    assert_eq!(BudgetAlert::query().count().await?, 2);
    Ok(())
}

#[laravel::test]
async fn the_export_defuses_formulas(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let mut draft = Draft::manual(today(), 10_000, "BDT");
    draft.merchant = Some("=HYPERLINK(\"x\")".into());
    expenses::save(draft).await?;
    let response = app
        .get("/money/export.csv")
        .acting_as(&user)
        .with_session(passed_session())
        .await;
    response.assert_ok();
    let body = response.text();
    assert!(body.starts_with('\u{feff}'));
    assert!(body.contains("\"'=HYPERLINK(\"\"x\"\")\""), "{body}");
    assert!(body.contains(",\"100.00\","));
    Ok(())
}

#[laravel::test]
async fn categories_are_managed_in_settings(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    expenses::categories().await?;
    app.post("/settings/money/categories")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "name": "Garden", "budget": "2,000", "keywords": ["Nursery", " seeds "] }))
        .await
        .assert_redirect();
    let garden = category("Garden").await?;
    assert_eq!(garden.monthly_budget_minor, Some(200_000));
    assert_eq!(garden.keywords.unwrap().0, vec!["nursery", "seeds"]);

    app.post("/settings/money/categories")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "name": "garden" }))
        .await
        .assert_invalid(&["name"]);

    app.post(format!("/settings/money/categories/{}/archive", garden.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect();
    assert!(ExpenseCategory::find(garden.id).await?.unwrap().archived_at.is_some());

    app.get("/settings/money")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Settings/Money");
    Ok(())
}
