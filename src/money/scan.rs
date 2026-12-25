//! The SMS scanner: splits a paste into SMS segments, matches each against the templates, and
//! tells typed cash spends and SMS-shaped text apart from everything else.
//!
//! Templates are data: [`TEMPLATES`] lists them in priority order, expense templates first and
//! the ignore template last, and a new bank needs only a new entry. Dates are checked against
//! the `today` the caller passes, in the operator's time zone.

use std::sync::LazyLock;

use laravel::time::ToSpan;
use laravel::time::civil::{Date, Time};
use regex::{Captures, Regex};
use serde::Serialize;

use super::amount::{BASE_CURRENCY, parse_amount};
use super::redact::redact;

/// A parsed date more than this many days before today makes the segment a leftover.
pub const MAX_AGE_DAYS: i32 = 400;

/// What an SMS records.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Purchase,
    Bill,
    Withdrawal,
}

/// How a template's `date` capture is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateFormat {
    /// `03-Nov-26`.
    DayMonthYear2,
    /// `03-Nov-2026`.
    DayMonthYear4,
    /// `05/11/2026`.
    DaySlashMonthSlashYear,
}

/// What a template does with a segment it matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Records an expense of this kind.
    Expense(Kind),
    /// Drops the segment and counts it as ignored.
    Ignore,
}

/// One SMS shape.
///
/// An expense pattern is anchored with `\A…\z` and names its captures: `amount` and `date`
/// are required; `currency`, `merchant`, `time` (`HH:MM`, optionally with `am`/`pm`), `trx`,
/// `mask` and `fee` are optional. The ignore pattern is searched anywhere in the segment.
#[derive(Debug)]
pub struct Template {
    pub name: &'static str,
    /// The issuer, or `None` to use the `merchant` capture (a biller paid directly).
    pub issuer: Option<&'static str>,
    pub action: Action,
    /// The currency when the pattern has no `currency` capture or it is empty.
    pub currency: &'static str,
    pub date: DateFormat,
    pub pattern: &'static str,
}

