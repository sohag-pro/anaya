//! The Inbox: one queue of the questions, approvals and reviews waiting on the owner.

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::Value;

use crate::inbox;

#[laravel::query]
pub struct IndexQuery {
    /// One of the inbox groups, or all.
    filter: Option<String>,
    /// Words to look for in the title, body, campaign, issue or repository.
    q: Option<String>,
}

/// `GET /inbox`.
pub async fn index(Query(query): Query<IndexQuery>) -> laravel::Result<Page> {
    let all = inbox::items().await?;
    let filter = query
        .filter
        .filter(|filter| inbox::GROUPS.contains(&filter.as_str()))
        .unwrap_or_else(|| "all".into());
    let q = query.q.unwrap_or_default();
    let items: Vec<Value> = all
        .iter()
        .filter(|item| filter == "all" || item["group"] == filter.as_str())
        .filter(|item| {
            q.trim().is_empty() || {
                let haystack = ["title", "body", "campaign", "issue", "repo"]
                    .iter()
                    .filter_map(|key| item[*key].as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                inbox::matches(&haystack, &q)
            }
        })
        .cloned()
        .collect();
    let counts: serde_json::Map<String, Value> = inbox::GROUPS
        .iter()
        .map(|group| {
            let count = all.iter().filter(|item| item["group"] == *group).count();
            (group.to_string(), Value::from(count))
        })
        .collect();
    Ok(inertia::render(
        "Inbox/Index",
        props! {
            items => items,
            total => all.len(),
            counts => counts,
            filter => filter,
            q => q,
        },
    ))
}
