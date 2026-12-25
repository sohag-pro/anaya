//! The PII shield: masks personal data (phones, emails, cards, IDs, IBANs, known People values
//! and `||…||` spans) as `⟦KIND_n⟧` tokens before text leaves for an AI vendor, and restores the
//! originals locally afterwards.
//!
//! Not masked: names and organisations, images and documents, and free-text street addresses
//! unless wrapped in `||…||` or stored in People.
//!
//! Every internal error surfaces as one [`PiiFault`], so callers fail closed and send nothing.

mod detect;
mod known;
mod phone;
mod text;

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::str::FromStr;
use std::sync::LazyLock;

use regex::Regex;
use serde::de::{MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

pub use known::{Known, known_values};
use phone::Region;
use text::{LiteralSet, char_at, char_before, closer_blocked_by_next, explicit_bounds, fold, literal_pattern};

/// Highest token number the token patterns accept (six digits).
const TOKEN_MAX: u32 = 999_999;

/// Alternatives per literal-value regex.
const LITERAL_CHUNK: usize = 100;

const KIND_ALT: &str = "PRIVATE|PHONE|EMAIL|ADDR|CARD|ID|IBAN";

static TOKEN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("⟦({KIND_ALT})_([0-9]{{1,6}})⟧")).expect("token pattern compiles"));

static TOKEN_EXACT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"\A⟦({KIND_ALT})_([1-9][0-9]{{0,5}})⟧\z")).expect("token pattern compiles"));

/// Every tolerated token form. Exact forms come first, so `⟦X_⟦PHONE_1⟧⟧` consumes one closer.
static RESTORE_RE: LazyLock<Regex> = LazyLock::new(|| {
    let n = "([0-9]{1,6})";
    Regex::new(&format!(
        r"⟦({KIND_ALT})_{n}⟧|\[\[({KIND_ALT})_{n}\]\]|[⟦\[]{{1,2}}({KIND_ALT})_{n}[⟧\]]{{1,2}}|\b({KIND_ALT})_{n}\b"
    ))
    .expect("restore pattern compiles")
});

/// The one error the shield raises. Its message never holds any of the text being masked.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("PII shield fault: {reason}")]
pub struct PiiFault {
    reason: &'static str,
}

impl PiiFault {
    fn new(reason: &'static str) -> Self {
        Self { reason }
    }

    pub fn reason(&self) -> &'static str {
        self.reason
    }
}

/// What a token stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Kind {
    Private,
    Phone,
    Email,
    Addr,
    Card,
    Id,
    Iban,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Private => "PRIVATE",
            Kind::Phone => "PHONE",
            Kind::Email => "EMAIL",
            Kind::Addr => "ADDR",
            Kind::Card => "CARD",
            Kind::Id => "ID",
            Kind::Iban => "IBAN",
        }
    }
}

impl FromStr for Kind {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, ()> {
        Ok(match value {
            "PRIVATE" => Kind::Private,
            "PHONE" => Kind::Phone,
            "EMAIL" => Kind::Email,
            "ADDR" => Kind::Addr,
            "CARD" => Kind::Card,
            "ID" => Kind::Id,
            "IBAN" => Kind::Iban,
            _ => return Err(()),
        })
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

fn token(kind: Kind, n: u32) -> String {
    format!("⟦{kind}_{n}⟧")
}

/// The kind of a well-formed `⟦KIND_n⟧` token.
fn kind_of(token: &str) -> Kind {
    token
        .strip_prefix('⟦')
        .and_then(|rest| rest.rsplit_once('_'))
        .and_then(|(kind, _)| kind.parse().ok())
        .unwrap_or(Kind::Private)
}

/// A detected value: byte span, kind, original text, reverse-index form and detector order.
#[derive(Debug, Clone)]
pub(crate) struct Span {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) kind: Kind,
    pub(crate) original: String,
    pub(crate) normalised: String,
    pub(crate) order: u8,
}

const ORDER_EXPLICIT: u8 = 10;
const ORDER_MAPPED: u8 = 15;
const ORDER_KNOWN: u8 = 20;

/// Tokens and the originals they stand for, in the order they were first given out. It
/// serialises as a JSON object, so a caller can store it (encrypted) and load it back with
/// [`PiiShield::from_map`]. Loading rejects anything that isn't a `⟦KIND_n⟧` token with a
/// non-empty original.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PiiMap {
    entries: Vec<(String, String)>,
    index: HashMap<String, usize>,
}

