//! Turns a raw mail into what Mail keeps: the sender, subject and date, a bulk flag, and the
//! body cut down to what the sender wrote, without quoted replies, forwards or signatures.

use std::sync::LazyLock;

use laravel::time::Timestamp;
use mail_parser::MessageParser;
use regex::Regex;

/// A mail as read from the inbox, before it is gated.
#[derive(Debug, Clone, PartialEq)]
pub struct Incoming {
    pub message_id: String,
    pub from_email: Option<String>,
    pub from_name: Option<String>,
    pub subject: Option<String>,
    pub received_at: Timestamp,
    pub body: String,
    pub bulk: bool,
}

static WROTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^on\b.{4,200}\bwrote:?$").expect("valid regex"));
static ORIGINAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^-{2,}\s*(original message|forwarded message)\s*-{2,}$").expect("valid regex"));

/// The part of a body the sender wrote, up to `max` characters. Reading stops at a signature
/// delimiter, an "On … wrote:" line, an original or forwarded message marker, or a `From:` line
/// after a blank line. Quoted `>` lines are dropped and runs of blank lines collapse to one.
pub fn clean_body(text: &str, max: usize) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut kept: Vec<&str> = Vec::new();
    let mut blank_before = false;
    for raw in text.lines() {
        let line = raw.trim_end();
        let trimmed = line.trim();
        if trimmed == "--"
            || WROTE.is_match(trimmed)
            || ORIGINAL.is_match(trimmed)
            || (blank_before && trimmed.starts_with("From:"))
        {
            break;
        }
        if trimmed.starts_with('>') {
            continue;
        }
        if trimmed.is_empty() {
            if !blank_before && !kept.is_empty() {
                kept.push("");
            }
            blank_before = true;
            continue;
        }
        blank_before = false;
        kept.push(trimmed);
    }
    let joined = kept.join("\n");
    let joined = joined.trim();
    if joined.chars().count() > max {
        joined.chars().take(max).collect::<String>().trim_end().to_owned()
    } else {
        joined.to_owned()
    }
}

/// Mailing lists and bulk senders mark themselves with these headers.
pub fn is_bulk(list_unsubscribe: bool, list_id: bool, precedence: Option<&str>) -> bool {
    list_unsubscribe
        || list_id
        || precedence
            .is_some_and(|value| matches!(value.trim().to_ascii_lowercase().as_str(), "bulk" | "list" | "junk"))
}

fn header_text(message: &mail_parser::Message, name: &str) -> Option<String> {
    message
        .headers()
        .get(name)
        .map(|header| String::from_utf8_lossy(header.raw_value()).trim().to_owned())
}

/// Reads a raw RFC 5322 mail. `fallback_id` names it when the mail has no Message-ID.
pub fn parse(bytes: &[u8], fallback_id: &str, body_chars: usize) -> Incoming {
    let Some(message) = MessageParser::new().parse(bytes) else {
        return Incoming {
            message_id: fallback_id.to_owned(),
            from_email: None,
            from_name: None,
            subject: None,
            received_at: Timestamp::now(),
            body: String::new(),
            bulk: false,
        };
    };
    let from = message.from().and_then(|list| list.first());
    let from_email = from
        .and_then(|mailbox| mailbox.address())
        .map(|address| address.trim().to_lowercase())
        .filter(|address| address.contains('@'));
    let from_name = from
        .and_then(|mailbox| mailbox.name())
        .map(|name| name.trim().trim_matches('"').trim().to_owned())
        .filter(|name| !name.is_empty());
    let message_id = message
        .message_id()
        .map(|id| id.trim().trim_matches(['<', '>']).to_owned())
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| fallback_id.to_owned());
    let received_at = message
        .date()
        .and_then(|date| Timestamp::from_second(date.to_timestamp()).ok())
        .filter(|at| *at <= Timestamp::now())
        .unwrap_or_else(Timestamp::now);
    let body = message.body_text(0).map(|text| text.into_owned()).unwrap_or_default();
    let bulk = is_bulk(
        message.headers().contains("List-Unsubscribe"),
        message.headers().contains("List-Id"),
        header_text(&message, "Precedence").as_deref(),
    );
    Incoming {
        message_id: message_id.chars().take(191).collect(),
        from_email,
        from_name,
        subject: message
            .subject()
            .map(|subject| subject.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|subject| !subject.is_empty())
            .map(|subject| subject.chars().take(500).collect()),
        received_at,
        body: clean_body(&body, body_chars),
        bulk,
    }
}

