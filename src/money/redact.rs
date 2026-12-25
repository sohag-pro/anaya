//! Strips balances, prepaid tokens, phone numbers, account and meter numbers and URLs from
//! bank and wallet text before it is stored or sent anywhere. Masked card and account ids
//! such as `4xx***1xx` and spend amounts survive.

use std::sync::LazyLock;

use regex::Regex;

const AMOUNT: &str = r"[0-9][0-9,]*(?:\.[0-9]+)?";

/// Patterns in the order they apply: URLs first, since they can hold digits and words.
static PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"(?i)\b(?:https?://|www\.)\S+".to_owned(),
        format!(r"(?i)\b(?:current\s+)?bal(?:ance)?\s*:?\s*(?:bdt|tk)\.?\s*{AMOUNT}"),
        format!(r"(?i)\b(?:bdt|tk)\.?\s*{AMOUNT}\s*balance\b"),
        r"(?i)\btoken\s*:?\s*[0-9][0-9 \-]{6,}[0-9]".to_owned(),
        r"(?:\+?88)?01[3-9][0-9]{8}".to_owned(),
        r"[0-9]{8,}".to_owned(),
    ]
    .iter()
    .map(|pattern| Regex::new(pattern).expect("redaction pattern compiles"))
    .collect()
});

static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t]+").expect("space pattern compiles"));

static SPACE_BEFORE_PUNCT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r" ([.,;:])").expect("punctuation pattern compiles"));

static REPEATED_PUNCT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"([.,;:])(?: ?[.,;])+").expect("punctuation pattern compiles"));

/// Removes every sensitive item, then tidies the text line by line: runs of spaces become
/// one, a space before punctuation goes, repeated punctuation left by a removal collapses,
/// commas and semicolons at a line's ends go, and a line emptied by redaction is dropped. Blank lines between paragraphs stay, one at
/// most in a row.
pub fn redact(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines = Vec::new();
    let mut blank = false;
    for line in text.split('\n') {
        if line.trim().is_empty() {
            blank = !lines.is_empty();
            continue;
        }
        let mut cleaned = line.to_owned();
        for pattern in PATTERNS.iter() {
            cleaned = pattern.replace_all(&cleaned, " ").into_owned();
        }
        let cleaned = SPACES.replace_all(&cleaned, " ");
        let cleaned = SPACE_BEFORE_PUNCT.replace_all(&cleaned, "$1");
        let cleaned = REPEATED_PUNCT.replace_all(&cleaned, "$1");
        let cleaned = cleaned.trim_matches(|c: char| c.is_whitespace() || c == ',' || c == ';');
        if cleaned.is_empty() || cleaned.chars().all(|c| c.is_ascii_punctuation()) {
            continue;
        }
        if blank {
            lines.push(String::new());
            blank = false;
        }
        lines.push(cleaned.to_owned());
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_balance_clauses() {
        assert_eq!(
            redact("Paid Tk 250.00. Balance Tk 1,234.50. Thanks"),
            "Paid Tk 250.00. Thanks"
        );
        assert_eq!(redact("Current balance BDT 12,345.67."), "");
        assert_eq!(redact("Spent BDT 900.00, Bal: BDT 5,000.00"), "Spent BDT 900.00");
        assert_eq!(
            redact("Spent BDT 900.00, Tk.4,500.00 balance left"),
            "Spent BDT 900.00, left"
        );
        assert_eq!(redact("BALANCE TK.700 now"), "now");
    }

    #[test]
    fn removes_prepaid_tokens() {
        assert_eq!(redact("Token 1234-5678-9012 Charge-0.00."), "Charge-0.00.");
        assert_eq!(redact("Your token: 1111 2222 3333 4444 ok"), "Your ok");
        // Short numbers after the word stay: they are not tokens.
        assert_eq!(redact("token 12"), "token 12");
    }

    #[test]
    fn removes_bangladesh_phone_numbers() {
        assert_eq!(redact("Call 01755500101 now"), "Call now");
        assert_eq!(redact("Call +8801855500102 now"), "Call now");
        assert_eq!(redact("Call 8801955500103 now"), "Call now");
    }

    #[test]
    fn removes_long_digit_runs() {
        assert_eq!(
            redact("Meter Number: 12345678901, Amount Tk 500"),
            "Meter Number: Amount Tk 500"
        );
        assert_eq!(redact("A/C: 99887766"), "A/C:");
        // Seven digits are not an account number.
        assert_eq!(redact("Ref 1234567"), "Ref 1234567");
    }

    #[test]
    fn removes_urls() {
        assert_eq!(
            redact("Details at https://bank.example/alerts?id=42 thanks"),
            "Details at thanks"
        );
        assert_eq!(redact("See www.bank.example"), "See");
        // A merchant that looks like a domain is not a URL.
        assert_eq!(
            redact("USD 9.99 purchased at STREAMING.COM"),
            "USD 9.99 purchased at STREAMING.COM"
        );
    }

    #[test]
    fn keeps_masks_amounts_dates_and_ids() {
        let text = "14:05 03-Nov-26\nBDT 450.00 purchased at SAMPLE CAFE\nCARD NO: 4xx***1xx\nTrxID AB12CD34EF";
        assert_eq!(redact(text), text);
        assert_eq!(redact("A/C: 1xxx***9xxx"), "A/C: 1xxx***9xxx");
        assert_eq!(redact("at 05/11/2026 21:02"), "at 05/11/2026 21:02");
    }

    #[test]
    fn drops_emptied_lines_and_keeps_one_blank_line_between_paragraphs() {
        let text = "Payment done\r\nAvailable Balance BDT 10,000.00\r\n\r\n\r\nhttps://bank.example\r\nSecond SMS";
        assert_eq!(redact(text), "Payment done\nAvailable\n\nSecond SMS");
        assert_eq!(redact("  \n\nhello   world  \n"), "hello world");
    }
}