/// The shipped templates, in priority order: first match wins.
pub static TEMPLATES: &[Template] = &[
    Template {
        name: "city_card",
        issuer: Some("City Bank"),
        action: Action::Expense(Kind::Purchase),
        currency: BASE_CURRENCY,
        date: DateFormat::DayMonthYear2,
        pattern: r"(?is)\A(?P<time>\d{1,2}:\d{2})\s+(?P<date>\d{1,2}-[a-z]{3}-\d{2})\s+(?P<currency>[a-z]{3})\s+(?P<amount>[\d,]+(?:\.\d+)?)\s+purchased\s+at\s+(?P<merchant>[^\n]+?)\s*\n\s*card\s+no\s*:?\s*(?P<mask>[0-9x*]+).*\z",
    },
    Template {
        name: "city_withdrawal",
        issuer: Some("City Bank"),
        action: Action::Expense(Kind::Withdrawal),
        currency: BASE_CURRENCY,
        date: DateFormat::DayMonthYear4,
        pattern: r"(?is)\A(?P<date>\d{1,2}-[a-z]{3}-\d{4})\s*\n(?:[^\n]*\bTXN\b[^\n]*\n)?\s*(?:tk\.?|bdt)\s*(?P<amount>[\d,]+(?:\.\d+)?)\s+withdrawal\b.*?\bA/C\s*:?\s*(?P<mask>[0-9x*]+).*\z",
    },
    Template {
        name: "bkash_payment",
        issuer: Some("bKash"),
        action: Action::Expense(Kind::Purchase),
        currency: BASE_CURRENCY,
        date: DateFormat::DaySlashMonthSlashYear,
        pattern: r"(?is)\APayment\s+of\s+Tk\.?\s*(?P<amount>[\d,]+(?:\.\d+)?)\s+to\s+(?P<merchant>.+?)\s+is\s+successful\b.*?\bTrxID\s*:?\s*(?P<trx>[a-z0-9]+)\s+at\s+(?P<date>\d{1,2}/\d{1,2}/\d{4})\s+(?P<time>\d{1,2}:\d{2}).*\z",
    },
    Template {
        name: "bkash_bill",
        issuer: Some("bKash"),
        action: Action::Expense(Kind::Bill),
        currency: BASE_CURRENCY,
        date: DateFormat::DaySlashMonthSlashYear,
        pattern: r"(?is)\ABill\s+successfully\s+paid\.?\s*\n.*?\bBiller\s*:\s*(?P<merchant>[^\n]+?)\s*\n.*?\bAmount\s*:\s*Tk\.?\s*(?P<amount>[\d,]+(?:\.\d+)?)(?:.*?\bFee\s*:\s*Tk\.?\s*(?P<fee>[\d,]+(?:\.\d+)?))?.*?\bTrxID\s*:?\s*(?P<trx>[a-z0-9]+)\s+at\s+(?P<date>\d{1,2}/\d{1,2}/\d{4})\s+(?P<time>\d{1,2}:\d{2}).*\z",
    },
    Template {
        name: "bill_generic",
        issuer: None,
        action: Action::Expense(Kind::Bill),
        currency: BASE_CURRENCY,
        date: DateFormat::DaySlashMonthSlashYear,
        pattern: r"(?is)\ABill\s+payment\s+of\s+Tk\.?\s*(?P<amount>[\d,]+(?:\.\d+)?)\s+to\s+(?P<merchant>.+?)\s+is\s+successful\b(?:.*?\bCharge\s*[-:]?\s*(?P<fee>[\d,]+(?:\.\d+)?))?.*?\bTrxID\s*:?\s*(?P<trx>[a-z0-9]+)\s+at\s+(?P<date>\d{1,2}/\d{1,2}/\d{4})\s+(?P<time>\d{1,2}:\d{2}).*\z",
    },
    Template {
        name: "mtb_card",
        issuer: Some("MTB"),
        action: Action::Expense(Kind::Purchase),
        currency: BASE_CURRENCY,
        date: DateFormat::DayMonthYear2,
        pattern: r"(?is)\ASuccessful\s+purchase\s+transaction\s+of\s+(?P<currency>[a-z]{3})\s+(?P<amount>[\d,]+(?:\.\d+)?)\s+from\s+(?P<merchant>.+?)\s+by\s+MTB\s+card\s*-?\s*(?P<mask>[0-9x*]+)\s+on\s+(?P<date>\d{1,2}-[a-z]{3}-\d{2})\s+at\s+(?P<time>\d{1,2}:\d{2}\s*[ap]\.?m\.?)(?:\W.*)?\z",
    },
    Template {
        name: "ignore",
        issuer: None,
        action: Action::Ignore,
        currency: BASE_CURRENCY,
        date: DateFormat::DayMonthYear2,
        pattern: r"(?i)\b(?:received|credited|deposit(?:ed)?|cash\s*-?\s*back|otp|one[\s-]*time\s+pin|password)\b",
    },
];

static COMPILED: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    TEMPLATES
        .iter()
        .map(|template| Regex::new(template.pattern).expect("template pattern compiles"))
        .collect()
});

/// A line that starts a new SMS even without a blank line before it.
static HEADER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\A\s*(?:\d{1,2}:\d{2}\s+\d{1,2}-[a-z]{3}-\d{2}\b|\d{1,2}-[a-z]{3}-\d{4}\b|payment\s+of\b|bill\s+successfully\s+paid\b|bill\s+payment\s+of\b|successful\s+purchase\b)",
    )
    .expect("header pattern compiles")
});

/// An expense read from one SMS segment. Amounts are minor units of `currency`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Parsed {
    pub template: &'static str,
    pub issuer: String,
    pub kind: Kind,
    pub amount_minor: i64,
    pub currency: String,
    pub merchant: Option<String>,
    pub date: Date,
    pub time: Option<Time>,
    pub trx_id: Option<String>,
    pub card_mask: Option<String>,
    pub fee_minor: i64,
    /// The segment, redacted.
    pub text: String,
}

/// The outcome of scanning a paste.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Scan {
    pub found: Vec<Parsed>,
    /// Segments the ignore template matched (credits, OTPs, cashback).
    pub ignored: usize,
    /// SMS-shaped segments no template read, or with an out-of-range date, redacted, for the
    /// model parser.
    pub leftovers: Vec<String>,
}

