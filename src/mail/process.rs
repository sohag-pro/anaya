//! What happens to each new mail, in order: a bank alert goes to Money, then the gate decides
//! now, digest or ignore, then the mail is summarised, then urgent mail alerts at once unless it
//! is quiet hours or alerts are off. Anything not alerted waits for the digest.

use laravel::model::update;
use laravel::queue::{Queueable, job};
use laravel::time::Timestamp;

use super::gate::{self, RuleOutcome};
use super::{clean, expense, otp};
use crate::internet::alerts::owner;
use crate::llm::{self, Purpose};
use crate::models::{Delivery, Expense, MailAccount, MailMessage, Person, Verdict, VerdictSource};
use crate::push::{self, Notification};

pub const SUMMARY_PROMPT: &str = "You summarise one email for a busy engineering lead reading it on their phone. Reply with at most 2 short lines, under 220 characters in total: what this email is about, then what the sender wants from the reader and by when (if anything). Plain text, no greetings, no bullet symbols, no headings, no quotes. Keep names, amounts and dates exactly as written.";

#[derive(Queueable)]
pub struct ProcessMail {
    pub mail_id: u64,
}

#[job(tries = 2, backoff = 10.seconds(), timeout = 5.minutes())]
impl ProcessMail {
    async fn handle(self) -> laravel::Result<()> {
        process(self.mail_id).await
    }
}

pub async fn dispatch(mail_id: u64) -> laravel::Result<()> {
    ProcessMail { mail_id }.dispatch().await?;
    Ok(())
}

/// The sender as the owner reads it: the name, else the address.
pub fn sender(mail: &MailMessage) -> String {
    mail.from_name
        .clone()
        .or_else(|| mail.from_email.clone())
        .unwrap_or_else(|| "Unknown sender".to_owned())
}

fn subject(mail: &MailMessage) -> String {
    mail.subject.clone().unwrap_or_default()
}

fn body(mail: &MailMessage) -> String {
    mail.body_excerpt.clone().unwrap_or_default()
}

async fn send(notification: &Notification) -> laravel::Result<bool> {
    let Some(user) = owner().await? else { return Ok(false) };
    Ok(push::notify(user.id, notification).await > 0)
}

/// The push for urgent mail. The account shows when more than one inbox is linked.
pub fn alert(mail: &MailMessage, person: Option<&Person>, account: Option<&str>) -> Notification {
    let title = match mail.subject.as_deref().filter(|subject| !subject.trim().is_empty()) {
        Some(subject) => subject.chars().take(140).collect::<String>(),
        None => format!("Mail from {}", sender(mail)),
    };
    let mut from = format!("From {}", sender(mail));
    if let Some(person) = person.filter(|person| Some(&person.display_name) != mail.from_name.as_ref()) {
        from.push_str(&format!(" ({})", person.display_name));
    }
    if let Some(account) = account {
        from.push_str(&format!(" · {account}"));
    }
    let body = match mail.summary.as_deref().filter(|summary| !summary.is_empty()) {
        Some(summary) => format!("{from}\n{summary}"),
        None => from,
    };
    Notification::new(title, body, format!("/mail?open={}", mail.id)).tag("mail", mail.id)
}

fn expense_line(expense: &Expense) -> String {
    let amount = format!(
        "{} {}",
        expense.currency,
        crate::money::format_minor(expense.amount_minor, &expense.currency)
    );
    match &expense.merchant {
        Some(merchant) => format!("{amount} at {merchant}"),
        None => amount,
    }
}

fn expense_alert(expense: &Expense) -> Notification {
    Notification::new(
        format!("Spent {}", expense_line(expense)),
        "Read from a bank alert mail. It waits in Money to be logged.",
        format!("/money?focus={}", expense.id),
    )
    .tag("mail", format!("expense-{}", expense.id))
}

/// The local part of the inbox a mail came to, when more than one inbox is linked.
async fn account_tag(mail: &MailMessage) -> laravel::Result<Option<String>> {
    if MailAccount::query().count().await? < 2 {
        return Ok(None);
    }
    Ok(MailAccount::find(mail.mail_account_id)
        .await?
        .map(|account| account.email.split('@').next().unwrap_or_default().to_owned()))
}

