//! Character tests, `||…||` span bounds and literal matchers shared by the detectors.

use std::sync::LazyLock;

use regex::{Regex, RegexBuilder};

use super::PiiFault;

/// Max characters inside `||…||`; an opener with no closer within it faults.
pub(crate) const EXPLICIT_MAX_CHARS: usize = 4000;

static LETTER_OR_NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A[\p{L}\p{N}]\z").expect("letter class compiles"));

static LETTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\p{L}").expect("letter class compiles"));

static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\p{N}").expect("number class compiles"));

static CURRENCY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\A\p{Sc}\z").expect("currency class compiles"));

static WHITESPACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").expect("whitespace compiles"));

fn class_match(class: &Regex, c: char) -> bool {
    let mut buffer = [0; 4];
    class.is_match(c.encode_utf8(&mut buffer))
}

/// A letter or number in the Unicode sense (`\p{L}` or `\p{N}`); combining marks are neither.
pub(crate) fn letter_or_number(c: Option<char>) -> bool {
    c.is_some_and(|c| class_match(&LETTER_OR_NUMBER, c))
}

/// A word character as PCRE counts it in Unicode mode: a letter, a number or `_`.
pub(crate) fn word(c: Option<char>) -> bool {
    c.is_some_and(|c| c == '_' || class_match(&LETTER_OR_NUMBER, c))
}

pub(crate) fn currency(c: char) -> bool {
    class_match(&CURRENCY, c)
}

pub(crate) fn has_letter(text: &str) -> bool {
    LETTER.is_match(text)
}

pub(crate) fn count_numbers(text: &str) -> usize {
    NUMBER.find_iter(text).count()
}

/// A char before an opener that makes `||` literal (code, tables). A token edge counts too
/// (`⟦PHONE_1⟧||x`), so masking masked text never finds a new span or faults.
pub(crate) fn opener_blocked_by_prev(c: Option<char>) -> bool {
    matches!(c, Some('_' | '|' | ')' | ']' | '}' | '⟧')) || letter_or_number(c)
}

/// A char after a closer that makes `||` literal.
pub(crate) fn closer_blocked_by_next(c: Option<char>) -> bool {
    matches!(c, Some('_' | '|' | '(' | '[' | '{' | '⟦')) || letter_or_number(c)
}

/// The character ending at byte `pos`, if any.
pub(crate) fn char_before(text: &str, pos: usize) -> Option<char> {
    text.get(..pos).and_then(|head| head.chars().next_back())
}

/// The character starting at byte `pos`, if any.
pub(crate) fn char_at(text: &str, pos: usize) -> Option<char> {
    text.get(pos..).and_then(|tail| tail.chars().next())
}

/// The byte offset just past the character at `pos`.
pub(crate) fn next_char(text: &str, pos: usize) -> usize {
    pos + char_at(text, pos).map_or(1, char::len_utf8)
}

/// The largest char boundary at or below `pos`.
pub(crate) fn floor_boundary(text: &str, mut pos: usize) -> usize {
    pos = pos.min(text.len());
    while !text.is_char_boundary(pos) {
        pos -= 1;
    }
    pos
}

/// PHP's `ctype_space` on one byte.
pub(crate) fn ascii_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r')
}

/// PHP's default `trim` set.
pub(crate) fn php_trim_char(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\0' | '\x0B')
}

/// Whitespace runs folded to one space, trimmed and lowercased: the reverse-index form.
pub(crate) fn fold(value: &str) -> String {
    WHITESPACE
        .replace_all(value, " ")
        .trim_matches(php_trim_char)
        .to_lowercase()
}

fn find_pair(bytes: &[u8], from: usize) -> Option<usize> {
    let tail = bytes.get(from..)?;
    tail.windows(2).position(|pair| pair == b"||").map(|at| from + at)
}

/// Byte bounds `(opener, closer)` of each `||…||` span, plus the byte offset of the first
/// opener with no valid closer within [`EXPLICIT_MAX_CHARS`] (scanning stops there).
///
/// Spoiler style: an opener needs a non-space byte right after it and a closer a non-space byte
/// right before it, so `a || b` stays literal. An opener after a word char, `|` or a closing
/// bracket, and a closer before a word char, `|` or an opening bracket, are literal too
/// (`a||b`, `]||exit`, `|a||b|`). The body may hold newlines and single `|`.
pub(crate) fn explicit_bounds(text: &str) -> (Vec<(usize, usize)>, Option<usize>) {
    let bytes = text.as_bytes();
    let length = bytes.len();
    let mut bounds = Vec::new();
    let mut pos = 0;

    while let Some(open) = find_pair(bytes, pos) {
        if open + 2 >= length || ascii_space(bytes[open + 2]) || opener_blocked_by_prev(char_before(text, open)) {
            pos = open + 1;
            continue;
        }

        let mut from = open + 3;
        let close = loop {
            let Some(close) = find_pair(bytes, from) else {
                return (bounds, Some(open));
            };
            let body_bytes = close - open - 2;
            let too_long = body_bytes > EXPLICIT_MAX_CHARS
                && (body_bytes > EXPLICIT_MAX_CHARS * 4
                    || text.get(open + 2..close).map_or(0, |body| body.chars().count()) > EXPLICIT_MAX_CHARS);
            if too_long {
                return (bounds, Some(open));
            }
            if !ascii_space(bytes[close - 1]) && !closer_blocked_by_next(char_at(text, close + 2)) {
                break close;
            }
            from = close + 1;
        };

        bounds.push((open, close));
        pos = close + 2;
    }

    (bounds, None)
}

/// A regex for a literal value in which any whitespace run matches any whitespace run.
pub(crate) fn literal_pattern(value: &str) -> String {
    value
        .split_whitespace()
        .map(regex::escape)
        .collect::<Vec<_>>()
        .join(r"\s+")
}

/// Letter/number-bounded matches of a set of literal values, tried in order (longest first) at
/// each start, as PCRE does with `(?<![\p{L}\p{N}])(?:a|b|…)(?![\p{L}\p{N}])`.
pub(crate) struct LiteralSet {
    combined: Regex,
    anchored: Vec<Regex>,
}

impl LiteralSet {
    pub(crate) fn new(patterns: &[String], case_insensitive: bool) -> Result<Self, PiiFault> {
        let build = |pattern: String| {
            RegexBuilder::new(&pattern)
                .case_insensitive(case_insensitive)
                .size_limit(1 << 24)
                .build()
                .map_err(|_| PiiFault::new("literal pattern failed to build"))
        };
        let combined = build(format!("(?:{})", patterns.join("|")))?;
        let anchored = patterns
            .iter()
            .map(|pattern| build(format!(r"\A(?:{pattern})")))
            .collect::<Result<_, _>>()?;
        Ok(Self { combined, anchored })
    }

    pub(crate) fn find_all(&self, text: &str) -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        let mut pos = 0;

        while pos <= text.len() {
            let Some(hit) = self.combined.find_at(text, pos) else {
                break;
            };
            let start = hit.start();
            let retry = next_char(text, start);

            if letter_or_number(char_before(text, start)) {
                pos = retry;
                continue;
            }

            let end = if letter_or_number(char_at(text, hit.end())) {
                self.anchored.iter().find_map(|pattern| {
                    pattern
                        .find(&text[start..])
                        .map(|m| start + m.end())
                        .filter(|&end| !letter_or_number(char_at(text, end)))
                })
            } else {
                Some(hit.end())
            };

            match end {
                Some(end) if end > start => {
                    found.push((start, end));
                    pos = end;
                }
                _ => pos = retry,
            }
        }

        found
    }
}