/// Splits a paste into SMS segments: on blank lines, and before any line that starts a known
/// header. Each segment is trimmed; empty ones are dropped.
pub fn segment(text: &str) -> Vec<String> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut segments = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    let mut flush = |current: &mut Vec<&str>| {
        let joined = current.join("\n");
        let trimmed = joined.trim();
        if !trimmed.is_empty() {
            segments.push(trimmed.to_owned());
        }
        current.clear();
    };
    for line in text.split('\n') {
        let line = line.trim_end();
        if line.trim().is_empty() {
            flush(&mut current);
        } else {
            if HEADER.is_match(line) {
                flush(&mut current);
            }
            current.push(line);
        }
    }
    flush(&mut current);
    segments
}

/// Scans a paste. Each segment goes to the first template that matches it; an expense whose
/// fields do not parse or whose date is in the future or more than [`MAX_AGE_DAYS`] before
/// `today` becomes a leftover. Unmatched segments are leftovers when SMS-shaped and dropped
/// otherwise.
pub fn scan(text: &str, today: Date) -> Scan {
    let mut scan = Scan::default();
    'segments: for segment in segment(text) {
        for (template, regex) in TEMPLATES.iter().zip(COMPILED.iter()) {
            let Some(captures) = regex.captures(&segment) else {
                continue;
            };
            match template.action {
                Action::Ignore => scan.ignored += 1,
                Action::Expense(kind) => match read(template, kind, &captures, &segment, today) {
                    Some(parsed) => scan.found.push(parsed),
                    None => scan.leftovers.push(redact(&segment)),
                },
            }
            continue 'segments;
        }
        if looks_like_sms(&segment) {
            scan.leftovers.push(redact(&segment));
        }
    }
    scan
}

fn read(template: &Template, kind: Kind, captures: &Captures<'_>, segment: &str, today: Date) -> Option<Parsed> {
    let field = |name: &str| captures.name(name).map(|m| m.as_str().trim()).filter(|s| !s.is_empty());

    let currency = field("currency").map_or_else(|| template.currency.to_owned(), str::to_ascii_uppercase);
    let amount_minor = parse_amount(field("amount")?, &currency)?;
    let fee_minor = match field("fee") {
        Some(fee) => parse_amount(fee, &currency).unwrap_or(0),
        None => 0,
    };

    let date = parse_date(field("date")?, template.date)?;
    if date > today || date < today.checked_sub(MAX_AGE_DAYS.days()).ok()? {
        return None;
    }
    let time = match field("time") {
        Some(time) => Some(parse_time(time)?),
        None => None,
    };

    let merchant = field("merchant").map(|m| m.split_whitespace().collect::<Vec<_>>().join(" "));
    let issuer = match template.issuer {
        Some(issuer) => issuer.to_owned(),
        None => merchant.clone()?,
    };

    Some(Parsed {
        template: template.name,
        issuer,
        kind,
        amount_minor,
        currency,
        merchant,
        date,
        time,
        trx_id: field("trx").map(str::to_owned),
        card_mask: field("mask").map(str::to_owned),
        fee_minor,
        text: redact(segment),
    })
}

fn parse_date(text: &str, format: DateFormat) -> Option<Date> {
    let (day, month, year) = match format {
        DateFormat::DayMonthYear2 | DateFormat::DayMonthYear4 => {
            let mut parts = text.split('-');
            let (day, month, year) = (parts.next()?, parts.next()?, parts.next()?);
            (day, month_number(month)?, year)
        }
        DateFormat::DaySlashMonthSlashYear => {
            let mut parts = text.split('/');
            let (day, month, year) = (parts.next()?, parts.next()?, parts.next()?);
            (day, month.parse().ok()?, year)
        }
    };
    let year: i16 = match (format, year.len()) {
        (DateFormat::DayMonthYear2, 2) => 2000 + year.parse::<i16>().ok()?,
        (DateFormat::DayMonthYear4 | DateFormat::DaySlashMonthSlashYear, 4) => year.parse().ok()?,
        _ => return None,
    };
    Date::new(year, month, day.parse().ok()?).ok()
}

