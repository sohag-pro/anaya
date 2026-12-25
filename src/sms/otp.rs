//! The one-time code detector. An SMS is a code only when it has a code phrase and a code.
//!
//! Phrases are data: [`CONTEXT`] lists them, one regex per phrase, and a new language needs only
//! new entries. Gaps inside a phrase stay within one sentence. Codes never go to a model.

use std::sync::LazyLock;

use regex::Regex;

/// The phrases that make an SMS a one-time code message, matched case-insensitively.
pub static CONTEXT: &[&str] = &[
    r"\botp\b",
    r"\bpass\s*code\b",
    r"\bpin\b",
    r"\bone[\s-]*time\s+(?:pin|password|pass\s*code|code)\b",
    r"\b(?:verification|security|login|log-in|access|confirmation)\s+code\b",
    r"\bis\s+your\b[^.!?\n]{0,30}\bcode\b",
    r"\bcode\b[^.!?\n]{0,40}\bto\s+(?:log\s*-?\s*in|sign\s*-?\s*in|verify)\b",
];

/// Currency words next to which a number is an amount, not a code.
const CURRENCY: &[&str] = &["bdt", "tk", "taka", "৳"];

static CONTEXT_RES: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    CONTEXT
        .iter()
        .map(|phrase| Regex::new(&format!("(?i){phrase}")).expect("OTP phrase compiles"))
        .collect()
});

/// Digits right after a code word: `OTP is 483920`, `login code: 123456`.
static AFTER_KEYWORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:otp|pass\s*code|pin|code|password)\b[\s:=#-]*(?:is\b[\s:=#-]*)?(\d{4,8})")
        .expect("keyword pattern compiles")
});

/// Digits just before `is your` or `as your`: `483920 is your code`.
static BEFORE_IS_YOUR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(\d{4,8})\s+(?:is|as)\s+your\b").expect("is-your pattern compiles"));

/// Any run of digits, with the separators that make it a decimal, date or time.
static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+(?:[.,/:-]\d+)*").expect("number pattern compiles"));

/// A word of letters and digits.
static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z0-9]+").expect("word pattern compiles"));

/// Whether the text has a code phrase.
pub fn has_context(text: &str) -> bool {
    CONTEXT_RES.iter().any(|phrase| phrase.is_match(text))
}

/// The code in an SMS, or `None` when it is not a one-time code message.
pub fn detect(text: &str) -> Option<String> {
    if !has_context(text) {
        return None;
    }
    extract(text)
}

/// The code, in order of trust: after a code word, before `is your`, the first standalone
/// number that is not an amount, then a mixed letter and digit word.
pub fn extract(text: &str) -> Option<String> {
    for pattern in [&*AFTER_KEYWORD, &*BEFORE_IS_YOUR] {
        for captures in pattern.captures_iter(text) {
            let code = captures.get(1)?;
            if standalone(text, code.start(), code.end()) {
                return Some(code.as_str().to_owned());
            }
        }
    }
    for number in NUMBER.find_iter(text) {
        let digits = number.as_str();
        if (4..=8).contains(&digits.len())
            && digits.bytes().all(|b| b.is_ascii_digit())
            && standalone(text, number.start(), number.end())
            && !next_to_currency(text, number.start(), number.end())
        {
            return Some(digits.to_owned());
        }
    }
    WORD.find_iter(text)
        .map(|word| word.as_str())
        .find(|word| {
            (4..=8).contains(&word.len())
                && word.bytes().any(|b| b.is_ascii_digit())
                && word.bytes().any(|b| b.is_ascii_alphabetic())
        })
        .map(str::to_owned)
}

/// Whether `text[start..end]` stands alone: no letter or digit touches it, and it is not part of
/// a decimal, date or time such as `450.00`, `05/11` or `10:30`.
fn standalone(text: &str, start: usize, end: usize) -> bool {
    let before = text[..start].chars().next_back();
    let after = text[end..].chars().next();
    if before.is_some_and(char::is_alphanumeric) || after.is_some_and(char::is_alphanumeric) {
        return false;
    }
    let joined = |separator: Option<char>, digit: Option<char>| {
        separator.is_some_and(|c| matches!(c, '.' | ',' | '/' | ':' | '-')) && digit.is_some_and(|c| c.is_ascii_digit())
    };
    let mut back = text[..start].chars().rev();
    let mut ahead = text[end..].chars();
    let (b1, b2) = (back.next(), back.next());
    let (a1, a2) = (ahead.next(), ahead.next());
    !joined(b1, b2) && !joined(a1, a2)
}

