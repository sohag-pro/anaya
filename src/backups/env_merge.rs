//! Merging an archived `.env` into this host's. It works on raw lines, so the archived file's
//! layout, comments and quoting survive byte for byte, and it only ever reports key names.

/// Keys that stay host-local. An entry ending in `_` or `*` matches as a prefix.
pub const KEEP: &[&str] = &[
    "DB_",
    "DATABASE_URL",
    "APP_URL",
    "APP_BASE_PATH",
    "BACKUP_ARCHIVE_PASSWORD",
    "BACKUP_GDRIVE_",
];

#[derive(Debug, Default, PartialEq)]
pub struct Merged {
    pub text: String,
    pub changed: Vec<String>,
    pub added: Vec<String>,
    pub kept: Vec<String>,
}

/// One logical entry: a key line, plus continuation lines when a quoted value spans several.
#[derive(Debug, Clone)]
struct Entry {
    key: Option<String>,
    raw: String,
}

fn key_of(line: &str) -> Option<(String, &str)> {
    let trimmed = line.trim_start();
    let trimmed = trimmed.strip_prefix("export ").map(str::trim_start).unwrap_or(trimmed);
    let end = trimmed.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.'))?;
    let (key, rest) = trimmed.split_at(end);
    let first = key.chars().next()?;
    if !(first.is_ascii_alphabetic() || first == '_') {
        return None;
    }
    let rest = rest.trim_start().strip_prefix('=')?;
    Some((key.to_owned(), rest))
}

/// A quote that opens the value and doesn't close on the same line.
fn opens_quote(value: &str) -> Option<char> {
    let value = value.trim_start();
    let quote = value.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    (!closes(&value[1..], quote)).then_some(quote)
}

fn closes(text: &str, quote: char) -> bool {
    let mut escaped = false;
    for c in text.chars() {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == quote {
            return true;
        }
    }
    false
}

fn parse(text: &str) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut lines = text.split_inclusive('\n');
    while let Some(line) = lines.next() {
        let Some((key, value)) = key_of(line) else {
            entries.push(Entry {
                key: None,
                raw: line.to_owned(),
            });
            continue;
        };
        let mut raw = line.to_owned();
        if let Some(quote) = opens_quote(value) {
            for next in lines.by_ref() {
                raw.push_str(next);
                if closes(next, quote) {
                    break;
                }
            }
        }
        entries.push(Entry { key: Some(key), raw });
    }
    entries
}

pub fn is_kept(key: &str, keep: &[&str]) -> bool {
    keep.iter().any(|rule| match rule.strip_suffix('*') {
        Some(prefix) => key.starts_with(prefix),
        None if rule.ends_with('_') => key.starts_with(rule),
        None => key == *rule,
    })
}

fn value_of(raw: &str) -> &str {
    raw.split_once('=')
        .map_or("", |(_, value)| value.trim_end_matches(['\n', '\r']))
}

/// The archived file wins except for host-local keys, which keep this host's line.
pub fn merge(current: &str, archived: &str, keep: &[&str]) -> Merged {
    let current = parse(current);
    let archived = parse(archived);
    let find = |key: &str| current.iter().find(|entry| entry.key.as_deref() == Some(key));
    let mut merged = Merged::default();
    for entry in &archived {
        let Some(key) = entry.key.as_deref() else {
            merged.text.push_str(&entry.raw);
            continue;
        };
        match find(key) {
            None => {
                merged.added.push(key.to_owned());
                merged.text.push_str(&entry.raw);
            }
            Some(mine) if is_kept(key, keep) => {
                merged.kept.push(key.to_owned());
                let line = mine.raw.trim_end_matches(['\n', '\r']);
                merged.text.push_str(line);
                merged
                    .text
                    .push_str(&entry.raw[entry.raw.trim_end_matches(['\n', '\r']).len()..]);
            }
            Some(mine) => {
                if value_of(&mine.raw) != value_of(&entry.raw) {
                    merged.changed.push(key.to_owned());
                }
                merged.text.push_str(&entry.raw);
            }
        }
    }
    let archived_keys: Vec<&str> = archived.iter().filter_map(|entry| entry.key.as_deref()).collect();
    for mine in &current {
        if let Some(key) = mine.key.as_deref()
            && is_kept(key, keep)
            && !archived_keys.contains(&key)
        {
            if !merged.text.is_empty() && !merged.text.ends_with('\n') {
                merged.text.push('\n');
            }
            merged.kept.push(key.to_owned());
            merged.text.push_str(&mine.raw);
            if !merged.text.ends_with('\n') {
                merged.text.push('\n');
            }
        }
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_archive_wins_except_for_host_local_keys() {
        let current = "APP_NAME=Here\nDB_HOST=10.0.0.1\nAPP_URL=https://new.example.test\nMAIL_FROM=a@example.test\n";
        let archived = "# archived\nAPP_NAME=There\nDB_HOST=10.9.9.9\nAPP_URL=https://old.example.test\nNEW_KEY=1\nMAIL_FROM=a@example.test\n";
        let merged = merge(current, archived, KEEP);
        assert_eq!(
            merged.text,
            "# archived\nAPP_NAME=There\nDB_HOST=10.0.0.1\nAPP_URL=https://new.example.test\nNEW_KEY=1\nMAIL_FROM=a@example.test\n"
        );
        assert_eq!(merged.changed, vec!["APP_NAME"]);
        assert_eq!(merged.added, vec!["NEW_KEY"]);
        assert_eq!(merged.kept, vec!["DB_HOST", "APP_URL"]);
    }

    #[test]
    fn multi_line_quoted_values_move_as_one() {
        let archived = "KEY=\"line one\nline \\\" two\"\nAFTER=x\n";
        let merged = merge("AFTER=y\n", archived, KEEP);
        assert_eq!(merged.text, archived);
        assert_eq!(merged.added, vec!["KEY"]);
        assert_eq!(merged.changed, vec!["AFTER"]);
    }

    #[test]
    fn host_only_keep_keys_are_appended_and_export_lines_parse() {
        let merged = merge(
            "DATABASE_URL=postgres://here\nBACKUP_GDRIVE_CLIENT_ID=abc",
            "export APP_NAME=x",
            KEEP,
        );
        assert_eq!(
            merged.text,
            "export APP_NAME=x\nDATABASE_URL=postgres://here\nBACKUP_GDRIVE_CLIENT_ID=abc\n"
        );
        assert_eq!(merged.kept, vec!["DATABASE_URL", "BACKUP_GDRIVE_CLIENT_ID"]);
    }

    #[test]
    fn prefix_rules() {
        assert!(is_kept("DB_PASSWORD", KEEP));
        assert!(is_kept("BACKUP_GDRIVE_FOLDER", &["BACKUP_GDRIVE*"]));
        assert!(!is_kept("DATABASE_URL_EXTRA", KEEP));
        assert!(!is_kept("APP_NAME", KEEP));
    }
}