fn month_number(name: &str) -> Option<i8> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let name = name.to_ascii_lowercase();
    let index = MONTHS.iter().position(|month| *month == name)?;
    i8::try_from(index + 1).ok()
}

/// `21:02`, `07:37 pm` or `7:37 p.m.`.
fn parse_time(text: &str) -> Option<Time> {
    let lower = text.to_ascii_lowercase().replace('.', "");
    let (clock, meridiem) = match lower.trim().strip_suffix("am") {
        Some(clock) => (clock, Some(false)),
        None => match lower.trim().strip_suffix("pm") {
            Some(clock) => (clock, Some(true)),
            None => (lower.trim(), None),
        },
    };
    let (hour, minute) = clock.trim().split_once(':')?;
    let (mut hour, minute): (i8, i8) = (hour.parse().ok()?, minute.parse().ok()?);
    if let Some(pm) = meridiem {
        if !(1..=12).contains(&hour) {
            return None;
        }
        hour = match (hour, pm) {
            (12, false) => 0,
            (12, true) => 12,
            (hour, true) => hour + 12,
            (hour, false) => hour,
        };
    }
    Time::new(hour, minute, 0, 0).ok()
}

const CURRENCY_AMOUNT: &str = r"(?:৳|\$|\b(?:tk|bdt|usd|taka)\b\.?)\s*[0-9]|[0-9]\s*(?:৳|\b(?:tk|bdt|usd|taka)\b)";

static SMS_CURRENCY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("(?i){CURRENCY_AMOUNT}")).expect("currency pattern compiles"));

static BANK_WORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bpurchased\b|\bpayment\s+of\b|\bdebited\b|\btrxid\b|\ba/c\b|\bcard\s+no\b|\bwithdrawal\b")
        .expect("bank word pattern compiles")
});

static REQUEST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\A\s*(?:remind|note|tell|show|what|how|can|could|would|add|log|please|why|when|where|who|list|find|give|set|make|create|delete|remove|update|check)\b",
    )
    .expect("request pattern compiles")
});

/// Whether typed text reads like a pasted bank or wallet SMS: no `?`, a currency token next
/// to an amount, and a bank word, and it does not start like a request (`remind`, `show`,
/// `what`, `log` …).
pub fn looks_like_sms(text: &str) -> bool {
    !text.contains('?') && !REQUEST.is_match(text) && SMS_CURRENCY.is_match(text) && BANK_WORD.is_match(text)
}

/// A short typed spend such as `300 rickshaw`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CashSpend {
    pub amount_minor: i64,
    pub currency: String,
    /// What it was for, as typed.
    pub words: String,
}

/// Words in a cash spend, at most.
pub const CASH_SPEND_MAX_WORDS: usize = 6;

static CASH_SPEND: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?is)\A\s*(?:(?P<pre>৳|tk\.?|bdt|\$|usd)\s*)?(?P<amount>[0-9][0-9,]*(?:\.[0-9]+)?)\s*(?:(?P<post>৳|tk\.?|taka|bdt|\$|usd)\s+)?(?P<words>[^\s0-9].*?)\s*\z",
    )
    .expect("cash spend pattern compiles")
});

/// Reads a typed cash spend: at most six words, no `?`, an amount first (with an optional
/// currency token before or after it), then what it was for. It counts only when a currency
/// token is present or the words contain one of `known_words` (category keywords, merchant
/// rule keys, payment source labels), matched as whole words, ignoring case.
pub fn cash_spend(text: &str, known_words: &[&str]) -> Option<CashSpend> {
    if text.contains('?') || text.split_whitespace().count() > CASH_SPEND_MAX_WORDS {
        return None;
    }
    let captures = CASH_SPEND.captures(text)?;
    let token = captures
        .name("pre")
        .or_else(|| captures.name("post"))
        .map(|m| m.as_str());
    let words = captures.name("words")?.as_str().to_owned();
    if token.is_none() && !mentions_known_word(&words, known_words) {
        return None;
    }
    let currency = match token.map(str::to_ascii_lowercase).as_deref() {
        Some("$" | "usd") => "USD",
        _ => BASE_CURRENCY,
    };
    let amount_minor = parse_amount(captures.name("amount")?.as_str(), currency)?;
    Some(CashSpend {
        amount_minor,
        currency: currency.to_owned(),
        words,
    })
}

