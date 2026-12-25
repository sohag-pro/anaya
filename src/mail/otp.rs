//! Verification-code mail. The code is read here and never sent to a model: the summary is
//! built from the code, its expiry and the platform.

use std::sync::LazyLock;

use regex::Regex;

static SIGNAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(one[- ]time (password|code|pin|passcode)|(verification|security|login|sign[- ]in|access|confirmation) code|otp|2fa|two[- ]factor|passcode|verify your|confirm your identity)\b",
    )
    .expect("valid regex")
});
static BEFORE_IS_YOUR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(\d{4,8})\s+is\s+your\b").expect("valid regex"));
static AFTER_WORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:\b(?:code|otp|pin|passcode|password|is)\b|:)\s*(?:is\s*)?[:\-]?\s*(\d{4,8})\b")
        .expect("valid regex")
});
static SPLIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d{3})[ -](\d{3})\b").expect("valid regex"));
static EXPIRY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:expires?(?:\s+in)?|valid\s+for|within|good\s+for)\s+(\d{1,3})\s*(seconds?|secs?|minutes?|mins?|hours?|hrs?)\b",
    )
    .expect("valid regex")
});
static EXPIRY_DASHED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(\d{1,3})-(second|minute|hour)\b").expect("valid regex"));

/// A code read from a mail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Otp {
    pub code: String,
    /// Such as "10 minutes".
    pub expiry: Option<String>,
    pub platform: String,
}

/// Whether the subject or body reads like a verification-code mail.
pub fn is_otp(subject: &str, body: &str) -> bool {
    SIGNAL.is_match(subject) || SIGNAL.is_match(body)
}

fn code_in(text: &str) -> Option<String> {
    if let Some(found) = BEFORE_IS_YOUR.captures(text) {
        return Some(found[1].to_owned());
    }
    if let Some(found) = AFTER_WORD.captures(text) {
        return Some(found[1].to_owned());
    }
    SPLIT.captures(text).map(|found| format!("{}{}", &found[1], &found[2]))
}

fn unit(word: &str) -> &'static str {
    match word.to_ascii_lowercase().chars().next() {
        Some('s') => "second",
        Some('m') => "minute",
        _ => "hour",
    }
}

fn expiry_in(text: &str) -> Option<String> {
    let (count, word) = if let Some(found) = EXPIRY.captures(text) {
        (found[1].parse::<u32>().ok()?, unit(&found[2]))
    } else {
        let found = EXPIRY_DASHED.captures(text)?;
        (found[1].parse::<u32>().ok()?, unit(&found[2]))
    };
    Some(if count == 1 {
        format!("1 {word}")
    } else {
        format!("{count} {word}s")
    })
}

/// The platform a code is for: the sender's display name, else its domain.
pub fn platform(from_name: Option<&str>, from_email: Option<&str>) -> String {
    if let Some(name) = from_name.map(str::trim).filter(|name| !name.is_empty()) {
        return name.to_owned();
    }
    from_email
        .and_then(|email| email.rsplit_once('@'))
        .map(|(_, domain)| domain.to_owned())
        .unwrap_or_else(|| "Unknown sender".to_owned())
}

/// Reads the code, expiry and platform from a verification mail. None when the mail is not one,
/// or no code can be found.
pub fn extract(subject: &str, body: &str, from_name: Option<&str>, from_email: Option<&str>) -> Option<Otp> {
    if !is_otp(subject, body) {
        return None;
    }
    let code = code_in(subject).or_else(|| code_in(body))?;
    Some(Otp {
        code,
        expiry: expiry_in(body).or_else(|| expiry_in(subject)),
        platform: platform(from_name, from_email),
    })
}

/// The summary shown for a verification mail: the code first, then the expiry and the subject.
pub fn summary(otp: &Otp, subject: &str) -> String {
    let mut lines = vec![format!("Code {} for {}", otp.code, otp.platform)];
    if let Some(expiry) = &otp.expiry {
        lines.push(format!("Expires in {expiry}"));
    }
    let subject = subject.trim();
    if !subject.is_empty() {
        lines.push(subject.chars().take(140).collect());
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_found_in_common_shapes() {
        let read = |subject: &str, body: &str| extract(subject, body, Some("Example"), None).map(|otp| otp.code);
        assert_eq!(
            read(
                "Your verification code",
                "Your code is 482913. It expires in 10 minutes."
            ),
            Some("482913".into())
        );
        assert_eq!(read("Sign in", "Use OTP: 7731 to sign in."), Some("7731".into()));
        assert_eq!(read("Your one-time password", "123 456"), Some("123456".into()));
        assert_eq!(read("Login code", "90210 is your login code"), Some("90210".into()));
        assert_eq!(read("Weekly news", "Read 12345 stories"), None, "no signal, no code");
        assert_eq!(read("Your security code", "We couldn't send it."), None, "no digits");
    }

    #[test]
    fn expiry_and_platform_are_read() {
        let otp = extract(
            "Confirm your identity",
            "Your code: 551204. This 10-minute code keeps your account safe.",
            None,
            Some("no-reply@accounts.example.com"),
        )
        .expect("an otp");
        assert_eq!(otp.code, "551204");
        assert_eq!(otp.expiry.as_deref(), Some("10 minutes"));
        assert_eq!(otp.platform, "accounts.example.com");

        let otp = extract("2FA", "Code: 4410, valid for 1 hour", Some("Sample Cloud"), None).unwrap();
        assert_eq!(otp.expiry.as_deref(), Some("1 hour"));
        assert_eq!(otp.platform, "Sample Cloud");
    }

    #[test]
    fn the_summary_leads_with_the_code() {
        let otp = Otp {
            code: "482913".into(),
            expiry: Some("10 minutes".into()),
            platform: "Example".into(),
        };
        assert_eq!(
            summary(&otp, "Your verification code"),
            "Code 482913 for Example\nExpires in 10 minutes\nYour verification code"
        );
    }
}
