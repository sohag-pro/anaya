//! The code and secret guard. Source code, diffs, stack traces and secrets never go to a model
//! from the Assistant: the turn is refused before anything leaves.

use std::sync::LazyLock;

use regex::Regex;

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("guard pattern compiles")
}

static DIFF: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^(\+\+\+ |--- a/|@@ -[0-9]+(,[0-9]+)? \+[0-9]+)"));
static FENCE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^\s*(```|~~~)"));
static CODE_LINE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?x)^\s*(
            (pub\s+)?(fn|def|function|class|struct|impl|enum|interface|import|from\s+\S+\s+import|package|namespace|using|const|let|var|return|\#include|<\?php|public|private|protected|async\s+fn)\b
            | .*[;{]\s*$
            | \}\s*$
            | .*\)\s*=>\s*
        )",
    )
});
static SQL_LINE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)^\s*(select|insert\s+into|update\s+\w+\s+set|delete\s+from|create\s+table|alter\s+table|drop\s+table)\b",
    )
});
static ENV_LINE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*(export\s+)?[A-Z][A-Z0-9_]{2,}=\S*"));
static JSON_LINE: LazyLock<Regex> = LazyLock::new(|| pattern(r#"^\s*"[^"]+"\s*:\s*\S"#));
static FRAME: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"^\s+at\s+\S+.*[:(][0-9]+|^\s*File "[^"]+", line [0-9]+|^\s*#[0-9]+\s+\S+\.\w+[:(][0-9]+|^\s*[0-9]+:\s+0x[0-9a-f]+"#,
    )
});
static CODE_PATH: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)\b[\w./-]+/[\w.-]+\.(rs|php|js|mjs|ts|tsx|jsx|py|rb|go|java|kt|swift|c|cc|cpp|h|hpp|cs|sh|vue|svelte)\b",
    )
});
static SECRET: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)\b(sk-or-v1-[a-z0-9]{8,}|sk-ant-[a-z0-9_-]{8,}|sk-[a-z0-9]{20,}|gh[pousr]_[a-z0-9]{20,}|xox[abpr]-[a-z0-9-]{10,}|akia[0-9a-z]{16})|-----BEGIN [A-Z ]*PRIVATE KEY-----|\b(password|passwd|pwd|secret|token|api[_-]?key|access[_-]?key)\s*[:=]\s*\S{4,}",
    )
});

const PUNCTUATION: &[char] = &['{', '}', '(', ')', ';', '=', '<', '>', '[', ']', ','];

/// Why the text may not go to a model, or None when it may.
pub fn check(text: &str) -> Option<&'static str> {
    if DIFF.is_match(text) {
        return Some("diff");
    }
    if FENCE.is_match(text) {
        return Some("code_block");
    }
    if code_lines(text) {
        return Some("code_lines");
    }
    if text.lines().filter(|line| FRAME.is_match(line)).count() >= 3 {
        return Some("stack_trace");
    }
    if CODE_PATH.is_match(text) {
        return Some("code_path");
    }
    if SECRET.is_match(text) {
        return Some("secret");
    }
    None
}

fn code_lines(text: &str) -> bool {
    let lines: Vec<&str> = text.lines().collect();
    let count = |re: &Regex| lines.iter().filter(|line| re.is_match(line)).count();
    let minified = lines
        .iter()
        .any(|line| line.chars().count() > 200 && line.chars().filter(|c| PUNCTUATION.contains(c)).count() >= 15);
    count(&CODE_LINE) >= 6 || minified || count(&SQL_LINE) >= 3 || count(&ENV_LINE) >= 3 || count(&JSON_LINE) >= 3
}

#[cfg(test)]
mod tests {
    use super::check;

    #[test]
    fn plain_questions_pass() {
        assert_eq!(check("What did I note about green tea?"), None);
        assert_eq!(check("Remind me to pay the internet bill; it is due Friday."), None);
        assert_eq!(check("Read notes.md and plan.txt"), None);
    }

    #[test]
    fn code_and_secrets_are_caught() {
        assert_eq!(
            check("--- a/src/main.rs\n+++ b/src/main.rs\n@@ -1,2 +1,3 @@"),
            Some("diff")
        );
        assert_eq!(check("Look:\n```\nfn main() {}\n```"), Some("code_block"));
        let rust = "fn main() {\n    let x = 1;\n    let y = 2;\n    println!(\"{x}\");\n    return;\n}\n";
        assert_eq!(check(rust), Some("code_lines"));
        assert_eq!(
            check("SELECT * FROM users;\nSELECT 1;\nDELETE FROM tasks WHERE id = 3"),
            Some("code_lines")
        );
        assert_eq!(check("APP_KEY=abc\nDB_HOST=x\nDB_PORT=5432"), Some("code_lines"));
        assert_eq!(
            check("Error\n    at run (app.js:10:4)\n    at main (app.js:20:1)\n    at boot (index.js:3:9)"),
            Some("stack_trace")
        );
        assert_eq!(check("Why does src/http/handlers/tasks.rs fail?"), Some("code_path"));
        assert_eq!(check("my key is sk-or-v1-abcdef1234567890"), Some("secret"));
        assert_eq!(check("password: hunter22"), Some("secret"));
    }
}
