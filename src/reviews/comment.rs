//! The review Anaya posts on GitHub, built from the findings as they stand: the body with the
//! summary and what is worth a look, change requests inline where their line is in the diff, and
//! the minor findings in a collapsed report. The text never links back to Anaya, because the
//! repositories it reviews may be public.

use crate::github::{LineComment, NewReview, ReviewEvent};

use super::findings::{Item, Severity, rank, right_side_lines};

/// What gets posted.
#[derive(Clone, Debug, PartialEq)]
pub struct Payload {
    pub event: ReviewEvent,
    pub body: String,
    pub comments: Vec<LineComment>,
}

impl Payload {
    pub fn review(&self, head_sha: Option<String>) -> NewReview {
        NewReview {
            commit_id: head_sha,
            event: self.event,
            body: self.body.clone(),
            comments: self.comments.clone(),
        }
    }

    /// The body with every inline comment written out under it, for a plain comment when GitHub
    /// refuses the review, and for the preview.
    pub fn flattened(&self) -> String {
        if self.comments.is_empty() {
            return self.body.clone();
        }
        let mut text = self.body.clone();
        text.push_str("\n\n### On specific lines\n");
        for comment in &self.comments {
            text.push_str(&format!(
                "\n**{}:{}**\n\n{}\n",
                comment.path, comment.line, comment.body
            ));
        }
        text
    }
}

fn location(item: &Item) -> String {
    match item.line_start {
        Some(line) if line > 0 => format!("`{}:{line}`", item.file),
        _ => format!("`{}`", item.file),
    }
}

fn bullet(item: &Item) -> String {
    let mut text = format!(
        "- **{}** ({}) {}",
        item.title.trim(),
        item.severity.label().to_lowercase(),
        location(item)
    );
    let message = item.message.trim();
    if !message.is_empty() {
        text.push_str("\n  ");
        text.push_str(&message.replace('\n', "\n  "));
    }
    text
}

fn inline_body(item: &Item) -> String {
    let mut text = format!("**{}: {}**", item.severity.label(), item.title.trim());
    if !item.message.trim().is_empty() {
        text.push_str("\n\n");
        text.push_str(item.message.trim());
    }
    text
}

/// Builds the review. `diff` limits inline comments to lines GitHub takes; without it every
/// change request with a line goes inline.
pub fn payload(items: &[Item], diff: Option<&str>, summary: Option<&str>, specialists: usize) -> Payload {
    let mut items = items.to_vec();
    rank(&mut items);
    let valid = diff.map(right_side_lines);

    let commentable: Vec<&Item> = items
        .iter()
        .filter(|item| item.included && !item.severity.is_minor())
        .collect();
    let nogo: Vec<&Item> = commentable.iter().copied().filter(|item| item.nogo).collect();
    let go: Vec<&Item> = commentable.iter().copied().filter(|item| !item.nogo).collect();
    let report: Vec<&Item> = items
        .iter()
        .filter(|item| item.severity.is_minor() || !item.included)
        .collect();

    let mut comments = Vec::new();
    let mut unanchored = Vec::new();
    for item in &nogo {
        let anchored = item.line_start.filter(|line| *line > 0).filter(|line| match &valid {
            Some(valid) => valid.get(&item.file).is_some_and(|lines| lines.contains(line)),
            None => true,
        });
        match anchored {
            Some(line) => comments.push(LineComment {
                path: item.file.clone(),
                line: line as u64,
                body: inline_body(item),
            }),
            None => unanchored.push(*item),
        }
    }

    let total = items.len();
    let mut body = String::from("## Review by Anaya\n\n");
    body.push_str(&match total {
        0 => format!("{specialists} specialists looked at this change and found nothing to flag."),
        1 => format!("{specialists} specialists looked at this change and found 1 thing."),
        n => format!("{specialists} specialists looked at this change and found {n} things."),
    });
    body.push('\n');
    if let Some(summary) = summary.map(str::trim).filter(|summary| !summary.is_empty()) {
        body.push('\n');
        body.push_str(summary);
        body.push('\n');
    }
    if !nogo.is_empty() {
        body.push_str(&format!(
            "\n### Changes requested\n\n{} {} a change before merging{}.\n",
            nogo.len(),
            if nogo.len() == 1 {
                "finding needs"
            } else {
                "findings need"
            },
            if comments.is_empty() {
                ""
            } else {
                ", noted on the lines below"
            }
        ));
        for item in &unanchored {
            body.push('\n');
            body.push_str(&bullet(item));
        }
        if !unanchored.is_empty() {
            body.push('\n');
        }
    }
    if !go.is_empty() {
        body.push_str("\n### Worth a look\n\n");
        body.push_str(&go.iter().map(|item| bullet(item)).collect::<Vec<_>>().join("\n"));
        body.push('\n');
    }
    if !report.is_empty() {
        body.push_str(&format!(
            "\n<details>\n<summary>Minor findings ({})</summary>\n\n{}\n\n</details>\n",
            report.len(),
            report.iter().map(|item| bullet(item)).collect::<Vec<_>>().join("\n")
        ));
    }

    Payload {
        event: if nogo.is_empty() {
            ReviewEvent::Comment
        } else {
            ReviewEvent::RequestChanges
        },
        body: body.trim_end().to_owned(),
        comments,
    }
}

