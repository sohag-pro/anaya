//! Mail: reads the owner's inboxes over IMAP, gates each new mail, and raises what matters.
//! Urgent mail alerts at once outside quiet hours; the rest waits for a digest at the hours the
//! owner picked. Bank alert mail becomes a pending expense in Money.

pub mod actions;
pub mod clean;
pub mod digest;
pub mod expense;
pub mod gate;
pub mod imap;
pub mod otp;
pub mod process;

use laravel::db;
use laravel::model::{create, update};
use laravel::time::{Timestamp, ToSpan};

use crate::config::mail::Mail;
use crate::models::{Delivery, MailAccount, MailMessage, MailRule, Person, RuleKind, Verdict};
use imap::{Cursor, Imap, Login};

pub const GMAIL_HOST: &str = "imap.gmail.com";
pub const GMAIL_PORT: i32 = 993;

pub fn config() -> Mail {
    laravel::config().section::<Mail>().clone()
}

/// The sidebar badge: urgent mail that hasn't reached the owner yet.
pub async fn badge() -> laravel::Result<u64> {
    MailMessage::query()
        .filter(MailMessage::delivery.eq(Delivery::Pending))
        .filter(MailMessage::verdict.eq(Verdict::Now))
        .count()
        .await
}

/// Whether `hour` falls in quiet hours from `from` until `to`, wrapping past midnight.
pub fn is_quiet(hour: i8, from: i8, to: i8) -> bool {
    match from.cmp(&to) {
        std::cmp::Ordering::Less => (from..to).contains(&hour),
        std::cmp::Ordering::Greater => hour >= from || hour < to,
        std::cmp::Ordering::Equal => false,
    }
}

/// The owner's hour of the day right now.
pub async fn local_hour() -> laravel::Result<i8> {
    let zone = crate::settings::timezone().await?;
    Ok(Timestamp::now().to_zoned_datetime(zone).hour())
}

pub async fn quiet_now() -> laravel::Result<bool> {
    let from = crate::settings::get_int("mail.quiet_from").await? as i8;
    let to = crate::settings::get_int("mail.quiet_to").await? as i8;
    Ok(is_quiet(local_hour().await?, from, to))
}

/// Every mute and VIP rule.
pub async fn rules() -> laravel::Result<Vec<(RuleKind, String)>> {
    Ok(MailRule::query()
        .get()
        .await?
        .into_iter()
        .map(|rule| (rule.kind, rule.pattern))
        .collect())
}

/// Adds a rule unless it is already there. Returns whether it was new.
pub async fn add_rule(kind: RuleKind, pattern: &str) -> laravel::Result<bool> {
    let exists = MailRule::query()
        .filter(MailRule::kind.eq(kind))
        .filter(MailRule::pattern.eq(pattern))
        .count()
        .await?
        > 0;
    if exists {
        return Ok(false);
    }
    create!(MailRule {
        kind: kind,
        pattern: pattern.to_owned(),
    })
    .await?;
    Ok(true)
}

/// The person in People whose email channel is this address.
pub async fn person_for(email: &str) -> laravel::Result<Option<Person>> {
    let email = email.trim().to_lowercase();
    let rows = db::query!(
        "SELECT p.id FROM people p JOIN person_channels c ON c.person_id = p.id
         WHERE c.kind = 'email' AND lower(c.value) = {email} AND p.deleted_at IS NULL
         ORDER BY p.vip DESC, p.id LIMIT 1"
    )
    .select()
    .await?;
    match rows.first().and_then(|row| row.try_get::<i64>("id").ok()) {
        Some(id) => Person::find(id as u64).await,
        None => Ok(None),
    }
}

fn cursor(account: &MailAccount) -> Cursor {
    Cursor {
        uid_validity: account.uid_validity.and_then(|value| u32::try_from(value).ok()),
        last_uid: account.last_uid.and_then(|value| u32::try_from(value).ok()),
    }
}

