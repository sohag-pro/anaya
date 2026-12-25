//! Sample Money data for development and screenshots: `anaya db:seed money`. Fictional
//! merchants and amounts across this month and last, with budgets and a few expenses waiting.

use laravel::db::seeder;
use laravel::model::update;
use laravel::time::ToSpan;

use crate::expenses::{self, Draft};
use crate::models::ExpenseCategory;

/// (days ago, merchant, amount in taka, category, logged)
const SPENDS: &[(i64, &str, i64, &str, bool)] = &[
    (0, "Corner Cafe", 450, "Food & Dining", true),
    (1, "Green Grocer", 2_380, "Groceries", true),
    (1, "City Ride", 320, "Transport", true),
    (2, "Sample Clinic", 1_500, "Health", true),
    (3, "Riverside Bistro", 2_150, "Food & Dining", true),
    (4, "Power Prepaid", 1_000, "Bills & Utilities", true),
    (5, "Fresh Mart", 3_120, "Groceries", true),
    (6, "Book Nook", 890, "Education", true),
    (8, "Streaming Plus", 1_100, "Subscriptions", true),
    (9, "Noodle House", 1_640, "Food & Dining", true),
    (11, "Fuel Station 12", 4_500, "Transport", true),
    (13, "Home Rent", 25_000, "Rent", true),
    (33, "Riverside Bistro", 1_980, "Food & Dining", true),
    (35, "Fresh Mart", 2_870, "Groceries", true),
    (38, "Fuel Station 12", 4_200, "Transport", true),
    (0, "Sunrise Bakery", 260, "", false),
    (0, "Metro Pharmacy", 740, "Health", false),
];

#[seeder]
pub async fn money() -> laravel::Result<()> {
    expenses::seed().await?;
    let categories = ExpenseCategory::query().get().await?;
    let find = |name: &str| {
        categories
            .iter()
            .find(|category| category.name == name)
            .map(|category| category.id)
    };
    for (name, budget) in [
        ("Food & Dining", 8_000),
        ("Groceries", 9_000),
        ("Transport", 10_000),
        ("Health", 3_000),
    ] {
        if let Some(mut category) = categories.iter().find(|category| category.name == name).cloned() {
            update!(category {
                monthly_budget_minor: Some(budget * 100)
            })
            .await?;
        }
    }
    let zone = crate::settings::timezone().await?;
    let today = expenses::today(&zone);
    for (ago, merchant, taka, category, logged) in SPENDS {
        let day = today.saturating_sub((*ago).days());
        let mut draft = Draft::manual(day, taka * 100, "BDT");
        draft.merchant = Some((*merchant).to_owned());
        draft.category_id = find(category);
        if !logged {
            draft.status = "pending";
            draft.origin = "sms";
            draft.source_text = Some(format!(
                "BDT {taka}.00 purchased at {} (SAMPLE)",
                merchant.to_uppercase()
            ));
        }
        expenses::save(draft).await?;
    }
    Ok(())
}
