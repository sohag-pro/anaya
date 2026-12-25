//! Phone detection: a scanner over digit runs, each candidate validated by `phonenumber`.
//!
//! The `phonenumber` crate parses and validates but has no `findNumbers`, so this module finds
//! candidates itself, with the checks libphonenumber's matcher makes at leniency VALID: the
//! number is valid, it is not glued to a Latin letter, `%` or a currency sign, and a national
//! number carries the national prefix where the region requires one. Two backstop patterns
//! (Bangladesh mobiles and `+` international runs) then catch numbers glued to letters.

use std::borrow::Cow;
use std::collections::HashSet;
use std::str::FromStr;
use std::sync::LazyLock;

use phonenumber::country::{Id, Source};
use phonenumber::{Mode, metadata::DATABASE};
use regex::Regex;

use super::text::{char_at, char_before, currency};
use super::{Kind, Span};

/// Parse attempts per segment, like the PHP app's `findNumbers` budget.
const PHONE_MAX_TRIES: usize = 2000;

/// The scanner runs per line, over windows of this many bytes overlapping by
/// [`PHONE_SEGMENT_OVERLAP`], so a phone at a window edge is seen whole.
const PHONE_SEGMENT_BYTES: usize = 1024;

const PHONE_SEGMENT_OVERLAP: usize = 32;

/// Digits a candidate may hold, country code included.
const MIN_DIGITS: usize = 7;
const MAX_DIGITS: usize = 17;

/// Zero code point of each digit script folded to 0-9: Arabic-Indic, Extended Arabic-Indic,
/// Devanagari, Bangla, fullwidth.
const DIGIT_ZEROS: [u32; 5] = [0x0660, 0x06F0, 0x0966, 0x09E6, 0xFF10];

/// Digit runs: an optional `+`, then digits with up to three separators between them.
static RUN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\+?[0-9](?:[ \t\x{A0}().\-]{0,3}[0-9])*").expect("run pattern compiles"));

static DIGITS_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[0-9]+").expect("digits compile"));

/// Bangladesh mobiles, digit-bounded only, so `Ph01755500101` is caught.
static BACKSTOP_BD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:\+?880[\t\n\x0B\x0C\r -]?|0)1[3-9](?:[\t\n\x0B\x0C\r .-]?[0-9]){8}").expect("backstop compiles")
});

/// Generic `+` international runs.
static BACKSTOP_PLUS_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\+[0-9][0-9\t\n\x0B\x0C\r ().-]{6,24}[0-9]").expect("backstop compiles"));

static ANY_DIGIT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\p{Nd}").expect("digit class compiles"));

/// A phone region and the metadata the scanner checks.
#[derive(Debug, Clone)]
pub(crate) struct Region {
    id: Id,
    national_prefix: Option<String>,
    country_code: String,
    requires_national_prefix: bool,
}

impl Region {
    pub(crate) fn parse(code: &str) -> Option<Self> {
        let code = code.trim().to_uppercase();
        let id = Id::from_str(&code).ok()?;
        let meta = DATABASE.by_id(code.as_str())?;
        let national_prefix = meta.national_prefix().map(str::to_owned);
        let requires_national_prefix = national_prefix.is_some()
            && meta.formats().iter().any(|format| {
                format.national_prefix().is_some_and(|rule| rule.contains("$NP"))
                    && !format.is_national_prefix_optional()
            });
        Some(Self {
            id,
            national_prefix,
            country_code: meta.country_code().to_string(),
            requires_national_prefix,
        })
    }

    /// Cheap check before parsing a candidate written without `+`.
    fn plausible_national(&self, digits: &str) -> bool {
        !self.requires_national_prefix
            || digits.starts_with(&self.country_code)
            || self
                .national_prefix
                .as_deref()
                .is_some_and(|prefix| digits.starts_with(prefix))
    }
}