impl PiiMap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, token: &str) -> Option<&str> {
        self.index.get(token).map(|&i| self.entries[i].1.as_str())
    }

    pub fn contains(&self, token: &str) -> bool {
        self.index.contains_key(token)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries
            .iter()
            .map(|(token, original)| (token.as_str(), original.as_str()))
    }

    /// Adds a token, keeping its first original when it is already there.
    fn insert(&mut self, token: String, original: String) {
        if !self.index.contains_key(&token) {
            self.index.insert(token.clone(), self.entries.len());
            self.entries.push((token, original));
        }
    }

    /// Builds a map from `(token, original)` pairs, rejecting malformed entries.
    pub fn try_from_pairs<I, T, O>(pairs: I) -> Result<Self, PiiFault>
    where
        I: IntoIterator<Item = (T, O)>,
        T: Into<String>,
        O: Into<String>,
    {
        let mut map = Self::new();
        for (token, original) in pairs {
            let (token, original) = (token.into(), original.into());
            if original.is_empty() || !TOKEN_EXACT_RE.is_match(&token) {
                return Err(PiiFault::new("malformed token map"));
            }
            map.insert(token, original);
        }
        Ok(map)
    }
}

impl Serialize for PiiMap {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.entries.len()))?;
        for (token, original) in &self.entries {
            map.serialize_entry(token, original)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for PiiMap {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct PairsVisitor;

        impl<'de> Visitor<'de> for PairsVisitor {
            type Value = Vec<(String, String)>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a map of PII tokens to originals")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut access: A) -> Result<Self::Value, A::Error> {
                let mut pairs = Vec::new();
                while let Some(pair) = access.next_entry::<String, String>()? {
                    pairs.push(pair);
                }
                Ok(pairs)
            }
        }

        let pairs = deserializer.deserialize_map(PairsVisitor)?;
        PiiMap::try_from_pairs(pairs).map_err(serde::de::Error::custom)
    }
}

/// Runs `f`, turning a panic into a fault so a caller never sends text it couldn't mask.
fn guard<T>(f: impl FnOnce() -> Result<T, PiiFault>) -> Result<T, PiiFault> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| Err(PiiFault::new("internal error")))
}

/// The region phone numbers without a country code belong to, from `PII_PHONE_REGION`.
pub fn phone_region() -> String {
    laravel::config()
        .section::<crate::config::pii::Pii>()
        .phone_region
        .clone()
}

/// Masks and restores one conversation's personal data. A shield made with [`PiiShield::new`]
/// is ephemeral: its map lives as long as the shield, unless the caller stores [`Self::map`].
pub struct PiiShield {
    tokens: PiiMap,
    /// `(kind, normalised original)` to token.
    reverse: HashMap<(Kind, String), String>,
    /// Numbers of literal tokens seen in any text this shield masked. They are never given out,
    /// so a restore can't turn the user's literal token into someone's value.
    literal: HashMap<Kind, HashSet<u32>>,
    /// Per kind, the lowest number that might still be free.
    lowest_free: HashMap<Kind, u32>,
    /// Matchers for originals already in the map, rebuilt when the map changes.
    mapped: Option<Vec<(Kind, LiteralSet)>>,
    known: Vec<Known>,
    known_sets: Option<Vec<(Kind, LiteralSet)>>,
    region: Option<Region>,
}

impl Default for PiiShield {
    fn default() -> Self {
        Self::new()
    }
}

impl PiiShield {
    /// An ephemeral shield reading phones in the configured region.
    pub fn new() -> Self {
        Self::in_region(&phone_region())
    }

    /// An ephemeral shield reading phones without a country code as numbers in `region`, a
    /// two-letter code such as `BD`. An unknown region makes every mask fault.
    pub fn in_region(region: &str) -> Self {
        Self {
            tokens: PiiMap::new(),
            reverse: HashMap::new(),
            literal: HashMap::new(),
            lowest_free: HashMap::new(),
            mapped: None,
            known: Vec::new(),
            known_sets: None,
            region: Region::parse(region),
        }
    }

    /// A shield that continues a stored map, in the configured region.
    pub fn from_map(map: PiiMap) -> Self {
        Self::new().with_map(map)
    }

    /// Replaces the map, so text masked earlier with it restores here.
    pub fn with_map(mut self, map: PiiMap) -> Self {
        self.adopt(map);
        self
    }