/// The gate's verdict for a mail, and who gave it.
async fn judge(
    mail: &MailMessage,
    person: Option<&Person>,
) -> laravel::Result<(Verdict, VerdictSource, Option<f64>, Option<String>)> {
    let subject = subject(mail);
    let body = body(mail);
    let text = format!("{subject}\n{body}");
    let rules = super::rules().await?;
    let vip = match gate::by_rules(
        &rules,
        mail.from_email.as_deref(),
        mail.bulk,
        &text,
        person.is_some_and(|person| person.vip),
    ) {
        RuleOutcome::Ignore(reason) => {
            return Ok((Verdict::Ignore, VerdictSource::Rule, None, Some(reason.to_owned())));
        }
        RuleOutcome::Judge { vip } => vip,
    };
    if otp::extract(&subject, &body, mail.from_name.as_deref(), mail.from_email.as_deref()).is_some() {
        return Ok((Verdict::Now, VerdictSource::Rule, None, None));
    }
    let from = match (&mail.from_name, &mail.from_email) {
        (Some(name), Some(email)) => format!("{name} <{email}>"),
        _ => sender(mail),
    };
    Ok(match gate::ask_model(&from, &subject, &body).await {
        Some((verdict, confidence)) => (gate::floor(verdict, vip), VerdictSource::Model, Some(confidence), None),
        None => (
            gate::floor(gate::fallback(&text), vip),
            VerdictSource::Fallback,
            None,
            None,
        ),
    })
}

/// A short summary: the code for a verification mail, else a model's two lines, else the first
/// lines of the body.
async fn summarise(mail: &MailMessage) -> String {
    let subject = subject(mail);
    let body = body(mail);
    if let Some(code) = otp::extract(&subject, &body, mail.from_name.as_deref(), mail.from_email.as_deref()) {
        return otp::summary(&code, &subject);
    }
    if !body.trim().is_empty() {
        let excerpt: String = body.chars().take(4_000).collect();
        let answer = llm::ask(Purpose::MailSummary)
            .system(SUMMARY_PROMPT)
            .user(format!("From: {}\nSubject: {subject}\n\n{excerpt}", sender(mail)))
            .send()
            .await;
        if let Ok(answer) = answer {
            let text = answer.text.trim().trim_matches('"').trim();
            if !text.is_empty() {
                return text.chars().take(300).collect();
            }
        }
    }
    let lines = clean::first_lines(&body, 220);
    if lines.is_empty() {
        subject.chars().take(220).collect()
    } else {
        lines
    }
}

/// Runs one mail through the steps. A mail already delivered or skipped is left alone.
pub async fn process(mail_id: u64) -> laravel::Result<()> {
    let Some(mut mail) = MailMessage::find(mail_id).await? else {
        return Ok(());
    };
    if mail.delivery != Delivery::Pending {
        return Ok(());
    }
    let alerts = crate::settings::get_bool("mail.alerts").await?;
    let quiet = super::quiet_now().await?;
    let subject = subject(&mail);
    let body = body(&mail);

    if super::config().expenses && mail.verdict.is_none() && expense::looks_like_spend(&format!("{subject}\n{body}")) {
        let zone = crate::settings::timezone().await?;
        if let Some(expense) = expense::hand_off(&subject, &body, crate::expenses::today(&zone)).await? {
            let sent = alerts && !quiet && send(&expense_alert(&expense)).await?;
            update!(mail {
                expense_id: Some(expense.id),
                verdict: Some(Verdict::Digest),
                verdict_source: Some(VerdictSource::Rule),
                rule: Some("Sent to Money".to_owned()),
                summary: Some(format!("A pending expense in Money: {}", expense_line(&expense))),
                delivery: if sent { Delivery::Sent } else { Delivery::Skipped },
                delivered_at: sent.then(Timestamp::now),
            })
            .await?;
            return Ok(());
        }
    }

    let person = match &mail.from_email {
        Some(email) => super::person_for(email).await?,
        None => None,
    };
    let verdict = match mail.verdict {
        Some(verdict) => verdict,
        None => {
            let (verdict, source, confidence, rule) = judge(&mail, person.as_ref()).await?;
            update!(mail {
                person_id: person.as_ref().map(|person| person.id),
                verdict: Some(verdict),
                verdict_source: Some(source),
                confidence: confidence,
                rule: rule,
            })
            .await?;
            verdict
        }
    };
    if verdict == Verdict::Ignore {
        update!(mail {
            delivery: Delivery::Skipped
        })
        .await?;
        return Ok(());
    }
    if mail.summary.is_none() {
        let summary = summarise(&mail).await;
        update!(mail { summary: Some(summary) }).await?;
    }
    if verdict == Verdict::Now && alerts && !quiet {
        let account = account_tag(&mail).await?;
        if send(&alert(&mail, person.as_ref(), account.as_deref())).await? {
            update!(mail {
                delivery: Delivery::Sent,
                delivered_at: Some(Timestamp::now()),
            })
            .await?;
        }
    }
    Ok(())
}