/// The E.164 form of a valid number, read in `region` when it has no country code.
pub(crate) fn valid_phone(candidate: &str, region: &Region) -> Option<String> {
    let number = phonenumber::parse(Some(region.id), candidate).ok()?;
    number.is_valid().then(|| number.format().mode(Mode::E164).to_string())
}

/// Folds the [`DIGIT_ZEROS`] scripts to ASCII digits. Returns the folded text and, per folded
/// digit, its folded byte offset and the bytes removed so far.
pub(crate) fn fold_digits(text: &str) -> (Cow<'_, str>, Vec<(usize, usize)>) {
    let digit = |c: char| {
        let code = c as u32;
        DIGIT_ZEROS
            .iter()
            .find(|&&zero| (zero..zero + 10).contains(&code))
            .map(|&zero| char::from(b'0' + (code - zero) as u8))
    };

    if !text.chars().any(|c| digit(c).is_some()) {
        return (Cow::Borrowed(text), Vec::new());
    }

    let mut folded = String::with_capacity(text.len());
    let mut shifts = Vec::new();
    let mut extra = 0;
    for c in text.chars() {
        match digit(c) {
            Some(ascii) => {
                shifts.push((folded.len(), extra + c.len_utf8() - 1));
                extra += c.len_utf8() - 1;
                folded.push(ascii);
            }
            None => folded.push(c),
        }
    }
    (Cow::Owned(folded), shifts)
}

/// Maps a folded byte offset back to the original text.
fn unfold(shifts: &[(usize, usize)], offset: usize) -> usize {
    let below = shifts.partition_point(|&(at, _)| at < offset);
    offset + if below > 0 { shifts[below - 1].1 } else { 0 }
}

/// `(byte offset, segment)` pairs: one per line, with long lines cut into windows that overlap.
fn segments(text: &str) -> Vec<(usize, &str)> {
    let mut segments = Vec::new();
    let mut offset = 0;

    for line in text.split('\n') {
        let length = line.len();
        if length > 0 {
            let mut pos = 0;
            while length - pos > PHONE_SEGMENT_BYTES {
                let mut end = pos + PHONE_SEGMENT_BYTES;
                while !line.is_char_boundary(end) {
                    end -= 1;
                }
                segments.push((offset + pos, &line[pos..end]));

                pos = end - PHONE_SEGMENT_OVERLAP;
                while !line.is_char_boundary(pos) {
                    pos += 1;
                }
            }
            segments.push((offset + pos, &line[pos..]));
        }
        offset += length + 1;
    }

    segments
}

/// libphonenumber's Latin letter test: a letter in the Latin blocks or a combining mark.
fn latin_letter(c: char) -> bool {
    let code = c as u32;
    let latin = code <= 0x024F || (0x1E00..=0x1EFF).contains(&code);
    (c.is_alphabetic() && latin) || (0x0300..=0x036F).contains(&code)
}

fn blocks_match(c: Option<char>) -> bool {
    c.is_some_and(|c| latin_letter(c) || c == '%' || currency(c))
}