fn mentions_known_word(words: &str, known_words: &[&str]) -> bool {
    let normalise = |text: &str| {
        let spaced: String = text
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { ' ' })
            .collect();
        format!(
            " {} ",
            spaced.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
        )
    };
    let haystack = normalise(words);
    known_words
        .iter()
        .map(|known| normalise(known))
        .any(|needle| !needle.trim().is_empty() && haystack.contains(&needle))
}

#[cfg(test)]
mod tests {
    use laravel::time::civil::{date, time};

    use super::*;

    const TODAY: Date = date(2026, 11, 20);

    const CITY_CARD: &str = "14:05 03-Nov-26\nBDT 450.00 purchased at SAMPLE CAFE (RESTAURANT)\nCARD NO: 4xx***1xx\nCurrent Balance BDT 12,345.67\nCity Bank\nhttps://bank.example/alerts";

    const CITY_CARD_USD: &str = "09:15 02-Nov-26\nUSD 9.99 purchased at STREAMING.COM\nCARD NO: 4xx***2xx\nAvailable Balance BDT 8,000.00\nCity Bank";

    const CITY_WITHDRAWAL: &str =
        "03-Nov-2026\nATM TXN\nTk. 20,000 Withdrawal\nBalance Tk. 50,000.00\nA/C: 1xxx***9xxx\nCity Bank";

    const BKASH_PAYMENT: &str = "Payment of Tk 250.00 to Sample Clinic Ltd-RM12345 is successful. Balance Tk 1,500.00. TrxID AB12CD34EF at 05/11/2026 21:02";

    const BKASH_BILL: &str = "Bill successfully paid.\nBiller: SamplePrepaid\nMonth: 08/2026, Contact: 01755500101\nA/C: 12345678901\nAmount: Tk 1,000.00\nFee: Tk 10.00\nTrxID: ZX98YW76VU at 24/08/2026 10:46";

    const BILL_GENERIC: &str = "Bill payment of Tk.500.00 to Sample Power Prepaid is successful, Meter Number: 12345678901, Token 1111-2222-3333-4444-5555. Charge-5.00. Balance Tk.2,345.00 TrxID 0AB1CD2EFG at 02/11/2026 09:37";

    const MTB_CARD: &str = "Successful purchase transaction of BDT 900.00 from SAMPLE BISTRO - AREA by MTB card- 4xxx***3xxx on 31-Oct-26 at 07:37 pm. Current balance BDT 9,100.00.";

    const CREDIT: &str = "Tk 5,000.00 received from 01855500102. TrxID QW12ER34TY at 01/11/2026 10:00";

    fn only(text: &str) -> Parsed {
        let scan = scan(text, TODAY);
        assert_eq!(scan.ignored, 0, "{text}");
        assert!(scan.leftovers.is_empty(), "{:?}", scan.leftovers);
        assert_eq!(scan.found.len(), 1, "{text}");
        scan.found.into_iter().next().unwrap()
    }

    #[test]
    fn reads_city_card_purchases() {
        let parsed = only(CITY_CARD);
        assert_eq!(parsed.template, "city_card");
        assert_eq!(parsed.issuer, "City Bank");
        assert_eq!(parsed.kind, Kind::Purchase);
        assert_eq!((parsed.amount_minor, parsed.currency.as_str()), (45_000, "BDT"));
        assert_eq!(parsed.merchant.as_deref(), Some("SAMPLE CAFE (RESTAURANT)"));
        assert_eq!(parsed.date, date(2026, 11, 3));
        assert_eq!(parsed.time, Some(time(14, 5, 0, 0)));
        assert_eq!(parsed.card_mask.as_deref(), Some("4xx***1xx"));
        assert_eq!(parsed.trx_id, None);
        assert_eq!(parsed.fee_minor, 0);
        assert_eq!(
            parsed.text,
            "14:05 03-Nov-26\nBDT 450.00 purchased at SAMPLE CAFE (RESTAURANT)\nCARD NO: 4xx***1xx\nCity Bank"
        );
    }

