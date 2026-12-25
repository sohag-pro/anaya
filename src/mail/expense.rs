//! Bank and card alert mail becomes a pending expense in Money instead of a mail alert. The
//! SMS templates read it first; a free model reads what they can't, and its amount must appear
//! in the mail.

use std::sync::LazyLock;

use laravel::time::civil::Date;
use regex::Regex;
use serde::Deserialize;

use crate::expenses::{self, Draft, Saved};
use crate::llm::{self, Purpose};
use crate::models::Expense;
use crate::money::{self, Kind, Parsed};

static AMOUNT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:\b(?:bdt|tk\.?|taka|usd|eur|gbp|inr)|[৳$€£₹])\s?\d[\d,]*(?:\.\d+)?|\b\d[\d,]*(?:\.\d+)?\s?(?:bdt|tk|taka|usd|eur|gbp|inr)\b")
        .expect("valid regex")
});
static DEBIT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(transaction|purchased?|debited|spent|paid|payment|withdrawn|withdrawal|charged)\b")
        .expect("valid regex")
});
static NOT_SPEND: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(otp|one[- ]time password|credited|deposit(?:ed)?|refund(?:ed)?|cashback|statement|reversal)\b")
        .expect("valid regex")
});

/// Whether a mail reads like money leaving an account: an amount with a currency, a debit word,
/// and none of the words for codes, credits, refunds or statements.
pub fn looks_like_spend(text: &str) -> bool {
    AMOUNT.is_match(text) && DEBIT.is_match(text) && !NOT_SPEND.is_match(text)
}

/// What the SMS templates read from the mail.
pub fn read_with_templates(text: &str, today: Date) -> Option<Parsed> {
    money::scan(text, today).found.into_iter().next()
}

#[derive(Debug, Deserialize)]
struct ModelSpend {
    amount: Option<String>,
    currency: Option<String>,
    merchant: Option<String>,
    kind: Option<String>,
}

/// A spend a model read: the amount in minor units, the currency, merchant and kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spend {
    pub amount_minor: i64,
    pub currency: String,
    pub merchant: Option<String>,
    pub kind: &'static str,
}

/// Checks a model's answer against the mail: the amount must be written in it.
pub fn read_model_answer(answer: &str, text: &str) -> Option<Spend> {
    let found: ModelSpend = llm::parse_json(answer)?;
    let amount = found.amount?.trim().to_owned();
    let currency = found
        .currency
        .map(|currency| currency.trim().to_uppercase())
        .filter(|currency| currency.len() == 3 && currency.chars().all(|c| c.is_ascii_alphabetic()))
        .unwrap_or_else(|| money::BASE_CURRENCY.to_owned());
    let minor = money::parse_amount(&amount, &currency)?;
    let digits = |value: &str| value.chars().filter(char::is_ascii_digit).collect::<String>();
    let whole = digits(amount.split('.').next().unwrap_or_default());
    if whole.is_empty() || !digits(text).contains(&whole) {
        return None;
    }
    let kind = match found.kind.as_deref().map(str::trim) {
        Some("bill") => "bill",
        Some("withdrawal") => "withdrawal",
        _ => "purchase",
    };
    Some(Spend {
        amount_minor: minor,
        currency,
        merchant: found
            .merchant
            .map(|merchant| merchant.trim().to_owned())
            .filter(|merchant| !merchant.is_empty()),
        kind,
    })
}

const SYSTEM: &str = "You read one bank or card alert email. Report the money that left the account. Answer as {\"amount\": \"450.00\", \"currency\": \"BDT\", \"merchant\": \"name or null\", \"kind\": \"purchase\" | \"bill\" | \"withdrawal\"}. Copy the amount exactly as written. If no money left the account, answer {\"amount\": null}.";