/// Valid phones in one segment: `(start, end, e164)` in segment bytes.
fn scan_segment(segment: &str, region: &Region) -> Vec<(usize, usize, String)> {
    let mut found = Vec::new();
    let mut tries = 0;

    for run in RUN_RE.find_iter(segment) {
        let plus = run.as_str().starts_with('+');
        let groups: Vec<(usize, usize)> = DIGITS_RE
            .find_iter(run.as_str())
            .map(|m| (run.start() + m.start(), run.start() + m.end()))
            .collect();

        let mut i = 0;
        while i < groups.len() {
            let leads_with_plus = plus && i == 0;
            let start = if leads_with_plus { run.start() } else { groups[i].0 };
            if !leads_with_plus && blocks_match(char_before(segment, start)) {
                i += 1;
                continue;
            }

            let mut ends = Vec::new();
            let mut digits = 0;
            for (j, group) in groups.iter().enumerate().skip(i) {
                digits += group.1 - group.0;
                if digits > MAX_DIGITS {
                    break;
                }
                if digits >= MIN_DIGITS {
                    ends.push(j);
                }
            }

            let mut hit = None;
            for &j in ends.iter().rev() {
                let end = groups[j].1;
                if blocks_match(char_at(segment, end)) {
                    continue;
                }
                let candidate = &segment[start..end];
                let digits: String = candidate.chars().filter(char::is_ascii_digit).collect();
                if !leads_with_plus && !region.plausible_national(&digits) {
                    continue;
                }
                if tries >= PHONE_MAX_TRIES {
                    return found;
                }
                tries += 1;

                let Ok(number) = phonenumber::parse(Some(region.id), candidate) else {
                    continue;
                };
                let prefixed = number.code().source() != Source::Default
                    || !region.requires_national_prefix
                    || region
                        .national_prefix
                        .as_deref()
                        .is_some_and(|prefix| digits.starts_with(prefix));
                if number.is_valid() && prefixed {
                    hit = Some((j, end, number.format().mode(Mode::E164).to_string()));
                    break;
                }
            }

            match hit {
                Some((j, end, e164)) => {
                    found.push((start, end, e164));
                    i = j + 1;
                }
                None => i += 1,
            }
        }
    }

    found
}

/// Drops the last separated digit group: PHP's `^(.*\d)[\s().-]+\d+$`.
fn drop_last_group(candidate: &str) -> Option<&str> {
    let head = candidate.trim_end_matches(|c: char| c.is_ascii_digit());
    if head.len() == candidate.len() {
        return None;
    }
    let rest = head.trim_end_matches(['\t', '\n', '\x0B', '\x0C', '\r', ' ', '(', ')', '.', '-']);
    (rest.len() < head.len() && rest.ends_with(|c: char| c.is_ascii_digit())).then_some(rest)
}

pub(crate) fn phone_spans(text: &str, region: &Region) -> Vec<Span> {
    if !ANY_DIGIT_RE.is_match(text) {
        return Vec::new();
    }

    // Detection runs on text with other digit scripts folded to ASCII; spans are mapped back to
    // the original bytes and mask the original.
    let (norm, shifts) = fold_digits(text);
    let mut spans = Vec::new();
    let mut found = HashSet::new();

    let mut push = |start: usize, end: usize, e164: String, spans: &mut Vec<Span>| {
        if found.insert((start, end - start)) {
            let (start, end) = (unfold(&shifts, start), unfold(&shifts, end));
            spans.push(Span {
                start,
                end,
                kind: Kind::Phone,
                original: text[start..end].to_owned(),
                normalised: e164,
                order: 40,
            });
        }
    };

    for (base, segment) in segments(&norm) {
        if !segment.bytes().any(|b| b.is_ascii_digit()) {
            continue;
        }
        for (start, end, e164) in scan_segment(segment, region) {
            push(base + start, base + end, e164, &mut spans);
        }
    }

    for pattern in [&*BACKSTOP_BD_RE, &*BACKSTOP_PLUS_RE] {
        let mut pos = 0;
        while let Some(hit) = pattern.find_at(&norm, pos) {
            let start = hit.start();
            let bounded = !char_before(&norm, start).is_some_and(|c| c.is_ascii_digit())
                && !char_at(&norm, hit.end()).is_some_and(|c| c.is_ascii_digit());
            let is_plus = std::ptr::eq(pattern, &*BACKSTOP_PLUS_RE);
            if !is_plus && !bounded {
                pos = start + 1;
                continue;
            }

            let mut candidate = hit.as_str();
            let mut number = valid_phone(candidate, region);
            while number.is_none() {
                match drop_last_group(candidate) {
                    Some(shorter) if shorter.len() >= 8 => {
                        candidate = shorter;
                        number = valid_phone(candidate, region);
                    }
                    _ => break,
                }
            }
            if let Some(e164) = number {
                push(start, start + candidate.len(), e164, &mut spans);
            }
            pos = hit.end();
        }
    }

    spans
}
