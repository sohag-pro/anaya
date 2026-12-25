//! The dedupe hash for SMS without a transaction id, so the same SMS arriving through two
//! channels collides.

use laravel::time::civil::{Date, Time};
use sha2::{Digest, Sha256};

/// `sha256(issuer|mask|amount|currency|date|time|text)` as lowercase hex. The issuer and
/// currency are uppercased, the date is `YYYY-MM-DD`, the time `HH:MM` (empty when unknown),
/// and the redacted text is lowercased with whitespace collapsed, so line breaks and
/// spacing from different channels do not matter.
pub fn dedupe_hash(
    issuer: &str,
    mask: Option<&str>,
    amount_minor: i64,
    currency: &str,
    date: Date,
    time: Option<Time>,
    redacted_text: &str,
) -> String {
    let time = time.map(|time| time.strftime("%H:%M").to_string()).unwrap_or_default();
    let text = redacted_text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let key = format!(
        "{}|{}|{amount_minor}|{}|{}|{time}|{text}",
        issuer.trim().to_uppercase(),
        mask.unwrap_or_default().trim(),
        currency.trim().to_uppercase(),
        date.strftime("%Y-%m-%d"),
    );
    hex::encode(Sha256::digest(key.as_bytes()))
}

#[cfg(test)]
mod tests {
    use laravel::time::civil::{date, time};

    use super::*;

    fn hash(text: &str) -> String {
        dedupe_hash(
            "City Bank",
            Some("4xx***1xx"),
            45_000,
            "BDT",
            date(2026, 11, 3),
            Some(time(14, 5, 0, 0)),
            text,
        )
    }

    #[test]
    fn is_sha256_hex() {
        let hash = hash("BDT 450.00 purchased at SAMPLE CAFE");
        assert_eq!(hash.len(), 64);
        assert!(hash.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
    }

    #[test]
    fn same_sms_through_two_channels_collides() {
        assert_eq!(
            hash("BDT 450.00 purchased at SAMPLE CAFE\nCARD NO: 4xx***1xx"),
            hash("  bdt 450.00   purchased at sample cafe CARD NO: 4xx***1xx ")
        );
        assert_eq!(
            dedupe_hash(
                "city bank",
                Some("4xx***1xx"),
                45_000,
                "bdt",
                date(2026, 11, 3),
                Some(time(14, 5, 30, 0)),
                "x"
            ),
            dedupe_hash(
                "CITY BANK",
                Some("4xx***1xx"),
                45_000,
                "BDT",
                date(2026, 11, 3),
                Some(time(14, 5, 0, 0)),
                "x"
            ),
        );
    }

    #[test]
    fn every_field_changes_the_hash() {
        let base = hash("x");
        let d = date(2026, 11, 3);
        let t = Some(time(14, 5, 0, 0));
        let others = [
            dedupe_hash("MTB", Some("4xx***1xx"), 45_000, "BDT", d, t, "x"),
            dedupe_hash("City Bank", None, 45_000, "BDT", d, t, "x"),
            dedupe_hash("City Bank", Some("4xx***1xx"), 45_001, "BDT", d, t, "x"),
            dedupe_hash("City Bank", Some("4xx***1xx"), 45_000, "USD", d, t, "x"),
            dedupe_hash("City Bank", Some("4xx***1xx"), 45_000, "BDT", date(2026, 11, 4), t, "x"),
            dedupe_hash("City Bank", Some("4xx***1xx"), 45_000, "BDT", d, None, "x"),
            hash("y"),
        ];
        for other in others {
            assert_ne!(other, base);
        }
    }
}
