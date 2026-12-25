//! The gate: decides whether a mail needs the owner now, can wait for the digest, or can be
//! ignored. Owner rules come first, then a model's three-way choice, then urgent keywords.

use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;

use crate::llm::{self, Purpose};
use crate::models::{RuleKind, Verdict};

/// Words that make a mail urgent when no model can judge it, and keep bulk mail from being ignored.
pub const URGENT_KEYWORDS: &[&str] = &[
    "urgent",
    "asap",
    "deadline",
    "overdue",
    "action required",
    "invoice",
    "payment",
    "failed charge",
    "payment failed",
    "declined",
    "security alert",
    "sign-in",
    "new login",
    "password",
    "verification code",
    "2fa",
    "locked",
    "suspended",
    "incident",
    "outage",
    "is down",
    "alert",
    "pci",
    "compliance",
    "breach",
];

/// The least confidence at which the model's choice is used.
pub const CONFIDENCE_FLOOR: f64 = 0.6;

static URGENT: LazyLock<Regex> = LazyLock::new(|| {
    let words: Vec<String> = URGENT_KEYWORDS.iter().map(|word| regex::escape(word)).collect();
    Regex::new(&format!(r"(?i)\b({})\b", words.join("|"))).expect("valid regex")
});

pub const NOW_OPTION: &str = "Needs the reader soon: a real person directly asks them for something or sets a deadline for today or tomorrow; money or account security (payment due or failed, invoice, unusual sign-in, password or 2FA change, account locked); a production outage, incident, customer-impacting problem or compliance / PCI finding; or an important contact asking something. Not routine notifications or FYI updates.";
pub const DIGEST_OPTION: &str = "Worth knowing but can wait a few hours: a personal or work message with no urgent ask, a useful update, a confirmation, a meeting change, a reply in an ongoing thread. Not marketing.";
pub const IGNORE_OPTION: &str = "Not worth reading: newsletters, promotions, marketing, social network notifications, automated receipts with nothing to act on, cold sales outreach, spam.";

pub fn is_urgent(text: &str) -> bool {
    URGENT.is_match(text)
}

/// Whether a rule pattern covers an address: the same address, or `@domain` for any address there.
pub fn pattern_matches(pattern: &str, email: &str) -> bool {
    let pattern = pattern.trim().to_lowercase();
    let email = email.trim().to_lowercase();
    if pattern.is_empty() || email.is_empty() {
        return false;
    }
    if pattern.starts_with('@') {
        email.ends_with(&pattern)
    } else {
        email == pattern
    }
}

/// Cleans what the owner typed as a rule: an address or `@domain`, lowercased. None when it is
/// neither.
pub fn normalize_pattern(input: &str) -> Option<String> {
    let pattern = input.trim().to_lowercase();
    let pattern = pattern.strip_prefix("mailto:").map(str::to_owned).unwrap_or(pattern);
    if pattern.len() > 255 || pattern.chars().any(char::is_whitespace) {
        return None;
    }
    let (_, domain) = pattern.split_once('@')?;
    let domain_ok = domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains('@')
        && domain
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    domain_ok.then_some(pattern)
}

/// What the rules alone say about a mail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleOutcome {
    /// Skip it, for this reason.
    Ignore(&'static str),
    /// Let the model or the keywords decide. A VIP sender is never ignored.
    Judge { vip: bool },
}

/// Owner rules: a muted sender is ignored; a VIP sender, by rule or in People, is never ignored;
/// bulk mail without an urgent word is ignored.
pub fn by_rules(
    rules: &[(RuleKind, String)],
    from: Option<&str>,
    bulk: bool,
    text: &str,
    person_vip: bool,
) -> RuleOutcome {
    let from = from.unwrap_or_default();
    let has = |kind: RuleKind| {
        rules
            .iter()
            .any(|(rule_kind, pattern)| *rule_kind == kind && pattern_matches(pattern, from))
    };
    if has(RuleKind::Mute) {
        return RuleOutcome::Ignore("Muted sender");
    }
    let vip = person_vip || has(RuleKind::Vip);
    if bulk && !vip && !is_urgent(text) {
        return RuleOutcome::Ignore("Bulk mail");
    }
    RuleOutcome::Judge { vip }
}

/// The keyword fallback: urgent words mean now, anything else waits for the digest.
pub fn fallback(text: &str) -> Verdict {
    if is_urgent(text) { Verdict::Now } else { Verdict::Digest }
}

/// A VIP sender's mail is never ignored.
pub fn floor(verdict: Verdict, vip: bool) -> Verdict {
    if vip && verdict == Verdict::Ignore {
        Verdict::Digest
    } else {
        verdict
    }
}

#[derive(Debug, Deserialize)]
struct Choice {
    choice: String,
    #[serde(default)]
    confidence: Option<f64>,
}