    /// Values masked wherever they appear, such as [`known_values`].
    pub fn with_known(mut self, values: Vec<Known>) -> Self {
        self.known = known::prepare(values);
        self.known_sets = None;
        self
    }

    /// Tokens given out so far and the originals they stand for.
    pub fn map(&self) -> &PiiMap {
        &self.tokens
    }

    pub fn mask(&mut self, text: &str) -> Result<String, PiiFault> {
        guard(|| self.mask_text(text))
    }

    /// Masks the string leaves of a JSON value; keys are never masked.
    pub fn mask_deep(&mut self, value: Value) -> Result<Value, PiiFault> {
        Ok(match value {
            Value::String(text) => Value::String(self.mask(&text)?),
            Value::Array(items) => Value::Array(
                items
                    .into_iter()
                    .map(|item| self.mask_deep(item))
                    .collect::<Result<_, _>>()?,
            ),
            Value::Object(fields) => Value::Object(
                fields
                    .into_iter()
                    .map(|(key, item)| Ok((key, self.mask_deep(item)?)))
                    .collect::<Result<_, PiiFault>>()?,
            ),
            other => other,
        })
    }

    /// Puts originals back for mapped tokens in any tolerated form: `⟦K_n⟧`, `[K_n]`, `[[K_n]]`,
    /// mixed brackets or bare word-bounded `K_n`. Unknown tokens stay as they are.
    pub fn restore(&self, text: &str) -> String {
        self.restore_text(text, false)
    }

    /// Like [`Self::restore`], but PRIVATE originals come back wrapped as `||original||`, for
    /// text written back into storage: the marker keeps the value masked on later calls.
    pub fn restore_stored(&self, text: &str) -> String {
        self.restore_text(text, true)
    }

    /// Restores the string leaves of a JSON value; keys and other scalars are kept.
    pub fn restore_deep(&self, value: Value) -> Value {
        match value {
            Value::String(text) => Value::String(self.restore(&text)),
            Value::Array(items) => Value::Array(items.into_iter().map(|item| self.restore_deep(item)).collect()),
            Value::Object(fields) => Value::Object(
                fields
                    .into_iter()
                    .map(|(key, item)| (key, self.restore_deep(item)))
                    .collect(),
            ),
            other => other,
        }
    }

    /// True when the text holds anything [`Self::restore`] treats as a token, mapped or not.
    /// After a restore a hit is an unknown token, so callers writing to People reject it.
    ///
    /// Fails closed on purpose: a real value that merely looks like a token (an order id
    /// `ID_12`) is rejected too.
    pub fn contains_token(text: &str) -> bool {
        RESTORE_RE.is_match(text)
    }

    /// Length in characters of the longest value this shield matches whole: a mapped original
    /// or a known value. A caller masking a slice needs a margin past it.
    pub fn longest_original(&self) -> usize {
        self.tokens
            .iter()
            .map(|(_, original)| original.chars().count())
            .chain(self.known.iter().map(|known| known.value.chars().count()))
            .max()
            .unwrap_or(0)
    }

    /// Folds this shield's map into a stored one and adopts the result. Stored values keep
    /// their token. A value new to the store keeps its local token when that number is free
    /// there, else it takes the lowest free number. Text masked before the merge must be
    /// restored before it, since a renumbered token means something else afterwards.
    pub fn merge(&mut self, stored: &PiiMap) -> Result<PiiMap, PiiFault> {
        guard(|| {
            let mut merged = stored.clone();
            let mut by_value: HashMap<(Kind, String), String> = HashMap::new();
            for (token, original) in stored.iter() {
                by_value.insert(self.key_of(token, original), token.to_owned());
            }

            let mut pending = Vec::new();
            for (token, original) in self.tokens.iter() {
                let key = self.key_of(token, original);
                if by_value.contains_key(&key) {
                    continue;
                }
                if merged.contains(token) {
                    pending.push((token.to_owned(), original.to_owned(), key));
                } else {
                    merged.insert(token.to_owned(), original.to_owned());
                    by_value.insert(key, token.to_owned());
                }
            }

            for (token, original, key) in pending {
                if by_value.contains_key(&key) {
                    continue;
                }
                let kind = kind_of(&token);
                let mut n = 1;
                while merged.contains(&self::token(kind, n)) || self.is_literal(kind, n) {
                    n += 1;
                }
                if n > TOKEN_MAX {
                    return Err(PiiFault::new("token numbers exhausted"));
                }
                merged.insert(self::token(kind, n), original);
                by_value.insert(key, self::token(kind, n));
            }

            self.adopt(merged.clone());
            Ok(merged)
        })
    }

