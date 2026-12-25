//! What a `claude -p --output-format json` run printed, and what kind of failure it was.

use serde_json::Value;

/// Tokens a run used, as the CLI reports them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    pub input: i64,
    pub output: i64,
    pub cache_read: i64,
    pub cache_creation: i64,
}

/// A run's parsed result. `is_error` comes from the CLI's own result object.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Parsed {
    pub text: String,
    pub is_error: bool,
    pub usage: Usage,
    pub cost_usd: f64,
    pub session_id: Option<String>,
    pub duration_ms: Option<i64>,
    pub model: Option<String>,
}

fn int(value: &Value) -> i64 {
    value.as_i64().unwrap_or(0)
}

fn result_object(stdout: &str) -> Option<Value> {
    let trimmed = stdout.trim();
    if let Ok(value) = serde_json::from_str::<Value>(trimmed)
        && value.is_object()
    {
        return Some(value);
    }
    // Some versions print progress lines before the result: take the last object that parses.
    trimmed
        .lines()
        .rev()
        .filter_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
        .find(|value| value.is_object() && (value.get("result").is_some() || value.get("is_error").is_some()))
}

/// Reads the CLI's JSON result. `None` when stdout holds no result object.
pub fn parse(stdout: &str) -> Option<Parsed> {
    let value = result_object(stdout)?;
    let usage = &value["usage"];
    let model = value["modelUsage"]
        .as_object()
        .and_then(|models| models.keys().next().cloned())
        .or_else(|| value["model"].as_str().map(str::to_owned));
    Some(Parsed {
        text: value["result"].as_str().unwrap_or_default().to_owned(),
        is_error: value["is_error"].as_bool().unwrap_or(false)
            || value["subtype"].as_str().is_some_and(|s| s.starts_with("error")),
        usage: Usage {
            input: int(&usage["input_tokens"]),
            output: int(&usage["output_tokens"]),
            cache_read: int(&usage["cache_read_input_tokens"]),
            cache_creation: int(&usage["cache_creation_input_tokens"]),
        },
        cost_usd: value["total_cost_usd"].as_f64().unwrap_or(0.0),
        session_id: value["session_id"].as_str().map(str::to_owned),
        duration_ms: value["duration_ms"].as_i64(),
        model,
    })
}

/// Why a run failed, which decides what the billing router does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The API key's credit is used up, or its spend cap is reached.
    CreditExhausted,
    /// The subscription's plan limit is reached.
    LimitHit,
    /// The subscription login is gone: expired, revoked or never made.
    LoggedOut,
    /// The API key was rejected.
    Auth,
    /// The request is too large for the API.
    TooLarge,
    /// Busy, overloaded or a server fault: worth a retry.
    Transient,
    /// Anything else.
    Other,
}

/// The HTTP status in an error such as `API Error: 529 {...}` or `status code 401`.
fn status(text: &str) -> Option<u16> {
    for marker in ["api error: ", "status code ", "\"status\":", "status: "] {
        if let Some(start) = text.find(marker) {
            let digits: String = text[start + marker.len()..]
                .trim_start()
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            if digits.len() == 3 {
                return digits.parse().ok();
            }
        }
    }
    None
}

/// Sorts a failure's text. Checked in order, so a credit message never reads as a plan limit.
pub fn classify(text: &str) -> Failure {
    let text = text.to_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|needle| text.contains(needle));
    if has(&[
        "credit balance is too low",
        "billing_error",
        "reached your specified usage limit",
    ]) {
        return Failure::CreditExhausted;
    }
    if has(&[
        "usage limit reached",
        "limit reached|",
        "hit your limit",
        "5-hour limit reached",
        "weekly limit reached",
    ]) {
        return Failure::LimitHit;
    }
    if has(&[
        "not logged in",
        "please run /login",
        "oauth token has expired",
        "oauth token has been revoked",
        "token has been revoked",
        "invalid bearer token",
    ]) {
        return Failure::LoggedOut;
    }
    let code = status(&text);
    if code == Some(401) || has(&["invalid api key", "invalid x-api-key", "authentication_error"]) {
        return Failure::Auth;
    }
    if code == Some(413) || has(&["request_too_large", "prompt is too long"]) {
        return Failure::TooLarge;
    }
    if matches!(code, Some(429 | 500..=599))
        || has(&["overloaded", "rate_limit_error", "api_error", "internal server error"])
    {
        return Failure::Transient;
    }
    Failure::Other
}

/// The text worth classifying: the CLI's own error result first, then stderr, then stdout.
pub fn error_text(parsed: Option<&Parsed>, stdout: &str, stderr: &str) -> String {
    if let Some(parsed) = parsed
        && parsed.is_error
        && !parsed.text.trim().is_empty()
    {
        return parsed.text.trim().to_owned();
    }
    if !stderr.trim().is_empty() {
        return stderr.trim().to_owned();
    }
    stdout.trim().to_owned()
}