    #[test]
    fn reads_foreign_currency_city_card_purchases() {
        let parsed = only(CITY_CARD_USD);
        assert_eq!(parsed.template, "city_card");
        assert_eq!((parsed.amount_minor, parsed.currency.as_str()), (999, "USD"));
        assert_eq!(parsed.merchant.as_deref(), Some("STREAMING.COM"));
        assert_eq!(parsed.card_mask.as_deref(), Some("4xx***2xx"));
        assert_eq!(parsed.time, Some(time(9, 15, 0, 0)));
    }

    #[test]
    fn reads_city_withdrawals() {
        let parsed = only(CITY_WITHDRAWAL);
        assert_eq!(parsed.template, "city_withdrawal");
        assert_eq!(parsed.kind, Kind::Withdrawal);
        assert_eq!(parsed.amount_minor, 2_000_000);
        assert_eq!(parsed.date, date(2026, 11, 3));
        assert_eq!(parsed.time, None);
        assert_eq!(parsed.card_mask.as_deref(), Some("1xxx***9xxx"));
        assert_eq!(parsed.merchant, None);
        assert_eq!(
            parsed.text,
            "03-Nov-2026\nATM TXN\nTk. 20,000 Withdrawal\nA/C: 1xxx***9xxx\nCity Bank"
        );

        let without_txn_line = only("03-Nov-2026\nTk. 1,500 Withdrawal\nA/C: 1xxx***9xxx");
        assert_eq!(without_txn_line.amount_minor, 150_000);
    }

    #[test]
    fn reads_bkash_payments() {
        let parsed = only(BKASH_PAYMENT);
        assert_eq!(parsed.template, "bkash_payment");
        assert_eq!(parsed.issuer, "bKash");
        assert_eq!(parsed.kind, Kind::Purchase);
        assert_eq!(parsed.amount_minor, 25_000);
        assert_eq!(parsed.merchant.as_deref(), Some("Sample Clinic Ltd-RM12345"));
        assert_eq!(parsed.trx_id.as_deref(), Some("AB12CD34EF"));
        assert_eq!(parsed.card_mask, None);
        assert_eq!(parsed.date, date(2026, 11, 5));
        assert_eq!(parsed.time, Some(time(21, 2, 0, 0)));
        assert!(!parsed.text.contains("1,500"), "{}", parsed.text);
    }

    #[test]
    fn reads_bkash_bills_with_and_without_a_fee() {
        let parsed = only(BKASH_BILL);
        assert_eq!(parsed.template, "bkash_bill");
        assert_eq!(parsed.issuer, "bKash");
        assert_eq!(parsed.kind, Kind::Bill);
        assert_eq!(parsed.merchant.as_deref(), Some("SamplePrepaid"));
        assert_eq!(parsed.amount_minor, 100_000);
        assert_eq!(parsed.fee_minor, 1_000);
        assert_eq!(parsed.trx_id.as_deref(), Some("ZX98YW76VU"));
        assert_eq!(parsed.date, date(2026, 8, 24));
        assert_eq!(parsed.time, Some(time(10, 46, 0, 0)));
        assert!(!parsed.text.contains("01755500101"), "{}", parsed.text);
        assert!(!parsed.text.contains("12345678901"), "{}", parsed.text);

        let no_fee = only(&BKASH_BILL.replace("Fee: Tk 10.00\n", ""));
        assert_eq!(no_fee.fee_minor, 0);
        assert_eq!(no_fee.amount_minor, 100_000);
    }

    #[test]
    fn reads_generic_bills_with_the_biller_as_issuer() {
        let parsed = only(BILL_GENERIC);
        assert_eq!(parsed.template, "bill_generic");
        assert_eq!(parsed.issuer, "Sample Power Prepaid");
        assert_eq!(parsed.merchant.as_deref(), Some("Sample Power Prepaid"));
        assert_eq!(parsed.kind, Kind::Bill);
        assert_eq!(parsed.amount_minor, 50_000);
        assert_eq!(parsed.fee_minor, 500);
        assert_eq!(parsed.trx_id.as_deref(), Some("0AB1CD2EFG"));
        assert_eq!(parsed.date, date(2026, 11, 2));
        assert_eq!(parsed.time, Some(time(9, 37, 0, 0)));
        for secret in ["12345678901", "1111", "2,345"] {
            assert!(!parsed.text.contains(secret), "{secret} in {}", parsed.text);
        }
    }

