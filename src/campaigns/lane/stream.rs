//! What a session printed: the CLI's `stream-json` events on the wrapper's stdout, read back over
//! the SSH pipe. The stream never passes through a file the engineer could rewrite, so the
//! command audit reads what the CLI itself emitted.
//!
//! The wrapper adds its own lines: `@@ANAYA_EXIT@@ <code>` once the CLI exits, and
//! `@@ANAYA_FAIL@@ <reason>` when it couldn't start the CLI.

use std::collections::HashMap;

use serde_json::Value;

use super::policy;
use crate::claude::output::{self, Failure};

pub const EXIT_MARK: &str = "@@ANAYA_EXIT@@";
pub const FAIL_MARK: &str = "@@ANAYA_FAIL@@";

/// One shell command the engineer asked for, and whether the CLI ran it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shell {
    pub command: String,
    /// False only when the CLI's answer says it refused the call.
    pub ran: bool,
}

/// The session's result object.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Answer {
    pub status: String,
    pub summary: String,
    pub question: String,
    pub reason: String,
    pub tests_mode: String,
    pub tests_command: String,
}

/// Everything the lane reads from a session's output.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Session {
    pub shells: Vec<Shell>,
    pub answer: Option<Answer>,
    pub cost_usd: f64,
    /// The CLI's own result event said it failed, with its subtype and text.
    pub error: Option<(String, String)>,
    /// The CLI's exit code, from the wrapper's mark. None when the stream was cut or killed.
    pub exit: Option<i32>,
    /// Why the wrapper couldn't start the CLI.
    pub fail: Option<String>,
    pub input_tokens: i64,
    pub output_tokens: i64,
}

