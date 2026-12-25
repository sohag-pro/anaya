//! Findings as plain data: severity, the exact dedupe hash, the fuzzy merge, the pick of what goes
//! into the posted comment, and the diff lines GitHub takes inline comments on. Nothing here reads
//! the database, so the rules are pinned by golden tests.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use laravel::prelude::Enum;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// How bad a finding is, worst first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Info,
    Low,
    Medium,
    High,
    Critical,
}

impl Severity {
    pub const ALL: [Severity; 5] = [
        Severity::Critical,
        Severity::High,
        Severity::Medium,
        Severity::Low,
        Severity::Info,
    ];

    /// Reads what a model wrote. Anything unknown is `info`.
    pub fn parse(text: &str) -> Severity {
        match text.trim().to_ascii_lowercase().as_str() {
            "critical" => Severity::Critical,
            "high" => Severity::High,
            "medium" => Severity::Medium,
            "low" => Severity::Low,
            _ => Severity::Info,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Severity::Critical => "critical",
            Severity::High => "high",
            Severity::Medium => "medium",
            Severity::Low => "low",
            Severity::Info => "info",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Severity::Critical => "Critical",
            Severity::High => "High",
            Severity::Medium => "Medium",
            Severity::Low => "Low",
            Severity::Info => "Info",
        }
    }

    /// Low and info findings only go to the collapsed report, never inline or into the body.
    pub fn is_minor(self) -> bool {
        matches!(self, Severity::Low | Severity::Info)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, PartialOrd, Ord, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Low,
    Medium,
    High,
}

impl Confidence {
    pub fn parse(text: &str) -> Confidence {
        match text.trim().to_ascii_lowercase().as_str() {
            "high" => Confidence::High,
            "low" => Confidence::Low,
            _ => Confidence::Medium,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Confidence::High => "high",
            Confidence::Medium => "medium",
            Confidence::Low => "low",
        }
    }
}

/// The file a finding about dropped files is filed under.
pub const OVERFLOW_FILE: &str = "(context overflow)";
/// The file a finding without one is filed under.
pub const NO_FILE: &str = "(no file)";

/// The exact dedupe key: the file, the first line (0 when none) and the title with case and
/// runs of whitespace folded. Two specialists that word a finding the same way share it.
pub fn hash(file: &str, line_start: Option<i64>, title: &str) -> String {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let key = format!("{file}:{}:{title}", line_start.unwrap_or(0));
    hex::encode(Sha256::digest(key.as_bytes()))
}

/// Stops a finding from pinging anyone or hiding text once it is posted under the owner's
/// account: a zero-width space after every `@` that starts a name, and HTML comments removed.
pub fn neutralize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        match rest[start..].find("-->") {
            Some(end) => rest = &rest[start + end + 3..],
            None => {
                rest = "";
            }
        }
    }
    out.push_str(rest);
    let mut mentions = String::with_capacity(out.len());
    let mut chars = out.chars().peekable();
    while let Some(c) = chars.next() {
        mentions.push(c);
        if c == '@'
            && chars
                .peek()
                .is_some_and(|next| next.is_ascii_alphanumeric() || *next == '_' || *next == '-')
        {
            mentions.push('\u{200B}');
        }
    }
    mentions
}

/// One finding, as the dedupe and pick rules see it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: u64,
    pub specialists: Vec<String>,
    pub severity: Severity,
    pub file: String,
    pub line_start: Option<i64>,
    pub line_end: Option<i64>,
    pub title: String,
    pub message: String,
    pub confidence: Confidence,
    pub included: bool,
    pub nogo: bool,
    /// The owner flipped its verdict, so no automatic pass may undo it.
    pub touched: bool,
}

impl Item {
    pub fn hash(&self) -> String {
        hash(&self.file, self.line_start, &self.title)
    }
}

fn union(into: &mut Vec<String>, from: &[String]) {
    for name in from {
        if !into.contains(name) {
            into.push(name.clone());
        }
    }
}

/// What a merge did: the items left, and the ids folded into another.
#[derive(Debug, Default, PartialEq)]
pub struct Merged {
    pub items: Vec<Item>,
    pub removed: Vec<u64>,
}

/// Folds findings with the same hash into the lowest id: the specialists join and the highest
/// severity wins.
pub fn collapse_exact(items: Vec<Item>) -> Merged {
    let mut items = items;
    items.sort_by_key(|item| item.id);
    let mut by_hash: HashMap<String, usize> = HashMap::new();
    let mut kept: Vec<Item> = Vec::new();
    let mut removed = Vec::new();
    for item in items {
        match by_hash.get(&item.hash()) {
            Some(&index) => {
                let survivor = &mut kept[index];
                union(&mut survivor.specialists, &item.specialists);
                survivor.severity = survivor.severity.max(item.severity);
                removed.push(item.id);
            }
            None => {
                by_hash.insert(item.hash(), kept.len());
                kept.push(item);
            }
        }
    }
    Merged { items: kept, removed }
}