    /// Cuts masked text to `chars` characters, then drops a trailing partial token (an unclosed
    /// `⟦…`) so a half token never goes out.
    pub fn cut(masked: &str, chars: usize) -> String {
        let mut cut: String = masked.chars().take(chars).collect();
        if let Some(open) = cut.rfind('⟦')
            && !cut[open..].contains('⟧')
        {
            cut.truncate(open);
        }
        cut
    }

    /// Keeps the last `chars` characters of masked text, then drops a leading partial token (a
    /// `…_1⟧` fragment with no opener). The tail counterpart of [`Self::cut`].
    pub fn cut_tail(masked: &str, chars: usize) -> String {
        if chars == 0 {
            return String::new();
        }
        let total = masked.chars().count();
        let tail: String = masked.chars().skip(total.saturating_sub(chars)).collect();
        let Some(close) = tail.find('⟧') else {
            return tail;
        };
        match tail.find('⟦') {
            Some(open) if open < close => tail,
            _ => tail[close + '⟧'.len_utf8()..].to_owned(),
        }
    }

    /// Cuts text bound for storage ([`Self::restore_stored`] output) to `chars` characters
    /// without leaving an unclosed `||` span, which would fault every later mask: a span the
    /// cut lands in is dropped whole.
    pub fn cut_stored(text: &str, chars: usize) -> String {
        if text.chars().count() <= chars {
            return text.to_owned();
        }
        let mut cut: String = text.chars().take(chars).collect();
        while let (_, Some(open)) = explicit_bounds(&cut) {
            cut = cut[..open].trim_end_matches(text::php_trim_char).to_owned();
        }
        cut
    }

    fn is_literal(&self, kind: Kind, n: u32) -> bool {
        self.literal.get(&kind).is_some_and(|numbers| numbers.contains(&n))
    }

    /// Replaces the map and rebuilds the reverse index and counters.
    fn adopt(&mut self, map: PiiMap) {
        self.reverse.clear();
        self.lowest_free.clear();
        self.mapped = None;
        for (token, original) in map.iter() {
            let key = self.key_of(token, original);
            self.reverse.entry(key).or_insert_with(|| token.to_owned());
        }
        self.tokens = map;
    }

    fn key_of(&self, token: &str, original: &str) -> (Kind, String) {
        let kind = kind_of(token);
        (kind, self.normalise(kind, original))
    }

    /// The reverse-index form detectors use: E.164 for phones, lowercase email, else folded.
    fn normalise(&self, kind: Kind, original: &str) -> String {
        match kind {
            Kind::Phone => self
                .region
                .as_ref()
                .and_then(|region| phone::valid_phone(&phone::fold_digits(original).0, region))
                .unwrap_or_else(|| fold(original)),
            Kind::Email => original.to_lowercase(),
            _ => fold(original),
        }
    }

    fn mask_text(&mut self, text: &str) -> Result<String, PiiFault> {
        let Some(region) = self.region.clone() else {
            return Err(PiiFault::new("unknown phone region"));
        };
        if text.is_empty() {
            return Ok(String::new());
        }

        // Tokens already in the text are reserved (idempotent re-masking), and their numbers
        // are never given out (no colliding tokens).
        let mut reserved = Vec::new();
        for caps in TOKEN_RE.captures_iter(text) {
            let whole = caps.get(0).expect("group 0 exists");
            reserved.push((whole.start(), whole.end()));
            if let (Ok(kind), Ok(n)) = (caps[1].parse::<Kind>(), caps[2].parse::<u32>()) {
                self.literal.entry(kind).or_default().insert(n);
            }
        }

        let mut spans = self.explicit_spans(text)?;
        spans.extend(self.mapped_spans(text)?);
        spans.extend(self.known_spans(text)?);
        spans.extend(detect::email_spans(text));
        spans.extend(phone::phone_spans(text, &region));
        spans.extend(detect::card_spans(text));
        spans.extend(detect::id_spans(text));
        spans.extend(detect::iban_spans(text));

        spans.sort_by_key(|span| (span.start, std::cmp::Reverse(span.end - span.start), span.order));

        let mut out = String::with_capacity(text.len());
        let mut cursor = 0;
        let mut r = 0;
        for span in spans {
            if span.start < cursor {
                continue;
            }
            while r < reserved.len() && reserved[r].1 <= span.start {
                r += 1;
            }
            // An explicit `||…||` span swallows the tokens inside it; any other span yields.
            if span.order != ORDER_EXPLICIT && r < reserved.len() && reserved[r].0 < span.end {
                continue;
            }

            out.push_str(&text[cursor..span.start]);
            out.push_str(&self.token_for(span.kind, span.original, span.normalised)?);
            cursor = span.end;
        }
        out.push_str(&text[cursor..]);

        Ok(out)
    }