/// Whether `claude auth status` says the login works: `None` when its answer can't be read.
pub fn logged_in(output: &str) -> Option<bool> {
    let output = output.trim();
    if let Ok(value) = serde_json::from_str::<Value>(output)
        && let Some(flag) = value["loggedIn"].as_bool()
    {
        return Some(flag);
    }
    let lower = output.to_lowercase();
    if let Some(start) = lower.find("\"loggedin\"") {
        let rest = lower[start + 10..].trim_start().trim_start_matches(':').trim_start();
        if rest.starts_with("true") {
            return Some(true);
        }
        if rest.starts_with("false") {
            return Some(false);
        }
    }
    lower
        .lines()
        .any(|line| line.trim_start().starts_with("not logged in"))
        .then_some(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_result_reads_text_usage_and_cost() {
        let out = r#"{"type":"result","subtype":"success","is_error":false,"duration_ms":2345,"result":"OK","session_id":"s-1","total_cost_usd":0.0125,"usage":{"input_tokens":12,"cache_creation_input_tokens":3,"cache_read_input_tokens":40,"output_tokens":5},"modelUsage":{"claude-haiku-5-5":{}}}"#;
        let parsed = parse(out).unwrap();
        assert_eq!(parsed.text, "OK");
        assert!(!parsed.is_error);
        assert_eq!(
            parsed.usage,
            Usage {
                input: 12,
                output: 5,
                cache_read: 40,
                cache_creation: 3
            }
        );
        assert_eq!(parsed.cost_usd, 0.0125);
        assert_eq!(parsed.session_id.as_deref(), Some("s-1"));
        assert_eq!(parsed.model.as_deref(), Some("claude-haiku-5-5"));
    }

    #[test]
    fn the_last_result_line_wins_over_progress() {
        let out = "starting\n{\"type\":\"system\"}\n{\"type\":\"result\",\"is_error\":true,\"result\":\"Credit balance is too low\"}\n";
        let parsed = parse(out).unwrap();
        assert!(parsed.is_error);
        assert_eq!(parsed.text, "Credit balance is too low");
        assert_eq!(parse("not json at all"), None);
    }

    #[test]
    fn failures_sort_into_what_the_router_does() {
        let cases = [
            ("Credit balance is too low", Failure::CreditExhausted),
            (
                r#"API Error: 400 {"type":"error","error":{"type":"billing_error"}}"#,
                Failure::CreditExhausted,
            ),
            (
                "You have reached your specified usage limit for this month",
                Failure::CreditExhausted,
            ),
            ("Claude AI usage limit reached|1767225600", Failure::LimitHit),
            ("You've hit your limit · resets 5pm", Failure::LimitHit),
            ("Invalid API key · Please run /login", Failure::LoggedOut),
            ("Not logged in · Please run /login", Failure::LoggedOut),
            ("OAuth token has expired. Please obtain a new token", Failure::LoggedOut),
            (
                r#"API Error: 401 {"error":{"type":"authentication_error"}}"#,
                Failure::Auth,
            ),
            ("invalid x-api-key", Failure::Auth),
            (
                r#"API Error: 413 {"error":{"type":"request_too_large"}}"#,
                Failure::TooLarge,
            ),
            ("Prompt is too long", Failure::TooLarge),
            (
                r#"API Error: 529 {"error":{"type":"overloaded_error"}}"#,
                Failure::Transient,
            ),
            ("API Error: 429 rate_limit_error", Failure::Transient),
            ("API Error: 503 Service Unavailable", Failure::Transient),
            ("Something odd happened", Failure::Other),
        ];
        for (text, want) in cases {
            assert_eq!(classify(text), want, "{text}");
        }
    }

    #[test]
    fn the_error_text_prefers_the_cli_result() {
        let parsed = Parsed {
            text: "Credit balance is too low".into(),
            is_error: true,
            ..Parsed::default()
        };
        assert_eq!(error_text(Some(&parsed), "{}", "noise"), "Credit balance is too low");
        assert_eq!(error_text(None, "out", " err "), "err");
        assert_eq!(error_text(None, " out ", ""), "out");
    }

    #[test]
    fn auth_status_reads_json_text_or_nothing() {
        assert_eq!(
            logged_in(r#"{"loggedIn": true, "authMethod": "claude.ai"}"#),
            Some(true)
        );
        assert_eq!(logged_in(r#"{"loggedIn":false}"#), Some(false));
        assert_eq!(logged_in("warning\n{\"loggedIn\": false,"), Some(false));
        assert_eq!(logged_in("Not logged in. Run claude to sign in."), Some(false));
        assert_eq!(logged_in("something else"), None);
    }
}
