//! The catalog a model writes for each note and packet: a short title, a one-line caption, a
//! summary, tags, other names it might be searched by, the proper nouns in it, and a net of
//! related words so a search finds it by meaning as well as by its exact words.

use serde::Deserialize;

use crate::llm::{self, LlmResult, Purpose};

/// The most content sent for a catalog: 70% from the start and 30% from the end.
pub const MAX_CHARS: usize = 8_000;

const NOTE_PROMPT: &str = "You catalog one item in a personal knowledge base so its owner can find it again later.
Read the metadata and the content, then reply with a JSON object with these keys:
- \"title\": 2 to 8 words naming what this is.
- \"caption\": one sentence, at most 160 characters.
- \"summary\": 3 to 5 sentences on what it says and why it may matter.
- \"tags\": 3 to 10 lowercase, hyphenated topic tags.
- \"aliases\": 5 to 20 other words or phrases someone might search for it by.
- \"entities\": up to 15 real proper nouns in it: people, places, organizations, products.
- \"search_blob\": 100 to 500 words of synonyms, related terms and likely questions it answers.
Write in the content's own language. Never invent facts that are not in the content.";

const PACKET_PROMPT: &str = "You catalog a group of items its owner saved together in a personal knowledge base.
Read the group's title, description and its items, then reply with a JSON object with these keys:
- \"title\": 2 to 8 words naming what the group is about.
- \"caption\": one sentence, at most 160 characters.
- \"summary\": 3 to 5 sentences on what the items have in common and what they add up to.
- \"tags\": 3 to 10 lowercase, hyphenated topic tags.
- \"search_blob\": 100 to 300 words of synonyms and related terms.
Never invent facts that are not in the items.";

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Catalog {
    pub title: String,
    pub caption: String,
    pub summary: String,
    pub tags: Vec<String>,
    pub aliases: Vec<String>,
    pub entities: Vec<String>,
    pub search_blob: String,
}

impl Catalog {
    /// A catalog with no title, no summary and no tags means the model found nothing to say.
    pub fn is_empty(&self) -> bool {
        let title = self.title.trim().to_lowercase();
        (title.is_empty() || title == "untitled" || title == "untitled note")
            && self.summary.trim().is_empty()
            && self.tags.is_empty()
    }

    /// Trims, lowercases tags, and caps lengths so a chatty model can't bloat a row.
    pub fn tidy(mut self) -> Self {
        let cap = |text: &str, max: usize| text.trim().chars().take(max).collect::<String>();
        self.title = cap(&self.title, 500);
        self.caption = cap(&self.caption, 1_000);
        self.summary = cap(&self.summary, 4_000);
        self.search_blob = cap(&self.search_blob, 8_000);
        let list = |items: Vec<String>, max: usize, lower: bool| {
            let mut seen = Vec::new();
            for item in items {
                let item = item.trim();
                let item = if lower {
                    item.to_lowercase().replace(' ', "-")
                } else {
                    item.to_owned()
                };
                if !item.is_empty() && item.chars().count() <= 80 && !seen.contains(&item) {
                    seen.push(item);
                }
                if seen.len() == max {
                    break;
                }
            }
            seen
        };
        self.tags = list(self.tags, 10, true);
        self.aliases = list(self.aliases, 20, false);
        self.entities = list(self.entities, 15, false);
        self
    }
}

/// Keeps the head and tail of long content, marking the cut.
pub fn clip(content: &str, max: usize) -> String {
    let count = content.chars().count();
    if count <= max {
        return content.to_owned();
    }
    let head = max * 7 / 10;
    let tail = max - head;
    let start: String = content.chars().take(head).collect();
    let end: String = content.chars().skip(count - tail).collect();
    format!("{start}\n\n[... {} characters left out ...]\n\n{end}", count - max)
}

pub struct NoteInput<'a> {
    pub kind: &'a str,
    pub source_url: Option<&'a str>,
    pub filename: Option<&'a str>,
    pub mime: Option<&'a str>,
    pub content: &'a str,
}

pub fn note_message(input: &NoteInput<'_>) -> String {
    let mut message = format!("Metadata:\n- kind: {}\n", input.kind);
    if let Some(url) = input.source_url {
        message.push_str(&format!("- source: {url}\n"));
    }
    if let Some(name) = input.filename {
        message.push_str(&format!("- file name: {name}\n"));
    }
    if let Some(mime) = input.mime {
        message.push_str(&format!("- type: {mime}\n"));
    }
    message.push_str("\nContent:\n");
    message.push_str(&clip(input.content, MAX_CHARS));
    message
}

pub async fn note(message: String) -> LlmResult<Catalog> {
    let answer = llm::ask(Purpose::NoteCatalog)
        .system(NOTE_PROMPT)
        .user(message)
        .json()
        .send()
        .await?;
    Ok(answer.json::<Catalog>()?.tidy())
}

pub async fn packet(message: String) -> LlmResult<Catalog> {
    let answer = llm::ask(Purpose::PacketCatalog)
        .system(PACKET_PROMPT)
        .user(message)
        .json()
        .send()
        .await?;
    Ok(answer.json::<Catalog>()?.tidy())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_content_keeps_its_head_and_tail() {
        let text = format!("{}{}", "a".repeat(9_000), "z".repeat(1_000));
        let clipped = clip(&text, MAX_CHARS);
        assert!(clipped.starts_with(&"a".repeat(5_600)));
        assert!(clipped.ends_with(&"z".repeat(1_000)));
        assert!(clipped.contains("2000 characters left out"));
    }

    #[test]
    fn tidy_dedupes_and_caps_tags() {
        let catalog = Catalog {
            title: "  Tea  ".into(),
            tags: vec!["Green Tea".into(), "green-tea".into(), " ".into()],
            ..Catalog::default()
        }
        .tidy();
        assert_eq!(catalog.title, "Tea");
        assert_eq!(catalog.tags, vec!["green-tea"]);
    }

    #[test]
    fn an_untitled_catalog_is_empty() {
        assert!(
            Catalog {
                title: "Untitled".into(),
                ..Catalog::default()
            }
            .is_empty()
        );
        assert!(
            !Catalog {
                title: "Tea".into(),
                ..Catalog::default()
            }
            .is_empty()
        );
    }
}