    #[test]
    fn reads_mtb_card_purchases_with_twelve_hour_times() {
        let parsed = only(MTB_CARD);
        assert_eq!(parsed.template, "mtb_card");
        assert_eq!(parsed.issuer, "MTB");
        assert_eq!(parsed.amount_minor, 90_000);
        assert_eq!(parsed.merchant.as_deref(), Some("SAMPLE BISTRO - AREA"));
        assert_eq!(parsed.card_mask.as_deref(), Some("4xxx***3xxx"));
        assert_eq!(parsed.date, date(2026, 10, 31));
        assert_eq!(parsed.time, Some(time(19, 37, 0, 0)));
        assert!(!parsed.text.contains("9,100"), "{}", parsed.text);

        let morning = only(&MTB_CARD.replace("07:37 pm", "12:05 AM"));
        assert_eq!(morning.time, Some(time(0, 5, 0, 0)));
    }

    #[test]
    fn ignores_credits_otps_and_cashback() {
        let paste = [
            CREDIT,
            "Your OTP is 123456. Do not share it.",
            "Tk 50.00 cash back credited to your account",
            "Your one-time pin for card no 4xx***1xx is 4321",
            "Tk 2,000 deposited to A/C 1xxx***9xxx",
        ]
        .join("\n\n");
        let scan = scan(&paste, TODAY);
        assert_eq!(scan.ignored, 5);
        assert!(scan.found.is_empty());
        assert!(scan.leftovers.is_empty());
    }

    #[test]
    fn expense_templates_win_over_the_ignore_template() {
        let text = BKASH_PAYMENT.replace("is successful.", "is successful. Cashback Tk 5.00 credited.");
        assert_eq!(only(&text).template, "bkash_payment");
    }

    #[test]
    fn segments_a_multi_sms_paste_on_blank_lines_and_headers() {
        let paste =
            format!("{CITY_CARD}\n{MTB_CARD}\n\n\n{BKASH_PAYMENT}\r\n{BKASH_BILL}\n{BILL_GENERIC}\n{CITY_WITHDRAWAL}");
        let segments = segment(&paste);
        assert_eq!(segments.len(), 6, "{segments:#?}");
        assert!(segments[0].starts_with("14:05 03-Nov-26"));
        assert!(segments[1].starts_with("Successful purchase"));
        assert!(segments[2].starts_with("Payment of"));
        assert!(segments[3].starts_with("Bill successfully paid."));
        assert!(segments[4].starts_with("Bill payment of"));
        assert!(segments[5].starts_with("03-Nov-2026"));

        let scan = scan(&paste, TODAY);
        let templates: Vec<_> = scan.found.iter().map(|parsed| parsed.template).collect();
        assert_eq!(
            templates,
            [
                "city_card",
                "mtb_card",
                "bkash_payment",
                "bkash_bill",
                "bill_generic",
                "city_withdrawal"
            ]
        );
        assert_eq!(scan.ignored, 0);
        assert!(scan.leftovers.is_empty());
    }

    #[test]
    fn segment_drops_empty_input() {
        assert!(segment("").is_empty());
        assert!(segment("\n \n\r\n").is_empty());
        assert_eq!(segment("  one line  "), ["one line"]);
    }

    #[test]
    fn unmatched_sms_shaped_segments_are_redacted_leftovers() {
        let unknown = "Dear customer, Tk 1,250.00 debited from A/C 12345678901 for SAMPLE SHOP. Call 01755500101.";
        let paste = format!("{unknown}\n\nhello there, see you at 5\n\n{CITY_CARD}");
        let scan = scan(&paste, TODAY);
        assert_eq!(scan.found.len(), 1);
        assert_eq!(
            scan.leftovers,
            ["Dear customer, Tk 1,250.00 debited from A/C for SAMPLE SHOP. Call."]
        );
    }

