//! Citation markers. A reply cites a record as `[[note:12]]`, `[[task:3]]`, `[[person:7]]` or
//! `[[expense:41]]`. Only records that were in the turn's context survive; any other marker is
//! dropped, so a model can never point at something it did not read.

use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

static MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[\[(note|task|person|expense):([0-9]{1,12})\]\]").expect("marker pattern compiles"));
static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t]{2,}").expect("space pattern compiles"));
static SPACE_BEFORE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r" +([.,;:!?])").expect("punctuation pattern compiles"));

/// A record the turn's context held, which the reply may cite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Source {
    pub kind: &'static str,
    pub id: u64,
    pub title: String,
}

impl Source {
    pub fn new(kind: &'static str, id: u64, title: impl Into<String>) -> Self {
        Self {
            kind,
            id,
            title: title.into().chars().take(80).collect(),
        }
    }

    pub fn marker(&self) -> String {
        format!("[[{}:{}]]", self.kind, self.id)
    }

    pub fn href(&self) -> String {
        match self.kind {
            "note" => format!("/notes/{}", self.id),
            "task" => "/tasks".to_owned(),
            "person" => format!("/people/{}", self.id),
            _ => "/money".to_owned(),
        }
    }
}

/// Keeps the markers that name an allowed record, drops the rest, and returns the cited sources
/// in the order the reply first cites them.
pub fn keep(text: &str, allowed: &[Source]) -> (String, Vec<Source>) {
    let mut cited: Vec<Source> = Vec::new();
    let kept = MARKER.replace_all(text, |captures: &regex::Captures| {
        let kind = &captures[1];
        let id: u64 = captures[2].parse().unwrap_or(0);
        match allowed.iter().find(|source| source.kind == kind && source.id == id) {
            Some(source) => {
                if !cited.contains(source) {
                    cited.push(source.clone());
                }
                source.marker()
            }
            None => String::new(),
        }
    });
    (tidy(&kept), cited)
}

/// The reply with every marker taken out, for WhatsApp, and its sources listed at the end.
pub fn plain(text: &str, sources: &[Source]) -> String {
    let mut out = tidy(&MARKER.replace_all(text, ""));
    if !sources.is_empty() {
        let titles: Vec<&str> = sources.iter().map(|source| source.title.as_str()).collect();
        out.push_str("\n\nFrom: ");
        out.push_str(&titles.join(", "));
    }
    out
}

fn tidy(text: &str) -> String {
    let collapsed = SPACES.replace_all(text, " ");
    SPACE_BEFORE.replace_all(&collapsed, "$1").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_records_in_the_context_survive() {
        let allowed = vec![
            Source::new("note", 12, "Green tea"),
            Source::new("task", 3, "Call Maya"),
        ];
        let (text, cited) = keep(
            "Brew at 80 degrees [[note:12]] [[note:99]]. Then call [[task:3]] and [[note:12]].",
            &allowed,
        );
        assert_eq!(
            text,
            "Brew at 80 degrees [[note:12]]. Then call [[task:3]] and [[note:12]]."
        );
        assert_eq!(cited, allowed);
    }

    #[test]
    fn whatsapp_gets_titles_in_place_of_markers() {
        let sources = vec![Source::new("note", 12, "Green tea")];
        assert_eq!(
            plain("Brew at 80 degrees [[note:12]].", &sources),
            "Brew at 80 degrees.\n\nFrom: Green tea"
        );
        assert_eq!(plain("No sources [[person:1]] here.", &[]), "No sources here.");
    }
}