/// How many findings of each severity, worst first.
pub fn counts(items: &[Item]) -> Vec<(Severity, usize)> {
    Severity::ALL
        .iter()
        .map(|severity| {
            (
                *severity,
                items.iter().filter(|item| item.severity == *severity).count(),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reviews::findings::Confidence;

    fn item(id: u64, file: &str, line: Option<i64>, severity: Severity, nogo: bool) -> Item {
        Item {
            id,
            specialists: vec!["security".into()],
            severity,
            file: file.into(),
            line_start: line,
            line_end: line,
            title: format!("Finding {id}"),
            message: format!("Details {id}"),
            confidence: Confidence::High,
            included: severity != Severity::Info,
            nogo,
            touched: false,
        }
    }

    const DIFF: &str =
        "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,2 +1,3 @@\n line\n+added\n line\n";

    #[test]
    fn change_requests_go_inline_only_on_diff_lines() {
        let items = vec![
            item(1, "src/a.rs", Some(2), Severity::Critical, true),
            item(2, "src/a.rs", Some(90), Severity::High, true),
            item(3, "src/b.rs", Some(4), Severity::Medium, false),
            item(4, "src/a.rs", Some(1), Severity::Low, true),
            item(5, "src/a.rs", None, Severity::Info, false),
        ];
        let payload = payload(&items, Some(DIFF), Some("Adds a flag."), 3);
        assert_eq!(payload.event, ReviewEvent::RequestChanges);
        assert_eq!(payload.comments.len(), 1);
        assert_eq!(
            (payload.comments[0].path.as_str(), payload.comments[0].line),
            ("src/a.rs", 2)
        );
        assert!(payload.comments[0].body.starts_with("**Critical: Finding 1**"));
        let body = &payload.body;
        assert!(body.starts_with("## Review by Anaya\n\n3 specialists looked at this change and found 5 things."));
        assert!(body.contains("Adds a flag."));
        assert!(body.contains("2 findings need a change before merging, noted on the lines below."));
        assert!(
            body.contains("- **Finding 2** (high) `src/a.rs:90`"),
            "off-diff change requests stay in the body"
        );
        assert!(body.contains("### Worth a look\n\n- **Finding 3** (medium) `src/b.rs:4`"));
        assert!(body.contains("<summary>Minor findings (2)</summary>"));
        assert!(!payload.flattened().is_empty());
    }

    #[test]
    fn without_change_requests_it_is_a_comment() {
        let payload = payload(&[item(1, "a.rs", Some(1), Severity::Medium, false)], None, None, 2);
        assert_eq!(payload.event, ReviewEvent::Comment);
        assert!(payload.comments.is_empty());
        let empty = super::payload(&[], None, None, 2);
        assert!(empty.body.ends_with("found nothing to flag."));
        assert_eq!(empty.flattened(), empty.body);
    }
}