/// Whether a currency word sits right before or after `text[start..end]`.
fn next_to_currency(text: &str, start: usize, end: usize) -> bool {
    let before = text[..start].trim_end().trim_end_matches('.');
    let after = text[end..].trim_start().to_lowercase();
    let before = before.to_lowercase();
    CURRENCY.iter().any(|word| {
        let ends = before.ends_with(word)
            && !before[..before.len() - word.len()]
                .chars()
                .next_back()
                .is_some_and(char::is_alphanumeric);
        let starts = after.starts_with(word) && !after[word.len()..].chars().next().is_some_and(char::is_alphanumeric);
        ends || starts
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(text: &str) -> Option<String> {
        detect(text)
    }

    #[test]
    fn every_context_phrase_counts() {
        let phrases = [
            ("Your OTP 483920.", "483920"),
            ("Use passcode 483920 to continue.", "483920"),
            ("Your pass code 483920.", "483920"),
            ("Your PIN 4839 for the card.", "4839"),
            ("Your one-time pin 483920.", "483920"),
            ("Your one time password 483920.", "483920"),
            ("Your verification code 483920.", "483920"),
            ("Security code 483920.", "483920"),
            ("Login code 483920.", "483920"),
            ("Your access code 483920.", "483920"),
            ("Confirmation code 483920.", "483920"),
            ("483920 is your Example Shop code.", "483920"),
            ("Enter code 483920 to log in.", "483920"),
            ("Use code 483920 to sign in.", "483920"),
            ("Code 483920 to verify your number.", "483920"),
        ];
        for (phrase, expected) in phrases {
            assert!(has_context(phrase), "{phrase}");
            assert_eq!(code(phrase).as_deref(), Some(expected), "{phrase}");
        }
    }

    #[test]
    fn context_is_case_insensitive() {
        assert_eq!(code("YOUR VERIFICATION CODE IS 120934").as_deref(), Some("120934"));
        assert_eq!(code("otp: 5521").as_deref(), Some("5521"));
    }

    #[test]
    fn without_a_phrase_nothing_is_a_code() {
        assert_eq!(code("Your parcel 483920 is out for delivery."), None);
        assert_eq!(code("Flash sale! 50% off until 31/12. Call 01700000000."), None);
        // `is your ... code` is bounded to 30 characters and one sentence.
        assert_eq!(
            code("483920 is your order number for the shop down the road today. Use code at checkout."),
            None
        );
        // `code ... to log in` stops at the end of a sentence.
        assert!(!has_context("Promo code SAVE. Download the app to log in."));
    }

    #[test]
    fn a_phrase_without_a_code_is_not_a_code() {
        assert_eq!(code("Your PIN was changed. Call us if this wasn't you."), None);
        assert_eq!(code("Never share your OTP with anyone."), None);
    }

    #[test]
    fn digits_after_a_code_word_win() {
        assert_eq!(code("Order 7781 ready. Your OTP is 483920.").as_deref(), Some("483920"));
        assert_eq!(code("Your login code: 123456. Ref 9999").as_deref(), Some("123456"));
        assert_eq!(code("Your OTP-552190 expires soon").as_deref(), Some("552190"));
        assert_eq!(code("PIN=8841 for card ending 1234").as_deref(), Some("8841"));
    }

    #[test]
    fn digits_before_is_your_come_next() {
        assert_eq!(
            code("Ref 7781. 483920 is your verification code.").as_deref(),
            Some("483920")
        );
        assert_eq!(code("Use 66120 as your one-time password.").as_deref(), Some("66120"));
        assert_eq!(code("G-551234 is your Example code.").as_deref(), Some("551234"));
    }

    #[test]
    fn the_first_standalone_number_skips_decimals_dates_and_amounts() {
        let text = "Tk 5000 payment on 12/05/2026 at 10:30, balance 4500.00. OTP for it: valid 3 mins, 772211";
        assert_eq!(code(text).as_deref(), Some("772211"));
        assert_eq!(
            code("Payment of 2500 BDT needs your one-time password. 881234").as_deref(),
            Some("881234")
        );
        assert_eq!(
            code("Amount ৳1200 needs your OTP, valid for 5 minutes: 31415").as_deref(),
            Some("31415")
        );
        // Too short or too long to be a code.
        assert_eq!(code("Your OTP for card 123 sent to 017000000001"), None);
    }

    #[test]
    fn a_mixed_word_is_the_last_resort() {
        assert_eq!(code("Your verification code: AB12CD").as_deref(), Some("AB12CD"));
        assert_eq!(code("Use one-time code X9Y8Z7 now.").as_deref(), Some("X9Y8Z7"));
    }

    #[test]
    fn a_new_language_is_a_new_phrase() {
        // The list is plain data; each entry compiles on its own.
        for phrase in CONTEXT {
            assert!(Regex::new(phrase).is_ok(), "{phrase}");
        }
    }
}