async fn ask_model(text: &str) -> Option<Spend> {
    let excerpt: String = text.chars().take(3_000).collect();
    let answer = llm::ask(Purpose::MailExpense)
        .system(SYSTEM)
        .user(excerpt)
        .json()
        .send()
        .await
        .ok()?;
    read_model_answer(&answer.text, text)
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Purchase => "purchase",
        Kind::Bill => "bill",
        Kind::Withdrawal => "withdrawal",
    }
}

fn mail_draft(today: Date, amount_minor: i64, currency: &str, source_text: String) -> Draft {
    let mut draft = Draft::manual(today, amount_minor, currency);
    draft.status = "pending";
    draft.origin = "email";
    draft.channel = "mail";
    draft.source_text = Some(source_text);
    draft
}

/// Saves the spend in a mail as a pending expense. None when nothing in it could be read.
/// A transaction Money already holds comes back as the earlier expense.
pub async fn hand_off(subject: &str, body: &str, today: Date) -> laravel::Result<Option<Expense>> {
    let text = format!("{subject}\n\n{body}");
    let draft = if let Some(parsed) = read_with_templates(body, today) {
        let mut draft = mail_draft(parsed.date, parsed.amount_minor, &parsed.currency, parsed.text.clone());
        draft.kind = kind_name(parsed.kind).to_owned();
        draft.spent_time = parsed.time;
        draft.merchant = parsed.merchant.clone();
        draft.fee_bdt_minor = parsed.fee_minor;
        draft.parser = Some(parsed.template.to_owned());
        let kind = if parsed.issuer.eq_ignore_ascii_case("bkash") {
            "wallet"
        } else {
            "card"
        };
        let mask = parsed.card_mask.clone().unwrap_or_default();
        draft.payment_source_id = Some(expenses::source_for(&parsed.issuer, &mask, kind).await?.id);
        if parsed.trx_id.is_none() {
            draft.dedupe_hash = Some(money::dedupe_hash(
                &parsed.issuer,
                parsed.card_mask.as_deref(),
                parsed.amount_minor,
                &parsed.currency,
                parsed.date,
                parsed.time,
                &parsed.text,
            ));
        }
        draft.trx_id = parsed.trx_id;
        draft
    } else if let Some(spend) = ask_model(&money::redact(&text)).await {
        let mut draft = mail_draft(today, spend.amount_minor, &spend.currency, money::redact(&text));
        draft.kind = spend.kind.to_owned();
        draft.merchant = spend.merchant;
        draft.parser = Some("model".to_owned());
        draft
    } else {
        return Ok(None);
    };
    Ok(Some(match expenses::save(draft).await? {
        Saved::Created(expense) | Saved::Duplicate(expense) => expense,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spends_are_told_from_codes_and_credits() {
        assert!(looks_like_spend("BDT 450.00 purchased at SAMPLE CAFE"));
        assert!(looks_like_spend("You paid $12.50 to Sample Store"));
        assert!(looks_like_spend("Tk 1,200 was debited from your account"));
        assert!(!looks_like_spend("BDT 5,000.00 credited to your account"));
        assert!(!looks_like_spend("Your OTP for the payment of BDT 450 is 1234"));
        assert!(!looks_like_spend("Your statement is ready: payment due BDT 3,000"));
        assert!(!looks_like_spend("Your purchase has shipped"), "no amount");
    }

    #[test]
    fn a_model_amount_must_be_in_the_mail() {
        let mail = "Your card was charged USD 12.50 at Sample Store.";
        assert_eq!(
            read_model_answer(
                r#"{"amount": "12.50", "currency": "usd", "merchant": "Sample Store"}"#,
                mail
            ),
            Some(Spend {
                amount_minor: 1_250,
                currency: "USD".into(),
                merchant: Some("Sample Store".into()),
                kind: "purchase",
            })
        );
        assert_eq!(
            read_model_answer(r#"{"amount": "99.00", "currency": "USD"}"#, mail),
            None
        );
        assert_eq!(read_model_answer(r#"{"amount": null}"#, mail), None);
    }
}