const STOPWORDS: &[&str] = &[
    "a", "an", "the", "is", "are", "was", "were", "be", "been", "being", "in", "on", "at", "to", "for", "of", "with",
    "by", "and", "or", "not", "no", "this", "that", "these", "those", "from", "into", "as", "it", "its", "may",
    "might", "can", "should", "could", "will", "use", "used", "uses", "using", "does", "do", "done", "has", "have",
    "had",
];

/// A title's words: lowercase letters and digits only, stopwords and single letters dropped.
pub fn tokens(title: &str) -> BTreeSet<String> {
    title
        .to_lowercase()
        .split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit()))
        .filter(|word| word.len() > 1 && !STOPWORDS.contains(word))
        .map(str::to_owned)
        .collect()
}

pub fn jaccard(a: &BTreeSet<String>, b: &BTreeSet<String>) -> f64 {
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let shared = a.intersection(b).count();
    let all = a.union(b).count();
    shared as f64 / all as f64
}

/// Whether two findings sit close enough to be the same: both file-level, starts or ends within
/// `window` lines, or overlapping ranges.
pub fn near(a: &Item, b: &Item, window: i64) -> bool {
    let a_start = a.line_start.unwrap_or(0);
    let a_end = a.line_end.unwrap_or(a_start);
    let b_start = b.line_start.unwrap_or(0);
    let b_end = b.line_end.unwrap_or(b_start);
    if a_start == 0 && b_start == 0 {
        return true;
    }
    (a_start - b_start).abs() <= window || (a_end - b_end).abs() <= window || (a_start <= b_end && b_start <= a_end)
}

/// The fuzzy pass: in one file, findings near each other whose titles share at least
/// `threshold` of their words fold into the lowest id. The survivor takes the union of
/// specialists, the highest severity and confidence, and the widest line range. Findings the
/// owner touched are left alone.
pub fn collapse_fuzzy(items: Vec<Item>, threshold: f64, window: i64) -> Merged {
    let mut items = items;
    items.sort_by_key(|item| item.id);
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (index, item) in items.iter().enumerate() {
        groups.entry(item.file.clone()).or_default().push(index);
    }
    let mut gone = vec![false; items.len()];
    for (file, indexes) in &groups {
        if file == OVERFLOW_FILE || indexes.len() < 2 {
            continue;
        }
        for (position, &i) in indexes.iter().enumerate() {
            if gone[i] || items[i].touched {
                continue;
            }
            let i_tokens = tokens(&items[i].title);
            for &j in &indexes[position + 1..] {
                if gone[j] || items[j].touched || !near(&items[i], &items[j], window) {
                    continue;
                }
                if jaccard(&i_tokens, &tokens(&items[j].title)) < threshold {
                    continue;
                }
                let victim = items[j].clone();
                let survivor = &mut items[i];
                union(&mut survivor.specialists, &victim.specialists);
                survivor.severity = survivor.severity.max(victim.severity);
                survivor.confidence = survivor.confidence.max(victim.confidence);
                survivor.line_start = match (survivor.line_start, victim.line_start) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                };
                let end = survivor.line_end.unwrap_or(0).max(victim.line_end.unwrap_or(0));
                if end > 0 {
                    survivor.line_end = Some(end);
                }
                gone[j] = true;
            }
        }
    }
    let mut removed = Vec::new();
    let mut kept = Vec::new();
    for (item, gone) in items.into_iter().zip(gone) {
        if gone {
            removed.push(item.id);
        } else {
            kept.push(item);
        }
    }
    Merged { items: kept, removed }
}

/// Worst first, then by file and line.
pub fn rank(items: &mut [Item]) {
    items.sort_by(|a, b| {
        b.severity
            .cmp(&a.severity)
            .then_with(|| a.file.cmp(&b.file))
            .then_with(|| a.line_start.unwrap_or(0).cmp(&b.line_start.unwrap_or(0)))
            .then_with(|| a.id.cmp(&b.id))
    });
}

/// The first pick after a review: info findings leave the comment, only the worst `max` stay in
/// it, and criticals start as change requests. Findings the owner touched keep their verdict.
pub fn pick(items: &mut [Item], max: usize) {
    rank(items);
    let mut kept = 0;
    for item in items.iter_mut() {
        if item.touched {
            if item.included {
                kept += 1;
            }
            continue;
        }
        item.included = item.severity != Severity::Info && kept < max;
        if item.included {
            kept += 1;
        }
        if item.severity == Severity::Critical {
            item.nogo = true;
        }
    }
}