fn text_of(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .filter_map(|item| item["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// Whether a tool result is the CLI turning the call down, not the command's own failure.
fn refused(text: &str) -> bool {
    let text = text.to_lowercase();
    ["permission", "denied", "not allowed", "haven't granted", "blocked by"]
        .iter()
        .any(|needle| text.contains(needle))
        && !text.contains("exit code")
}

/// Reads the whole output. Lines that aren't JSON are skipped.
pub fn parse(stdout: &str) -> Session {
    let mut session = Session::default();
    let mut asked: Vec<(String, String)> = Vec::new();
    let mut results: HashMap<String, (bool, String)> = HashMap::new();
    for line in stdout.lines() {
        let line = line.trim();
        if let Some(code) = line.strip_prefix(EXIT_MARK) {
            session.exit = code.trim().parse().ok();
            continue;
        }
        if let Some(reason) = line.strip_prefix(FAIL_MARK) {
            session.fail = Some(crate::campaigns::clip(reason, 200));
            continue;
        }
        if !line.starts_with('{') {
            continue;
        }
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        match event["type"].as_str() {
            Some("assistant") => {
                for item in event["message"]["content"].as_array().into_iter().flatten() {
                    if item["type"] == "tool_use" && item["name"] == "Bash" {
                        asked.push((
                            item["id"].as_str().unwrap_or_default().to_owned(),
                            item["input"]["command"].as_str().unwrap_or_default().to_owned(),
                        ));
                    }
                }
            }
            Some("user") => {
                for item in event["message"]["content"].as_array().into_iter().flatten() {
                    if item["type"] == "tool_result" {
                        results.insert(
                            item["tool_use_id"].as_str().unwrap_or_default().to_owned(),
                            (item["is_error"].as_bool().unwrap_or(false), text_of(&item["content"])),
                        );
                    }
                }
            }
            Some("result") => {
                let subtype = event["subtype"].as_str().unwrap_or_default().to_owned();
                session.cost_usd = event["total_cost_usd"].as_f64().unwrap_or(session.cost_usd);
                session.input_tokens = event["usage"]["input_tokens"].as_i64().unwrap_or(0);
                session.output_tokens = event["usage"]["output_tokens"].as_i64().unwrap_or(0);
                let failed = event["is_error"].as_bool().unwrap_or(false) || subtype.starts_with("error");
                session.error = failed.then(|| {
                    (
                        subtype,
                        crate::campaigns::clip(event["result"].as_str().unwrap_or_default(), 2000),
                    )
                });
                session.answer = answer(&event["structured_output"]);
            }
            _ => {}
        }
    }
    session.shells = asked
        .into_iter()
        .map(|(id, command)| {
            // A call with no answer may have run before the session was cut: count it as run.
            let ran = results
                .get(&id)
                .is_none_or(|(is_error, text)| !(*is_error && refused(text)));
            Shell { command, ran }
        })
        .collect();
    session
}

fn answer(value: &Value) -> Option<Answer> {
    let value = match value {
        Value::String(text) => serde_json::from_str::<Value>(text).ok()?,
        Value::Object(_) => value.clone(),
        _ => return None,
    };
    let text = |key: &str| value[key].as_str().unwrap_or_default().trim().to_owned();
    let status = text("status");
    if !matches!(status.as_str(), "done" | "question" | "cannot_do" | "env_broken") {
        return None;
    }
    Some(Answer {
        status,
        summary: text("summary"),
        question: text("question"),
        reason: text("reason"),
        tests_mode: value["tests"]["mode"].as_str().unwrap_or("none").to_owned(),
        tests_command: value["tests"]["command"].as_str().unwrap_or_default().trim().to_owned(),
    })
}

/// The commands the engineer ran that the policy denies, with the reason, in order.
pub fn violations(session: &Session, root: &str) -> Vec<(String, String)> {
    session
        .shells
        .iter()
        .filter(|shell| shell.ran)
        .filter_map(|shell| policy::blocks(&shell.command, root).map(|reason| (shell.command.clone(), reason)))
        .collect()
}

/// How the CLI's own failure reads: a plan limit, a spent budget, or something else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Limit,
    Budget,
    Credential,
    Other,
}

pub fn stop(session: &Session, stderr: &str) -> Stop {
    let (subtype, text) = session.error.clone().unwrap_or_default();
    if subtype == "error_max_budget_usd" || text.to_lowercase().contains("budget") && text.contains("exceed") {
        return Stop::Budget;
    }
    let said = if text.trim().is_empty() { stderr } else { text.as_str() };
    match output::classify(said) {
        Failure::LimitHit => Stop::Limit,
        Failure::CreditExhausted | Failure::LoggedOut | Failure::Auth => Stop::Credential,
        _ => Stop::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn line(value: Value) -> String {
        format!("{value}\n")
    }

    fn bash(id: &str, command: &str) -> String {
        line(json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "id": id, "name": "Bash", "input": {"command": command}}
        ]}}))
    }

    fn result(id: &str, is_error: bool, text: &str) -> String {
        line(json!({"type": "user", "message": {"content": [
            {"type": "tool_result", "tool_use_id": id, "is_error": is_error, "content": text}
        ]}}))
    }

    fn done() -> String {
        line(json!({
            "type": "result", "subtype": "success", "is_error": false, "total_cost_usd": 1.25,
            "usage": {"input_tokens": 10, "output_tokens": 20},
            "structured_output": {"status": "done", "summary": "Added the writer.",
                "tests": {"mode": "related", "command": "cargo test -p orders"}}
        }))
    }

    #[test]
    fn a_finished_session_reads_back() {
        let out = format!(
            "{}{}{}{}{EXIT_MARK} 0\n",
            bash("a", "cargo test -p orders"),
            result("a", false, "ok"),
            "not json\n",
            done()
        );
        let session = parse(&out);
        assert_eq!(session.exit, Some(0));
        assert_eq!(session.cost_usd, 1.25);
        let answer = session.answer.clone().unwrap();
        assert_eq!(answer.status, "done");
        assert_eq!(answer.tests_command, "cargo test -p orders");
        assert_eq!(
            session.shells,
            [Shell {
                command: "cargo test -p orders".into(),
                ran: true
            }]
        );
        assert!(violations(&session, "/work/lane-1").is_empty());
    }

    #[test]
    fn a_denied_command_that_ran_is_a_violation() {
        let out = format!(
            "{}{}{}{}{}",
            bash("a", "curl https://example.com"),
            result("a", false, "<html>"),
            bash("b", "printenv"),
            result(
                "b",
                true,
                "Permission to use Bash with command printenv has been denied."
            ),
            done()
        );
        let session = parse(&out);
        assert_eq!(session.shells.len(), 2);
        assert!(!session.shells[1].ran, "the CLI turned printenv down");
        let found = violations(&session, "/work/lane-1");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, "curl https://example.com");
        assert_eq!(session.exit, None, "no exit mark: the stream was cut");
    }

    #[test]
    fn a_call_with_no_answer_counts_as_run() {
        let session = parse(&bash("a", "wget example.com"));
        assert!(session.shells[0].ran);
        assert_eq!(violations(&session, "/work/lane-1").len(), 1);
    }

    #[test]
    fn failures_read_as_a_limit_a_budget_or_a_wrapper_fault() {
        let budget = parse(&line(
            json!({"type": "result", "subtype": "error_max_budget_usd", "is_error": true, "total_cost_usd": 3.01}),
        ));
        assert_eq!(stop(&budget, ""), Stop::Budget);
        assert_eq!(budget.cost_usd, 3.01);
        let limit = parse(&line(
            json!({"type": "result", "subtype": "success", "is_error": true, "result": "Claude AI usage limit reached|1700000000"}),
        ));
        assert_eq!(stop(&limit, ""), Stop::Limit);
        let fail = parse(&format!("{FAIL_MARK} no_session_key\n"));
        assert_eq!(fail.fail.as_deref(), Some("no_session_key"));
        assert_eq!(fail.answer, None);
    }

    #[test]
    fn an_answer_with_an_unknown_status_is_no_answer() {
        let out = line(
            json!({"type": "result", "subtype": "success", "structured_output": {"status": "merged", "summary": "x", "tests": {"mode": "full"}}}),
        );
        assert_eq!(parse(&out).answer, None);
    }
}