/// Whether an account's interval has passed since it was last checked.
pub fn due(account: &MailAccount, now: Timestamp) -> bool {
    match account.last_checked_at {
        None => true,
        Some(at) => now.as_second() - at.as_second() >= i64::from(account.poll_seconds.max(10)) - 1,
    }
}

/// Reads one inbox: new mail above the last UID becomes rows, each processed by a queued job.
/// A failure is saved on the account. Returns how many new mails were stored.
pub async fn poll_account(imap: &dyn Imap, account: &mut MailAccount) -> laravel::Result<usize> {
    let config = config();
    let fetched = imap
        .fetch(&Login::of(account), cursor(account), config.per_poll.max(1))
        .await;
    let fetched = match fetched {
        Ok(fetched) => fetched,
        Err(error) => {
            update!(account {
                last_checked_at: Some(Timestamp::now()),
                last_error: Some(error.chars().take(500).collect::<String>()),
            })
            .await?;
            return Ok(0);
        }
    };
    let validity = fetched.cursor.uid_validity.unwrap_or(0);
    let mut stored = 0;
    for raw in &fetched.mails {
        let fallback = format!("{validity}.{}@{}", raw.uid, account.id);
        let incoming = clean::parse(&raw.bytes, &fallback, config.body_chars);
        let exists = MailMessage::query()
            .filter(MailMessage::mail_account_id.eq(account.id))
            .filter(MailMessage::message_id.eq(incoming.message_id.as_str()))
            .count()
            .await?
            > 0;
        if exists {
            continue;
        }
        let message = create!(MailMessage {
            mail_account_id: account.id,
            uid: i64::from(raw.uid),
            message_id: incoming.message_id,
            from_email: incoming.from_email,
            from_name: incoming.from_name,
            subject: incoming.subject,
            received_at: incoming.received_at,
            body_excerpt: Some(incoming.body).filter(|body| !body.is_empty()),
            bulk: incoming.bulk,
            delivery: Delivery::Pending,
        })
        .await?;
        process::dispatch(message.id).await?;
        stored += 1;
    }
    update!(account {
        uid_validity: fetched.cursor.uid_validity.map(i64::from),
        last_uid: fetched.cursor.last_uid.map(i64::from),
        last_checked_at: Some(Timestamp::now()),
        last_error: None::<String>,
    })
    .await?;
    Ok(stored)
}

/// Polls every enabled account whose interval has passed. Returns how many new mails came in.
pub async fn poll() -> laravel::Result<usize> {
    let accounts = MailAccount::query()
        .filter(MailAccount::enabled.eq(true))
        .order_by(MailAccount::id)
        .get()
        .await?;
    let now = Timestamp::now();
    let due: Vec<MailAccount> = accounts.into_iter().filter(|account| due(account, now)).collect();
    if due.is_empty() {
        return Ok(0);
    }
    let imap = laravel::resolve::<dyn Imap>().await?;
    let mut total = 0;
    for mut account in due {
        total += poll_account(&*imap, &mut account).await?;
    }
    Ok(total)
}

/// Deletes mail older than the retention window.
pub async fn prune() -> laravel::Result<u64> {
    let cutoff = Timestamp::now() - (config().retention_days.max(1) * 24).hours();
    MailMessage::query()
        .filter(MailMessage::received_at.lt(cutoff))
        .delete()
        .await
}

#[cfg(test)]
mod tests {
    use super::is_quiet;

    #[test]
    fn quiet_hours_wrap_past_midnight() {
        assert!(is_quiet(23, 23, 8));
        assert!(is_quiet(2, 23, 8));
        assert!(!is_quiet(8, 23, 8));
        assert!(!is_quiet(14, 23, 8));
        assert!(is_quiet(13, 12, 14));
        assert!(!is_quiet(14, 12, 14));
        assert!(!is_quiet(3, 5, 5), "the same hour twice means never quiet");
    }
}
