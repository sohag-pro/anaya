//! Routing, in order: a bank expense, then a one-time code, then ignored. Each SMS routes once;
//! a row that already left `pending` is skipped, except a code whose delivery did not finish.

use laravel::db::Json;
use laravel::model::update;

use super::otp;
use crate::expenses::{self, Draft, Saved};
use crate::internet::alerts::owner;
use crate::models::{SmsClass, SmsMessage, SmsOutcome};
use crate::money::{self, BASE_CURRENCY, Kind, Parsed};
use crate::push::{self, Notification};

/// Whether this row still has routing to do.
fn unfinished(message: &SmsMessage) -> bool {
    match message.classification {
        SmsClass::Pending => true,
        SmsClass::Otp => message.routing().otp_delivery.is_none(),
        _ => false,
    }
}

async fn save(message: &mut SmsMessage, class: SmsClass, outcome: SmsOutcome) -> laravel::Result<()> {
    update!(message {
        classification: class,
        outcome: Some(Json(outcome)),
    })
    .await?;
    Ok(())
}

/// Routes one SMS and returns where it went.
pub async fn route(mut message: SmsMessage) -> laravel::Result<SmsClass> {
    if !unfinished(&message) {
        return Ok(message.classification);
    }
    let body = message.body.to_string();
    if message.classification == SmsClass::Pending {
        let zone = crate::settings::timezone().await?;
        let scan = money::scan(&body, expenses::today(&zone));
        if !scan.found.is_empty() {
            let mut ids = Vec::new();
            for parsed in &scan.found {
                ids.push(save_expense(parsed).await?);
            }
            let outcome = SmsOutcome {
                expense_ids: ids,
                ..SmsOutcome::default()
            };
            save(&mut message, SmsClass::Expense, outcome).await?;
            return Ok(SmsClass::Expense);
        }
        if !scan.leftovers.is_empty() {
            // A bank SMS no template could read. Never sent on to a model.
            let outcome = SmsOutcome {
                recognized_unparsed: true,
                ..SmsOutcome::default()
            };
            save(&mut message, SmsClass::Ignored, outcome).await?;
            return Ok(SmsClass::Ignored);
        }
    }
    if let Some(code) = otp::detect(&body) {
        deliver_code(&mut message, &code).await?;
        return Ok(SmsClass::Otp);
    }
    if file_important(&message).await? {
        return Ok(SmsClass::Important);
    }
    save(&mut message, SmsClass::Ignored, SmsOutcome::default()).await?;
    Ok(SmsClass::Ignored)
}

/// The payment source kind an SMS points to: a card, a bank account, or a wallet with no mask.
fn source_kind(parsed: &Parsed) -> &'static str {
    match (&parsed.card_mask, parsed.kind) {
        (Some(_), Kind::Withdrawal) => "account",
        (Some(_), _) => "card",
        (None, _) => "wallet",
    }
}

/// The pending expense for one parsed SMS, or the one it duplicates.
async fn save_expense(parsed: &Parsed) -> laravel::Result<u64> {
    let mask = parsed.card_mask.as_deref();
    let source = expenses::source_for(&parsed.issuer, mask.unwrap_or(""), source_kind(parsed)).await?;
    let kind = match parsed.kind {
        Kind::Purchase => "purchase",
        Kind::Bill => "bill",
        Kind::Withdrawal => "withdrawal",
    };
    let bdt = parsed.currency == BASE_CURRENCY;
    let draft = Draft {
        status: "pending",
        kind: kind.into(),
        origin: "sms",
        channel: "sms",
        spent_on: parsed.date,
        spent_time: parsed.time,
        merchant: parsed.merchant.clone(),
        amount_minor: parsed.amount_minor,
        currency: parsed.currency.clone(),
        amount_bdt_minor: bdt.then_some(parsed.amount_minor),
        fee_bdt_minor: if bdt { parsed.fee_minor } else { 0 },
        category_id: None,
        tags: Vec::new(),
        payment_source_id: Some(source.id),
        note_id: None,
        note: None,
        source_text: Some(parsed.text.clone()),
        batch_key: None,
        parser: Some(parsed.template.to_owned()),
        trx_id: parsed.trx_id.clone(),
        dedupe_hash: Some(money::dedupe_hash(
            &parsed.issuer,
            mask,
            parsed.amount_minor,
            &parsed.currency,
            parsed.date,
            parsed.time,
            &parsed.text,
        )),
    };
    Ok(match expenses::save(draft).await? {
        Saved::Created(expense) | Saved::Duplicate(expense) => expense.id,
    })
}

/// The push for a code: the code up front so it reads from the lock screen.
pub fn code_notification(message: &SmsMessage, code: &str) -> Notification {
    let sender = message.sender.as_deref().unwrap_or("Unknown sender");
    Notification::new(format!("Code {code}"), format!("{sender}, tap to view"), "/sms")
        .tag("sms-otp", message.id)
        .urgent()
}

/// Delivers a code, one leg at a time. The push result is saved before any later leg, so a
/// retried job never pushes twice.
async fn deliver_code(message: &mut SmsMessage, code: &str) -> laravel::Result<()> {
    let mut outcome = message.routing();
    if !crate::settings::get_bool("sms.otp_push").await? {
        outcome.otp_delivery = Some("disabled".into());
        return save(message, SmsClass::Otp, outcome).await;
    }
    if outcome.web_push_sent.is_none() {
        let sent = match owner().await? {
            Some(user) => push::notify(user.id, &code_notification(message, code)).await > 0,
            None => false,
        };
        outcome.web_push_sent = Some(sent);
        save(message, SmsClass::Otp, outcome.clone()).await?;
    }
    deliver_elsewhere(message, code).await?;
    let pushed = outcome.web_push_sent == Some(true);
    outcome.otp_delivery = Some(if pushed { "push" } else { "no_browsers" }.into());
    save(message, SmsClass::Otp, outcome).await
}

/// Further delivery legs for a code. None yet: WhatsApp delivery arrives with its module.
async fn deliver_elsewhere(_message: &SmsMessage, _code: &str) -> laravel::Result<()> {
    Ok(())
}

/// Files an SMS worth remembering as a note. Off until the model check and Notes filing for SMS
/// arrive with their module, so nothing is filed.
async fn file_important(_message: &SmsMessage) -> laravel::Result<bool> {
    Ok(false)
}

#[cfg(test)]
mod tests {
    use laravel::time::civil::date;

    use super::*;

    fn parsed(mask: Option<&str>, kind: Kind) -> Parsed {
        Parsed {
            template: "t",
            issuer: "Bank".into(),
            kind,
            amount_minor: 100,
            currency: "BDT".into(),
            merchant: None,
            date: date(2026, 12, 1),
            time: None,
            trx_id: None,
            card_mask: mask.map(str::to_owned),
            fee_minor: 0,
            text: String::new(),
        }
    }

    #[test]
    fn a_mask_makes_a_card_or_an_account() {
        assert_eq!(source_kind(&parsed(Some("4xx***1xx"), Kind::Purchase)), "card");
        assert_eq!(source_kind(&parsed(Some("12xx34"), Kind::Withdrawal)), "account");
        assert_eq!(source_kind(&parsed(None, Kind::Bill)), "wallet");
    }
}