/// Reads the model's answer. None unless it is one of the three choices with enough confidence.
pub fn read_choice(text: &str) -> Option<(Verdict, f64)> {
    let choice: Choice = llm::parse_json(text)?;
    let verdict = match choice.choice.trim().to_ascii_lowercase().as_str() {
        "now" => Verdict::Now,
        "digest" => Verdict::Digest,
        "ignore" => Verdict::Ignore,
        _ => return None,
    };
    let confidence = choice.confidence.unwrap_or(0.0).clamp(0.0, 1.0);
    (confidence >= CONFIDENCE_FLOOR).then_some((verdict, confidence))
}

fn system_prompt() -> String {
    format!(
        "You sort one email for a busy engineering lead. Choose exactly one option.\n\n\
         now: {NOW_OPTION}\n\n\
         digest: {DIGEST_OPTION}\n\n\
         ignore: {IGNORE_OPTION}\n\n\
         Answer as {{\"choice\": \"now\" | \"digest\" | \"ignore\", \"confidence\": a number from 0 to 1}}."
    )
}

/// Asks a free model. None when no model answers or it isn't sure enough.
pub async fn ask_model(from: &str, subject: &str, body: &str) -> Option<(Verdict, f64)> {
    let excerpt: String = body.chars().take(2_000).collect();
    let answer = llm::ask(Purpose::MailGate)
        .system(system_prompt())
        .user(format!("From: {from}\nSubject: {subject}\n\n{excerpt}"))
        .json()
        .send()
        .await
        .ok()?;
    read_choice(&answer.text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> Vec<(RuleKind, String)> {
        vec![
            (RuleKind::Mute, "@promo.example".into()),
            (RuleKind::Vip, "boss@work.example".into()),
        ]
    }

    #[test]
    fn patterns_match_an_address_or_a_domain() {
        assert!(pattern_matches("@promo.example", "Deals@Promo.Example"));
        assert!(!pattern_matches("@promo.example", "a@notpromo.example.com"));
        assert!(pattern_matches("boss@work.example", "BOSS@work.example"));
        assert!(!pattern_matches("boss@work.example", "other@work.example"));
    }

    #[test]
    fn rule_patterns_are_cleaned() {
        assert_eq!(normalize_pattern(" @Promo.Example "), Some("@promo.example".into()));
        assert_eq!(
            normalize_pattern("mailto:Sam@Example.com"),
            Some("sam@example.com".into())
        );
        assert_eq!(normalize_pattern("example.com"), None);
        assert_eq!(normalize_pattern("a b@example.com"), None);
        assert_eq!(normalize_pattern("@localhost"), None);
    }

    #[test]
    fn muted_and_bulk_mail_is_ignored() {
        assert_eq!(
            by_rules(&rules(), Some("deals@promo.example"), false, "hello", false),
            RuleOutcome::Ignore("Muted sender")
        );
        assert_eq!(
            by_rules(&rules(), Some("news@list.example"), true, "Our weekly roundup", false),
            RuleOutcome::Ignore("Bulk mail")
        );
        assert_eq!(
            by_rules(
                &rules(),
                Some("news@list.example"),
                true,
                "Payment failed for your plan",
                false
            ),
            RuleOutcome::Judge { vip: false },
            "an urgent word keeps bulk mail"
        );
    }

    #[test]
    fn vip_senders_are_never_ignored() {
        assert_eq!(
            by_rules(&rules(), Some("boss@work.example"), true, "fyi", false),
            RuleOutcome::Judge { vip: true }
        );
        assert_eq!(
            by_rules(&[], Some("friend@example.com"), false, "hi", true),
            RuleOutcome::Judge { vip: true }
        );
        assert_eq!(floor(Verdict::Ignore, true), Verdict::Digest);
        assert_eq!(floor(Verdict::Ignore, false), Verdict::Ignore);
        assert_eq!(floor(Verdict::Now, true), Verdict::Now);
    }

    #[test]
    fn keywords_decide_when_no_model_can() {
        assert_eq!(fallback("Action required: renew your domain"), Verdict::Now);
        assert_eq!(fallback("Your sign-in from a new device"), Verdict::Now);
        assert_eq!(fallback("The API is down"), Verdict::Now);
        assert_eq!(fallback("Lunch on Friday?"), Verdict::Digest);
        assert_eq!(fallback("Alerting is fun"), Verdict::Digest, "whole words only");
    }

    #[test]
    fn the_model_choice_needs_confidence() {
        assert_eq!(
            read_choice(r#"{"choice": "now", "confidence": 0.9}"#),
            Some((Verdict::Now, 0.9))
        );
        assert_eq!(read_choice(r#"{"choice": "ignore", "confidence": 0.4}"#), None);
        assert_eq!(read_choice(r#"{"choice": "maybe", "confidence": 0.9}"#), None);
        assert_eq!(read_choice("no json"), None);
    }
}
