//! Money as integer minor units: currency exponents, parsing typed or SMS amounts, display, and
//! conversion to BDT with a decimal rate string.

use std::sync::LazyLock;

use regex::Regex;

/// The currency every total is kept in.
pub const BASE_CURRENCY: &str = "BDT";

/// Decimal digits in one major unit of `currency`: 2 unless listed.
pub fn exponent(currency: &str) -> u32 {
    match currency.trim().to_ascii_uppercase().as_str() {
        "JPY" | "KRW" => 0,
        "KWD" | "BHD" | "OMR" => 3,
        _ => 2,
    }
}

static AMOUNT_RE: LazyLock<Regex> = LazyLock::new(|| {
    let token = r"(?:৳|\$|tk\.?|taka|[a-z]{3}\.?)";
    Regex::new(&format!(
        r"(?i)\A\s*{token}?\s*([0-9][0-9,]*(?:\.[0-9]+)?)\s*{token}?\s*\z"
    ))
    .expect("amount pattern compiles")
});

/// Reads an amount such as `1,200`, `450.00`, `Tk.500.00` or `৳ 300` as minor units of
/// `currency`. A currency token may sit before or after the number. Commas group digits in
/// the whole part only. Extra fraction digits must be zeros (`450.000` is fine for BDT,
/// `450.005` is not). Returns `None` for anything else, zero included.
pub fn parse_amount(text: &str, currency: &str) -> Option<i64> {
    let number = AMOUNT_RE.captures(text)?.get(1)?.as_str();
    let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
    if whole.starts_with(',') || whole.ends_with(',') || whole.contains(",,") {
        return None;
    }
    let whole = whole.replace(',', "");

    let exp = exponent(currency) as usize;
    let (kept, extra) = fraction.split_at(fraction.len().min(exp));
    if extra.bytes().any(|b| b != b'0') {
        return None;
    }

    let mut minor: i64 = 0;
    for digit in whole
        .bytes()
        .chain(kept.bytes())
        .chain(std::iter::repeat_n(b'0', exp - kept.len()))
    {
        minor = minor.checked_mul(10)?.checked_add(i64::from(digit - b'0'))?;
    }
    (minor > 0).then_some(minor)
}

/// Shows minor units as a grouped decimal with the currency's digits: `120000` in BDT is
/// `1,200.00`, `500` in JPY is `500`. No currency symbol; callers add one.
pub fn format_minor(minor: i64, currency: &str) -> String {
    let exp = exponent(currency);
    let scale = 10_u64.pow(exp);
    let abs = minor.unsigned_abs();
    let whole = group(abs / scale);
    let sign = if minor < 0 { "-" } else { "" };
    if exp == 0 {
        format!("{sign}{whole}")
    } else {
        format!("{sign}{whole}.{:0width$}", abs % scale, width = exp as usize)
    }
}