    fn token_for(&mut self, kind: Kind, original: String, normalised: String) -> Result<String, PiiFault> {
        let key = (kind, normalised);
        if let Some(token) = self.reverse.get(&key) {
            return Ok(token.clone());
        }

        // Lowest number used neither by the map nor by a literal token.
        let mut n = self.lowest_free.get(&kind).copied().unwrap_or(1);
        while self.tokens.contains(&token(kind, n)) || self.is_literal(kind, n) {
            n += 1;
        }
        if n > TOKEN_MAX {
            return Err(PiiFault::new("token numbers exhausted"));
        }
        self.lowest_free.insert(kind, n + 1);
        let token = token(kind, n);
        self.tokens.insert(token.clone(), original);
        self.reverse.insert(key, token.clone());
        self.mapped = None;
        Ok(token)
    }

    /// `||…||` spans; an opener with no closer faults, since the operator asked for privacy.
    fn explicit_spans(&self, text: &str) -> Result<Vec<Span>, PiiFault> {
        let (bounds, unterminated) = explicit_bounds(text);
        if unterminated.is_some() {
            return Err(PiiFault::new("unterminated private span"));
        }

        Ok(bounds
            .into_iter()
            .map(|(open, close)| {
                // Tokens inside the span keep the values they stand for, so a restore yields
                // real text.
                let original = self.restore_inner_tokens(&text[open + 2..close]);
                Span {
                    start: open,
                    end: close + 2,
                    kind: Kind::Private,
                    normalised: fold(&original),
                    original,
                    order: ORDER_EXPLICIT,
                }
            })
            .collect())
    }