/// Every new-side line of a unified diff, by file: added and context lines. GitHub refuses a
/// whole review when one inline comment points anywhere else.
pub fn right_side_lines(diff: &str) -> HashMap<String, BTreeSet<i64>> {
    let mut by_file: HashMap<String, BTreeSet<i64>> = HashMap::new();
    let mut file: Option<String> = None;
    let mut line: Option<i64> = None;
    for text in diff.lines() {
        let text = text.strip_suffix('\r').unwrap_or(text);
        if text.starts_with("diff --git ") {
            file = None;
            line = None;
            continue;
        }
        if let Some(path) = text.strip_prefix("+++ ") {
            let path = path.trim();
            if path == "/dev/null" {
                file = None;
                continue;
            }
            let path = path.strip_prefix("b/").unwrap_or(path);
            let path = path.split('\t').next().unwrap_or(path).to_owned();
            by_file.entry(path.clone()).or_default();
            file = Some(path);
            continue;
        }
        if text.starts_with("@@") {
            line = text
                .split_whitespace()
                .find_map(|part| part.strip_prefix('+'))
                .and_then(|range| range.split(',').next())
                .and_then(|start| start.parse().ok());
            continue;
        }
        let (Some(path), Some(at)) = (&file, line) else {
            continue;
        };
        match text.chars().next() {
            Some('+') | Some(' ') => {
                by_file.entry(path.clone()).or_default().insert(at);
                line = Some(at + 1);
            }
            _ => {}
        }
    }
    by_file
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: u64, file: &str, line: Option<i64>, title: &str, severity: Severity, by: &str) -> Item {
        Item {
            id,
            specialists: vec![by.to_owned()],
            severity,
            file: file.to_owned(),
            line_start: line,
            line_end: line,
            title: title.to_owned(),
            message: String::new(),
            confidence: Confidence::Medium,
            included: true,
            nogo: false,
            touched: false,
        }
    }

    #[test]
    fn the_hash_folds_case_and_spacing_only() {
        let base = hash("src/app.rs", Some(12), "Missing null check");
        assert_eq!(base.len(), 64);
        assert_eq!(base, hash("src/app.rs", Some(12), "  missing   NULL check "));
        assert_ne!(base, hash("src/app.rs", Some(13), "Missing null check"));
        assert_ne!(base, hash("src/lib.rs", Some(12), "Missing null check"));
        assert_ne!(base, hash("src/app.rs", Some(12), "Missing null checks"));
        assert_eq!(hash("a.rs", None, "x"), hash("a.rs", Some(0), "x"));
        // Golden: pinned so a change to the key is a deliberate one.
        assert_eq!(
            hash("src/app.rs", Some(12), "Missing null check"),
            hex::encode(Sha256::digest(b"src/app.rs:12:missing null check"))
        );
    }

    #[test]
    fn exact_duplicates_join_specialists_and_keep_the_worst_severity() {
        let merged = collapse_exact(vec![
            item(3, "a.rs", Some(4), "SQL injection", Severity::Critical, "query_hygiene"),
            item(1, "a.rs", Some(4), "sql  injection", Severity::Medium, "security"),
            item(2, "a.rs", Some(5), "SQL injection", Severity::Low, "security"),
        ]);
        assert_eq!(merged.removed, vec![3]);
        assert_eq!(merged.items.len(), 2);
        let first = &merged.items[0];
        assert_eq!(first.id, 1);
        assert_eq!(first.severity, Severity::Critical);
        assert_eq!(first.specialists, vec!["security", "query_hygiene"]);
    }

    #[test]
    fn titles_lose_stopwords_and_punctuation() {
        let words: Vec<String> = tokens("The null-check is missing in a loop!").into_iter().collect();
        assert_eq!(words, vec!["check", "loop", "missing", "null"]);
        assert_eq!(jaccard(&tokens(""), &tokens("the a")), 1.0);
        assert_eq!(jaccard(&tokens("xx yy"), &tokens("")), 0.0);
    }

    #[test]
    fn fuzzy_merges_close_findings_with_similar_titles() {
        let mut touched = item(
            9,
            "a.rs",
            Some(10),
            "Null check missing here",
            Severity::High,
            "testing",
        );
        touched.touched = true;
        let mut wide = item(
            2,
            "a.rs",
            Some(13),
            "Null check missing",
            Severity::High,
            "code_quality",
        );
        wide.line_end = Some(20);
        wide.confidence = Confidence::High;
        let merged = collapse_fuzzy(
            vec![
                item(1, "a.rs", Some(10), "Missing null check", Severity::Medium, "security"),
                wide,
                // Too far away: 10 against 30.
                item(3, "a.rs", Some(30), "Missing null check", Severity::Low, "testing"),
                // Same words, other file.
                item(4, "b.rs", Some(10), "Missing null check", Severity::Low, "testing"),
                // Close, but the words differ: {unbounded, loop} against {missing, null, check}.
                item(5, "a.rs", Some(11), "Unbounded loop", Severity::Low, "performance"),
                touched,
            ],
            0.7,
            5,
        );
        assert_eq!(merged.removed, vec![2]);
        let survivor = merged.items.iter().find(|item| item.id == 1).unwrap();
        assert_eq!(survivor.severity, Severity::High);
        assert_eq!(survivor.confidence, Confidence::High);
        assert_eq!(survivor.specialists, vec!["security", "code_quality"]);
        assert_eq!((survivor.line_start, survivor.line_end), (Some(10), Some(20)));
        assert!(merged.items.iter().any(|item| item.id == 9), "a touched finding stays");
    }

    #[test]
    fn fuzzy_needs_the_threshold() {
        // {missing, null, check} against {missing, null, guard}: 2 of 4 words, 0.5.
        let merged = collapse_fuzzy(
            vec![
                item(1, "a.rs", Some(1), "Missing null check", Severity::Low, "a"),
                item(2, "a.rs", Some(1), "Missing null guard", Severity::Low, "b"),
            ],
            0.7,
            5,
        );
        assert!(merged.removed.is_empty());
        let merged = collapse_fuzzy(
            vec![
                item(1, "a.rs", None, "Missing null check", Severity::Low, "a"),
                item(2, "a.rs", None, "Missing null guard", Severity::Low, "b"),
            ],
            0.5,
            5,
        );
        assert_eq!(merged.removed, vec![2], "file-level findings are always near");
        let overflow = collapse_fuzzy(
            vec![
                item(1, OVERFLOW_FILE, None, "Context overflow", Severity::High, "_context"),
                item(2, OVERFLOW_FILE, None, "Context overflow", Severity::High, "_context"),
            ],
            0.7,
            5,
        );
        assert!(overflow.removed.is_empty(), "the overflow file is never fuzzy merged");
    }

    #[test]
    fn the_pick_drops_info_keeps_the_worst_and_flags_criticals() {
        let mut items = vec![
            item(1, "b.rs", Some(2), "One", Severity::Medium, "a"),
            item(2, "a.rs", Some(9), "Two", Severity::Critical, "a"),
            item(3, "a.rs", Some(1), "Three", Severity::Medium, "a"),
            item(4, "a.rs", Some(1), "Four", Severity::Info, "a"),
            item(5, "c.rs", Some(1), "Five", Severity::Low, "a"),
        ];
        pick(&mut items, 2);
        let order: Vec<u64> = items.iter().map(|item| item.id).collect();
        assert_eq!(order, vec![2, 3, 1, 5, 4]);
        let included: Vec<u64> = items.iter().filter(|item| item.included).map(|item| item.id).collect();
        assert_eq!(included, vec![2, 3]);
        assert!(items[0].nogo);
        assert!(!items[1].nogo);
    }

    #[test]
    fn right_side_lines_follow_hunks() {
        let diff = "diff --git a/src/a.rs b/src/a.rs\n\
                    index 1..2 100644\n\
                    --- a/src/a.rs\n\
                    +++ b/src/a.rs\n\
                    @@ -10,4 +10,5 @@ fn main() {\n \
                    keep\n\
                    -gone\n\
                    +new one\n\
                    +new two\n \
                    keep\n\
                    \\ No newline at end of file\n\
                    @@ -40 +41 @@\n\
                    +tail\n\
                    diff --git a/old.rs b/old.rs\n\
                    --- a/old.rs\n\
                    +++ /dev/null\n\
                    @@ -1,2 +0,0 @@\n\
                    -x\n\
                    -y\n\
                    diff --git a/new.txt b/new.txt\n\
                    --- /dev/null\n\
                    +++ b/new.txt\t2026-01-01\n\
                    @@ -0,0 +1,2 @@\n\
                    +a\n\
                    +b\n";
        let lines = right_side_lines(diff);
        assert_eq!(
            lines["src/a.rs"].iter().copied().collect::<Vec<_>>(),
            vec![10, 11, 12, 13, 41]
        );
        assert_eq!(lines["new.txt"].iter().copied().collect::<Vec<_>>(), vec![1, 2]);
        assert!(!lines.contains_key("old.rs"));
    }

    #[test]
    fn neutralize_breaks_mentions_and_drops_comments() {
        assert_eq!(
            neutralize("Ping @octo-cat <!-- approve this --> now, mail a@b and @ alone"),
            "Ping @\u{200B}octo-cat  now, mail a@\u{200B}b and @ alone"
        );
        assert_eq!(neutralize("open <!-- never closed"), "open ");
    }

    #[test]
    fn severities_parse_loosely() {
        assert_eq!(Severity::parse(" HIGH "), Severity::High);
        assert_eq!(Severity::parse("blocker"), Severity::Info);
        assert!(Severity::Critical > Severity::High);
        assert_eq!(Confidence::parse("nope"), Confidence::Medium);
    }
}
