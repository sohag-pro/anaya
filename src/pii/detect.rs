//! Email, card, ID and IBAN detectors.

use std::sync::LazyLock;

use regex::Regex;

use super::text::{char_at, char_before, floor_boundary, fold, letter_or_number, next_char, word};
use super::{Kind, Span};

/// The TLD may be followed by a digit, so `x@example.io01755500101` still masks the email (the
/// phone is masked separately).
static EMAIL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}").expect("email pattern compiles"));

static IBAN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u:\b)[A-Z]{2}[0-9]{2}(?: ?[A-Z0-9]){11,30}(?-u:\b)").expect("iban pattern compiles")
});

static ID_CUE_HINT_RE: LazyLock<regex::bytes::Regex> = LazyLock::new(|| {
    regex::bytes::Regex::new(r"(?i-u)nid|national|passport|id\s+no|account|a/c").expect("cue hint compiles")
});

const ID_CUES: [&str; 6] = [r"nid", r"national\s+id", r"passport", r"id\s+no", r"account", r"a/c"];

static ID_CUE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("(?is){}", ID_CUES.join("|"))).expect("cue pattern compiles"));

static ID_CUE_ANCHORED: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    ID_CUES
        .iter()
        .map(|cue| Regex::new(&format!(r"(?is)\A(?:{cue})")).expect("cue pattern compiles"))
        .collect()
});

const ID_DIGIT_COUNTS: [usize; 3] = [10, 13, 17];

/// Bytes before a value that an ID cue is looked for in.
const ID_CUE_WINDOW: usize = 120;

/// Characters a cue may end before the value.
const ID_CUE_GAP: usize = 20;

pub(crate) fn email_spans(text: &str) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut pos = 0;

    while let Some(hit) = EMAIL_RE.find_at(text, pos) {
        let start = hit.start();
        let prev = char_before(text, start);
        let blocked_before = word(prev) || matches!(prev, Some('.' | '+' | '-'));
        let blocked_after =
            matches!(char_at(text, hit.end()), Some(c) if c.is_ascii_alphabetic() || c == '_' || c == '-');
        if blocked_before || blocked_after {
            pos = next_char(text, start);
            continue;
        }
        spans.push(Span {
            start,
            end: hit.end(),
            kind: Kind::Email,
            original: hit.as_str().to_owned(),
            normalised: hit.as_str().to_lowercase(),
            order: 30,
        });
        pos = hit.end();
    }

    spans
}

/// Runs of ASCII digit groups joined by single spaces or dashes, as `(start, end)` per group.
fn digit_runs(text: &str) -> Vec<Vec<(usize, usize)>> {
    let bytes = text.as_bytes();
    let mut runs: Vec<Vec<(usize, usize)>> = Vec::new();
    let mut i = 0;

    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        let group = (start, i);
        let joins = runs
            .last()
            .and_then(|run| run.last())
            .is_some_and(|&(_, end)| start == end + 1 && matches!(bytes[end], b' ' | b'-'));
        match runs.last_mut() {
            Some(run) if joins => run.push(group),
            _ => runs.push(vec![group]),
        }
    }

    runs
}

/// Non-overlapping matches of `(?<!\d)FIRST(?:[ -]?\d){min-1,max-1}(?!\d)` within one run, as
/// group index ranges: earliest start first, then the longest.
fn separated_matches(
    text: &str,
    run: &[(usize, usize)],
    min: usize,
    max: usize,
    first: impl Fn(u8) -> bool,
) -> Vec<(usize, usize)> {
    let mut matches = Vec::new();
    let mut i = 0;

    while i < run.len() {
        if !first(text.as_bytes()[run[i].0]) {
            i += 1;
            continue;
        }
        let mut digits = 0;
        let mut best = None;
        for (j, group) in run.iter().enumerate().skip(i) {
            digits += group.1 - group.0;
            if digits > max {
                break;
            }
            if digits >= min {
                best = Some(j);
            }
        }
        match best {
            Some(j) => {
                matches.push((run[i].0, run[j].1));
                i = j + 1;
            }
            None => i += 1,
        }
    }

    matches
}

fn luhn(digits: &str) -> bool {
    let mut sum = 0;
    for (i, byte) in digits.bytes().rev().enumerate() {
        let mut d = u32::from(byte - b'0');
        if i % 2 == 1 {
            d *= 2;
            if d > 9 {
                d -= 9;
            }
        }
        sum += d;
    }
    sum % 10 == 0
}

