//! The merchant key that merchant rules match on, exactly.

use std::sync::LazyLock;

use regex::Regex;

/// A merchant id glued to the name with a hyphen, such as `-RM12345`.
static MERCHANT_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"-[A-Z]{0,4}[0-9]+[A-Z0-9]*\b").expect("merchant id pattern compiles"));

/// Words kept in a key.
const KEY_WORDS: usize = 2;

/// Uppercases the raw merchant, strips glued merchant ids, turns punctuation and hyphens into
/// spaces, drops digit-only tokens and keeps the first two words: `Sample Bistro - Area`
/// becomes `SAMPLE BISTRO`. Empty when nothing is left.
pub fn merchant_key(raw: &str) -> String {
    let upper = raw.to_uppercase();
    let stripped = MERCHANT_ID.replace_all(&upper, " ");
    let spaced: String = stripped
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    spaced
        .split_whitespace()
        .filter(|word| !word.chars().all(|c| c.is_numeric()))
        .take(KEY_WORDS)
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_first_two_words() {
        assert_eq!(merchant_key("SAMPLE BISTRO - AREA"), "SAMPLE BISTRO");
        assert_eq!(merchant_key("Sample Cafe (Restaurant)"), "SAMPLE CAFE");
        assert_eq!(merchant_key("SAMPLE"), "SAMPLE");
        assert_eq!(merchant_key("  sample   grocer  "), "SAMPLE GROCER");
    }

    #[test]
    fn strips_merchant_ids_and_digit_tokens() {
        assert_eq!(merchant_key("Sample Clinic Ltd-RM12345"), "SAMPLE CLINIC");
        assert_eq!(merchant_key("Fuel-RM12345 Station"), "FUEL STATION");
        assert_eq!(merchant_key("Shop-12 Sample"), "SHOP SAMPLE");
        assert_eq!(merchant_key("123 456 SAMPLE MART 789"), "SAMPLE MART");
        assert_eq!(merchant_key("7ELEVEN SAMPLE"), "7ELEVEN SAMPLE");
    }

    #[test]
    fn turns_punctuation_into_spaces() {
        assert_eq!(merchant_key("STREAMING.COM"), "STREAMING COM");
        assert_eq!(merchant_key("Sample&Sons, Ltd."), "SAMPLE SONS");
        assert_eq!(merchant_key("Sample-Power Prepaid"), "SAMPLE POWER");
    }

    #[test]
    fn empty_when_nothing_is_left() {
        assert_eq!(merchant_key(""), "");
        assert_eq!(merchant_key("-- 42 --"), "");
    }
}
