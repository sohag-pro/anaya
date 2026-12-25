//! The digest: one push at each of the owner's digest hours listing mail worth knowing that
//! hasn't reached them, newest first. Listed mail is marked digested.

use laravel::time::{Timestamp, ToSpan};

use super::process::sender;
use crate::internet::alerts::owner;
use crate::models::{Delivery, MailMessage, Verdict};
use crate::push::{self, Notification};

/// The hours in a setting such as "8, 11, 14, 17, 20", sorted, without repeats or bad values.
pub fn parse_hours(text: &str) -> Vec<i8> {
    let mut hours: Vec<i8> = text
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|part| part.parse::<i8>().ok())
        .filter(|hour| (0..24).contains(hour))
        .collect();
    hours.sort_unstable();
    hours.dedup();
    hours
}

/// Mail a digest lists: pending, worth knowing, received since `since`, newest first.
pub async fn candidates(since: Timestamp) -> laravel::Result<Vec<MailMessage>> {
    MailMessage::query()
        .filter(MailMessage::delivery.eq(Delivery::Pending))
        .filter(MailMessage::verdict.is_in([Verdict::Now, Verdict::Digest]))
        .filter(MailMessage::received_at.gt(since))
        .order_by(MailMessage::received_at.desc())
        .order_by(MailMessage::id.desc())
        .get()
        .await
}

fn line(mail: &MailMessage) -> String {
    let subject = mail
        .subject
        .as_deref()
        .filter(|subject| !subject.trim().is_empty())
        .unwrap_or("(no subject)");
    let subject: String = subject.chars().take(80).collect();
    format!("{subject} · {}", sender(mail))
}

/// The digest push: a count, then up to `max` subjects and "and n more".
pub fn notification(mails: &[MailMessage], max: usize) -> Notification {
    let count = mails.len();
    let max = max.max(1);
    let mut lines: Vec<String> = mails.iter().take(max).map(line).collect();
    if count > max {
        lines.push(format!("and {} more", count - max));
    }
    let title = if count == 1 {
        "1 mail worth a look".to_owned()
    } else {
        format!("{count} mails worth a look")
    };
    Notification::new(title, lines.join("\n"), "/mail?v=pending").tag("mail", "digest")
}

/// Sends the digest when it is one of the owner's digest hours, or always when `force` is set.
/// Skipped when alerts are off, in quiet hours, or when nothing waits. Returns how many mails it
/// listed.
pub async fn run(force: bool) -> laravel::Result<usize> {
    if !crate::settings::get_bool("mail.alerts").await? {
        return Ok(0);
    }
    if !force {
        let hours = parse_hours(&crate::settings::get_str("mail.digest_hours").await?);
        if !hours.contains(&super::local_hour().await?) || super::quiet_now().await? {
            return Ok(0);
        }
    }
    let since = Timestamp::now() - super::config().digest_lookback_hours.max(1).hours();
    let mails = candidates(since).await?;
    let Some(user) = owner().await? else { return Ok(0) };
    if mails.is_empty() || push::notify(user.id, &notification(&mails, super::config().digest_max)).await == 0 {
        return Ok(0);
    }
    let ids: Vec<u64> = mails.iter().map(|mail| mail.id).collect();
    MailMessage::query()
        .filter(MailMessage::id.is_in(ids))
        .update()
        .delivery(Delivery::Digested)
        .delivered_at(Some(Timestamp::now()))
        .await?;
    Ok(mails.len())
}

#[cfg(test)]
mod tests {
    use super::parse_hours;

    #[test]
    fn digest_hours_are_read_leniently() {
        assert_eq!(parse_hours("8, 11, 14, 17, 20"), vec![8, 11, 14, 17, 20]);
        assert_eq!(parse_hours("20 8 8 25 -1"), vec![1, 8, 20]);
        assert_eq!(parse_hours(""), Vec::<i8>::new());
    }
}