    /// Exact tokens in `body` replaced by their originals; unmapped ones stay literal.
    fn restore_inner_tokens(&self, body: &str) -> String {
        if !body.contains('⟦') {
            return body.to_owned();
        }
        TOKEN_RE
            .replace_all(body, |caps: &regex::Captures<'_>| {
                self.tokens.get(&caps[0]).unwrap_or(&caps[0]).to_owned()
            })
            .into_owned()
    }

    /// Literal repeats of every original already in the map, so restored text goes out again
    /// under its existing token. Longest first; case-insensitive for EMAIL, case-sensitive
    /// otherwise; any whitespace run matches any whitespace run; originals under 3 chars are
    /// skipped, since they are too common to match bare.
    fn mapped_spans(&mut self, text: &str) -> Result<Vec<Span>, PiiFault> {
        if self.tokens.is_empty() {
            return Ok(Vec::new());
        }

        if self.mapped.is_none() {
            let mut by_kind: Vec<(Kind, Vec<String>)> = Vec::new();
            for (token, original) in self.tokens.iter() {
                let trimmed = original.trim_matches(text::php_trim_char);
                if trimmed.chars().count() < 3 {
                    continue;
                }
                let kind = kind_of(token);
                let position = match by_kind.iter().position(|(k, _)| *k == kind) {
                    Some(position) => position,
                    None => {
                        by_kind.push((kind, Vec::new()));
                        by_kind.len() - 1
                    }
                };
                let values = &mut by_kind[position].1;
                if !values.iter().any(|value| value == original) {
                    values.push(original.to_owned());
                }
            }

            let mut sets = Vec::new();
            for (kind, mut values) in by_kind {
                values.sort_by_key(|value| std::cmp::Reverse(value.chars().count()));
                let patterns: Vec<String> = values
                    .iter()
                    .map(|value| literal_pattern(value.trim_matches(text::php_trim_char)))
                    .collect();
                for chunk in patterns.chunks(LITERAL_CHUNK) {
                    sets.push((kind, LiteralSet::new(chunk, kind == Kind::Email)?));
                }
            }
            self.mapped = Some(sets);
        }

        Ok(self.literal_spans(self.mapped.as_deref().unwrap_or_default(), text, ORDER_MAPPED))
    }

    /// Case-insensitive, letter/digit-bounded matches of known values.
    fn known_spans(&mut self, text: &str) -> Result<Vec<Span>, PiiFault> {
        if self.known.is_empty() {
            return Ok(Vec::new());
        }

        if self.known_sets.is_none() {
            let mut by_kind: Vec<(Kind, Vec<String>)> = Vec::new();
            for known in &self.known {
                let pattern = literal_pattern(&known.value);
                match by_kind.iter_mut().find(|(kind, _)| *kind == known.kind) {
                    Some((_, patterns)) => patterns.push(pattern),
                    None => by_kind.push((known.kind, vec![pattern])),
                }
            }
            let mut sets = Vec::new();
            for (kind, patterns) in by_kind {
                for chunk in patterns.chunks(LITERAL_CHUNK) {
                    sets.push((kind, LiteralSet::new(chunk, true)?));
                }
            }
            self.known_sets = Some(sets);
        }

        Ok(self.literal_spans(self.known_sets.as_deref().unwrap_or_default(), text, ORDER_KNOWN))
    }

    fn literal_spans(&self, sets: &[(Kind, LiteralSet)], text: &str, order: u8) -> Vec<Span> {
        let mut spans = Vec::new();
        for (kind, set) in sets {
            for (start, end) in set.find_all(text) {
                let value = &text[start..end];
                spans.push(Span {
                    start,
                    end,
                    kind: *kind,
                    original: value.to_owned(),
                    normalised: self.normalise(*kind, value),
                    order,
                });
            }
        }
        spans
    }

    fn restore_text(&self, text: &str, wrap_private: bool) -> String {
        if !text.contains('_') {
            return text.to_owned();
        }

        // `||…||` spans the model wrote itself: a token inside one is restored plain (the span
        // keeps it private, and a later mask swallows the whole span), never re-wrapped.
        let spans = if wrap_private {
            explicit_bounds(text).0
        } else {
            Vec::new()
        };
        let mut s = 0;

        let mut out = String::with_capacity(text.len());
        let mut cursor = 0;
        for caps in RESTORE_RE.captures_iter(text) {
            let whole = caps.get(0).expect("group 0 exists");
            let (start, found) = (whole.start(), whole.as_str());
            let mut parts = (1..caps.len()).filter_map(|i| caps.get(i));
            let (Some(kind), Some(number)) = (parts.next(), parts.next()) else {
                continue;
            };
            let token = format!("⟦{}_{}⟧", kind.as_str(), number.as_str());

            out.push_str(text.get(cursor..start).unwrap_or_default());
            cursor = cursor.max(whole.end());

            let Some(original) = self.tokens.get(&token) else {
                tracing::info!(token = found, "pii.unknown_token");
                out.push_str(found);
                continue;
            };

            while s < spans.len() && spans[s].1 + 2 <= start {
                s += 1;
            }
            let in_span = s < spans.len() && spans[s].0 < start;

            if !wrap_private || kind.as_str() != "PRIVATE" || in_span {
                out.push_str(original);
                continue;
            }

            // A token the model already wrapped (`||⟦PRIVATE_1⟧||`) is unwrapped first, so the
            // value is never wrapped twice.
            if out.ends_with("||") && text[cursor..].starts_with("||") {
                out.truncate(out.len() - 2);
                cursor += 2;
            }

            // A stray pipe run right after the token was literal in the reply (a token edge
            // blocks an opener). Once padded it would open a span with no closer, so it goes.
            if text[cursor..].starts_with('|') && explicit_bounds(&format!(" {}", &text[cursor..])).1 == Some(1) {
                cursor += text[cursor..].bytes().take_while(|&b| b == b'|').count();
            }

            // Pad so the restored `||…||` stays a span on later masks: a word char, pipe or
            // bracket glued to it would make it literal or leave an opener with no closer.
            if text::opener_blocked_by_prev(char_before(&out, out.len())) {
                out.push(' ');
            }
            out.push_str("||");
            out.push_str(original);
            out.push_str("||");
            if closer_blocked_by_next(char_at(text, cursor)) {
                out.push(' ');
            }
        }
        out.push_str(text.get(cursor..).unwrap_or_default());

        out
    }
}