fn group(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Converts `minor` units of `currency` to BDT minor units at `rate` BDT per major unit, a
/// decimal string such as `"117.2345"`. Rounds half away from zero (half up for spends).
/// Returns `None` for a rate that is not a positive plain decimal, or on overflow.
pub fn to_bdt(minor: i64, currency: &str, rate: &str) -> Option<i64> {
    let (mantissa, scale) = parse_rate(rate)?;
    let numerator = i128::from(minor)
        .checked_mul(mantissa)?
        .checked_mul(10_i128.pow(exponent(BASE_CURRENCY)))?;
    let denominator = 10_i128.checked_pow(exponent(currency) + scale)?;
    let quotient = numerator / denominator;
    let remainder = numerator % denominator;
    let rounded = if remainder.abs() * 2 >= denominator {
        quotient + numerator.signum()
    } else {
        quotient
    };
    i64::try_from(rounded).ok()
}

/// A positive decimal string as `(digits, decimal places)`: `"117.25"` is `(11725, 2)`.
fn parse_rate(rate: &str) -> Option<(i128, u32)> {
    let rate = rate.trim();
    let (whole, fraction) = rate.split_once('.').unwrap_or((rate, ""));
    if whole.is_empty() && fraction.is_empty() {
        return None;
    }
    if !whole.bytes().chain(fraction.bytes()).all(|b| b.is_ascii_digit()) || fraction.len() > 18 {
        return None;
    }
    let mut mantissa: i128 = 0;
    for digit in whole.bytes().chain(fraction.bytes()) {
        mantissa = mantissa.checked_mul(10)?.checked_add(i128::from(digit - b'0'))?;
    }
    (mantissa > 0).then_some((mantissa, u32::try_from(fraction.len()).ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exponents_follow_the_currency_table() {
        assert_eq!(exponent("BDT"), 2);
        assert_eq!(exponent("usd"), 2);
        assert_eq!(exponent("JPY"), 0);
        assert_eq!(exponent("KRW"), 0);
        assert_eq!(exponent("KWD"), 3);
        assert_eq!(exponent("BHD"), 3);
        assert_eq!(exponent("OMR"), 3);
        assert_eq!(exponent("XYZ"), 2);
    }

    #[test]
    fn parses_grouped_decimal_and_prefixed_amounts() {
        assert_eq!(parse_amount("1,200", "BDT"), Some(120_000));
        assert_eq!(parse_amount("450.00", "BDT"), Some(45_000));
        assert_eq!(parse_amount("Tk.500.00", "BDT"), Some(50_000));
        assert_eq!(parse_amount("Tk 250", "BDT"), Some(25_000));
        assert_eq!(parse_amount("৳ 300", "BDT"), Some(30_000));
        assert_eq!(parse_amount("BDT 1,20,000.50", "BDT"), Some(12_000_050));
        assert_eq!(parse_amount("9.99 USD", "USD"), Some(999));
        assert_eq!(parse_amount("$9.9", "USD"), Some(990));
        assert_eq!(parse_amount("1500", "JPY"), Some(1500));
        assert_eq!(parse_amount("1.250", "KWD"), Some(1250));
        assert_eq!(parse_amount("450.000", "BDT"), Some(45_000));
    }

    #[test]
    fn rejects_malformed_amounts() {
        for text in [
            "",
            "abc",
            "0",
            "0.00",
            "1,,200",
            ",200",
            "1.2.3",
            "12 apples",
            "-5",
            "450.005",
        ] {
            assert_eq!(parse_amount(text, "BDT"), None, "{text}");
        }
        assert_eq!(parse_amount("1500.5", "JPY"), None);
        assert_eq!(parse_amount("99999999999999999999", "BDT"), None);
    }

    #[test]
    fn formats_minor_units() {
        assert_eq!(format_minor(120_000, "BDT"), "1,200.00");
        assert_eq!(format_minor(5, "BDT"), "0.05");
        assert_eq!(format_minor(0, "BDT"), "0.00");
        assert_eq!(format_minor(-650_000_000, "BDT"), "-6,500,000.00");
        assert_eq!(format_minor(1500, "JPY"), "1,500");
        assert_eq!(format_minor(1250, "KWD"), "1.250");
        assert_eq!(format_minor(100_000, "JPY"), "100,000");
    }

    #[test]
    fn converts_to_bdt_with_half_up_rounding() {
        // 9.99 USD at 120.5 BDT is 1203.795 BDT, rounded to 1203.80.
        assert_eq!(to_bdt(999, "USD", "120.5"), Some(120_380));
        // 9.99 USD at 120.4 is 1202.796, rounded to 1202.80.
        assert_eq!(to_bdt(999, "USD", "120.4"), Some(120_280));
        // 1 USD at 117.2345 is 117.2345, rounded down.
        assert_eq!(to_bdt(100, "USD", "117.2345"), Some(11_723));
        // Exactly half rounds up: 1 USD at 0.005 BDT is 0.005 BDT.
        assert_eq!(to_bdt(100, "USD", "0.005"), Some(1));
        assert_eq!(to_bdt(1500, "JPY", "0.78"), Some(117_000));
        // 1.250 KWD at 390.1 is 487.625 BDT, a half that rounds up.
        assert_eq!(to_bdt(1250, "KWD", "390.1"), Some(48_763));
        assert_eq!(to_bdt(45_000, "BDT", "1"), Some(45_000));
        assert_eq!(to_bdt(-999, "USD", "120.5"), Some(-120_380));
    }

    #[test]
    fn rejects_bad_rates() {
        for rate in ["", ".", "0", "0.000", "-1", "1e3", "abc", "1,000"] {
            assert_eq!(to_bdt(100, "USD", rate), None, "{rate:?}");
        }
        assert_eq!(to_bdt(i64::MAX, "USD", "1000"), None);
    }
}