/// The first lines of a body, up to about `max` characters, for when no model can summarise it.
pub fn first_lines(body: &str, max: usize) -> String {
    let mut out = String::new();
    for line in body.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let next = if out.is_empty() {
            line.to_owned()
        } else {
            format!("{out}\n{line}")
        };
        if next.chars().count() > max {
            if out.is_empty() {
                let cut: String = line.chars().take(max.saturating_sub(1)).collect();
                return format!("{}…", cut.trim_end());
            }
            break;
        }
        out = next;
        if out.lines().count() == 2 {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_replies_and_signatures_are_cut() {
        let body = "Hi,\r\n\r\n\r\nCan you send the report by Friday?\r\n> old quoted line\r\nThanks\r\n--\r\nSam\r\nSample Co";
        assert_eq!(
            clean_body(body, 6000),
            "Hi,\n\nCan you send the report by Friday?\nThanks"
        );

        let reply = "Sounds good.\n\nOn Mon, 3 Nov 2026 at 10:00, Sam <sam@example.com> wrote:\n> earlier";
        assert_eq!(clean_body(reply, 6000), "Sounds good.");

        let forward = "See below.\n---------- Forwarded message ---------\nFrom: someone";
        assert_eq!(clean_body(forward, 6000), "See below.");

        let outlook = "Yes.\n\nFrom: Sam\nSent: Monday";
        assert_eq!(clean_body(outlook, 6000), "Yes.");

        let original = "Noted\n-----Original Message-----\nold";
        assert_eq!(clean_body(original, 6000), "Noted");
    }

    #[test]
    fn a_from_line_without_a_blank_line_before_it_stays() {
        assert_eq!(clean_body("Note\nFrom: the desk", 6000), "Note\nFrom: the desk");
    }

    #[test]
    fn bodies_are_capped() {
        assert_eq!(clean_body("abcdef", 3), "abc");
    }

    #[test]
    fn bulk_headers_mark_bulk_mail() {
        assert!(is_bulk(true, false, None));
        assert!(is_bulk(false, true, None));
        assert!(is_bulk(false, false, Some(" Bulk ")));
        assert!(!is_bulk(false, false, Some("first-class")));
    }

    #[test]
    fn a_raw_mail_is_read() {
        let raw = b"From: \"Sample Bank\" <Alerts@Bank.Example>\r\nSubject: Card  used\r\nMessage-ID: <abc@bank.example>\r\nDate: Tue, 03 Nov 2026 10:00:00 +0000\r\nList-Unsubscribe: <mailto:u@bank.example>\r\n\r\nYour card was used.\r\n-- \r\nSample Bank\r\n";
        let mail = parse(raw, "fallback", 6000);
        assert_eq!(mail.message_id, "abc@bank.example");
        assert_eq!(mail.from_email.as_deref(), Some("alerts@bank.example"));
        assert_eq!(mail.from_name.as_deref(), Some("Sample Bank"));
        assert_eq!(mail.subject.as_deref(), Some("Card used"));
        assert_eq!(mail.body, "Your card was used.");
        assert!(mail.bulk);
        assert_eq!(mail.received_at.as_second(), 1_793_700_000);
    }

    #[test]
    fn a_mail_without_an_id_gets_the_fallback() {
        let mail = parse(b"Subject: Hi\r\n\r\nHello", "7.42@inbox", 6000);
        assert_eq!(mail.message_id, "7.42@inbox");
        assert!(!mail.bulk);
    }

    #[test]
    fn first_lines_keep_two_short_lines() {
        assert_eq!(
            first_lines("Hello there\n\nPlease review\nThird", 220),
            "Hello there\nPlease review"
        );
        assert_eq!(first_lines(&"x".repeat(300), 10), "xxxxxxxxx…");
    }
}