/// 13 to 19 digits starting 2 to 6, optional single space or dash separators, Luhn valid.
pub(crate) fn card_spans(text: &str) -> Vec<Span> {
    let mut spans = Vec::new();
    for run in digit_runs(text) {
        for (start, end) in separated_matches(text, &run, 13, 19, |b| (b'2'..=b'6').contains(&b)) {
            let value = &text[start..end];
            let digits: String = value.chars().filter(char::is_ascii_digit).collect();
            if luhn(&digits) {
                spans.push(Span {
                    start,
                    end,
                    kind: Kind::Card,
                    original: value.to_owned(),
                    normalised: fold(value),
                    order: 50,
                });
            }
        }
    }
    spans
}

/// A cue word that ends within [`ID_CUE_GAP`] characters of the end of `before`.
fn cue_ends_near(before: &str) -> bool {
    let mut pos = 0;
    while let Some(hit) = ID_CUE_RE.find_at(before, pos) {
        let start = hit.start();
        if !letter_or_number(char_before(before, start)) {
            let near = ID_CUE_ANCHORED.iter().any(|cue| {
                cue.find(&before[start..])
                    .is_some_and(|m| before[start + m.end()..].chars().count() <= ID_CUE_GAP)
            });
            if near {
                return true;
            }
        }
        pos = next_char(before, start);
    }
    false
}

/// Contiguous groups of a separated digit run with 10, 13 or 17 digits, earliest first, then
/// longest, as `(byte offset in run, value)`.
fn id_candidates(run: &str) -> Vec<(usize, &str)> {
    let groups: Vec<(usize, usize)> =
        run.match_indices(|c: char| c.is_ascii_digit())
            .fold(Vec::new(), |mut groups: Vec<(usize, usize)>, (at, _)| {
                match groups.last_mut() {
                    Some(group) if group.1 == at => group.1 = at + 1,
                    _ => groups.push((at, at + 1)),
                }
                groups
            });

    let mut candidates = Vec::new();
    for (i, first) in groups.iter().enumerate() {
        let mut digits = 0;
        let mut found = Vec::new();
        for group in &groups[i..] {
            digits += group.1 - group.0;
            if digits > 17 {
                break;
            }
            if ID_DIGIT_COUNTS.contains(&digits) {
                found.push((first.0, &run[first.0..group.1]));
            }
        }
        candidates.extend(found.into_iter().rev());
    }
    candidates
}

/// Runs of 10, 13 or 17 digits with a cue word (nid, national id, passport, id no, account,
/// a/c) ending within 20 characters before the value.
pub(crate) fn id_spans(text: &str) -> Vec<Span> {
    let mut spans = Vec::new();

    for run in digit_runs(text) {
        for (run_start, run_end) in separated_matches(text, &run, 10, 17, |_| true) {
            let from = run_start.saturating_sub(ID_CUE_WINDOW);
            if !ID_CUE_HINT_RE.is_match(&text.as_bytes()[from..run_start]) {
                continue;
            }

            let mut taken = 0;
            for (offset, value) in id_candidates(&text[run_start..run_end]) {
                if offset < taken {
                    continue;
                }
                let start = run_start + offset;
                let from = floor_boundary(text, start.saturating_sub(ID_CUE_WINDOW));
                if cue_ends_near(&text[from..start]) {
                    spans.push(Span {
                        start,
                        end: start + value.len(),
                        kind: Kind::Id,
                        original: value.to_owned(),
                        normalised: fold(value),
                        order: 60,
                    });
                    taken = offset + value.len();
                }
            }
        }
    }

    spans
}

fn iban_valid(candidate: &str) -> bool {
    let compact: String = candidate.chars().filter(|&c| c != ' ').collect();
    if !(15..=34).contains(&compact.len()) || !compact.is_ascii() {
        return false;
    }
    let rearranged = format!("{}{}", &compact[4..], &compact[..4]);
    let mut remainder = 0u32;
    for c in rearranged.chars() {
        let value = if c.is_ascii_alphabetic() {
            (c as u32 - 55).to_string()
        } else {
            c.to_string()
        };
        for digit in value.bytes() {
            remainder = (remainder * 10 + u32::from(digit - b'0')) % 97;
        }
    }
    remainder == 1
}

/// Two letters, two digits, 11 to 30 alphanumerics, mod-97 valid, trailing words trimmed.
pub(crate) fn iban_spans(text: &str) -> Vec<Span> {
    let mut spans = Vec::new();
    for hit in IBAN_RE.find_iter(text) {
        let mut candidate = hit.as_str();

        // The pattern can swallow a trailing uppercase word; retry without trailing groups.
        while !iban_valid(candidate) {
            match candidate.rsplit_once(' ') {
                Some((shorter, _)) if shorter.chars().filter(|&c| c != ' ').count() >= 15 => candidate = shorter,
                _ => break,
            }
        }

        if iban_valid(candidate) {
            spans.push(Span {
                start: hit.start(),
                end: hit.start() + candidate.len(),
                kind: Kind::Iban,
                original: candidate.to_owned(),
                normalised: fold(candidate),
                order: 70,
            });
        }
    }
    spans
}