    #[test]
    fn dates_in_the_future_or_too_old_make_leftovers() {
        let tomorrow = BKASH_PAYMENT.replace("05/11/2026", "21/11/2026");
        let today = BKASH_PAYMENT.replace("05/11/2026", "20/11/2026");
        let oldest = BKASH_PAYMENT.replace("05/11/2026", "16/10/2025");
        let too_old = BKASH_PAYMENT.replace("05/11/2026", "15/10/2025");

        assert_eq!(only(&today).date, TODAY);
        assert_eq!(only(&oldest).date, date(2025, 10, 16));
        for text in [tomorrow, too_old] {
            let scan = scan(&text, TODAY);
            assert!(scan.found.is_empty(), "{text}");
            assert_eq!(scan.leftovers.len(), 1);
            assert!(!scan.leftovers[0].contains("1,500"), "{}", scan.leftovers[0]);
        }
    }

    #[test]
    fn impossible_dates_and_times_make_leftovers() {
        for text in [
            BKASH_PAYMENT.replace("05/11/2026", "31/02/2026"),
            BKASH_PAYMENT.replace("21:02", "25:02"),
            MTB_CARD.replace("31-Oct-26", "31-Foo-26"),
            MTB_CARD.replace("07:37 pm", "13:37 pm"),
        ] {
            let scan = scan(&text, TODAY);
            assert!(scan.found.is_empty(), "{text}");
            assert_eq!(scan.leftovers.len(), 1, "{text}");
        }
    }

    #[test]
    fn every_template_compiles_and_has_a_unique_name() {
        assert_eq!(COMPILED.len(), TEMPLATES.len());
        let mut names: Vec<_> = TEMPLATES.iter().map(|template| template.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), TEMPLATES.len());
        assert_eq!(TEMPLATES.last().map(|template| template.action), Some(Action::Ignore));
    }

    #[test]
    fn spots_sms_shaped_text() {
        assert!(looks_like_sms("Tk 1,250.00 debited from your A/C for SAMPLE SHOP"));
        assert!(looks_like_sms("Your card no 4xx***1xx was charged BDT 500"));
        assert!(looks_like_sms("500 tk withdrawal from ATM"));
        assert!(!looks_like_sms("Was Tk 500 debited from my A/C?"));
        assert!(!looks_like_sms("show me the Tk 500 payment of last week"));
        assert!(!looks_like_sms("remind me: Tk 500 purchased gift"));
        assert!(!looks_like_sms("Tk 500 for lunch"));
        assert!(!looks_like_sms("debited 500 from account"));
    }

    const KNOWN: &[&str] = &["rickshaw", "meena bazar", "SAMPLE BISTRO", "Cash"];

    fn spend(text: &str) -> Option<(i64, String, String)> {
        cash_spend(text, KNOWN).map(|spend| (spend.amount_minor, spend.currency, spend.words))
    }

    #[test]
    fn reads_typed_cash_spends() {
        assert_eq!(spend("300 rickshaw"), Some((30_000, "BDT".into(), "rickshaw".into())));
        assert_eq!(
            spend("৳1,200 groceries"),
            Some((120_000, "BDT".into(), "groceries".into()))
        );
        assert_eq!(
            spend("tk.450 lunch with team"),
            Some((45_000, "BDT".into(), "lunch with team".into()))
        );
        assert_eq!(spend("250 taka tea"), Some((25_000, "BDT".into(), "tea".into())));
        assert_eq!(
            spend("$12.50 domain renewal"),
            Some((1_250, "USD".into(), "domain renewal".into()))
        );
        assert_eq!(
            spend("1500 Meena Bazar weekly"),
            Some((150_000, "BDT".into(), "Meena Bazar weekly".into()))
        );
        assert_eq!(
            spend("900 sample bistro"),
            Some((90_000, "BDT".into(), "sample bistro".into()))
        );
    }

    #[test]
    fn rejects_text_that_is_not_a_cash_spend() {
        for text in [
            "2 more reviews please",
            "5 minutes",
            "10 things to do today",
            "100 percent agree",
            "300 rickshaw?",
            "tk 300 for a very long rickshaw ride home",
            "rickshaw 300",
            "300",
            "tk 300",
            "0 rickshaw",
            "300 bazar",
        ] {
            assert_eq!(spend(text), None, "{text}");
        }
    }
}
