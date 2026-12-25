//! The Inbox: everything waiting on the owner in one list. Campaign cards are stored once, as
//! chat messages, so the Inbox is a query over the open ones, beside the reviews that wait on the
//! owner. Nothing here is stored apart from a dismissal, which answers the card.

use serde_json::{Value, json};

use crate::models::{Campaign, CampaignCard, CardKind, Repository, Review, ReviewStatus};

/// The filter groups.
pub const GROUPS: &[&str] = &["questions", "approvals", "decisions", "ready", "failed", "reviews"];

/// Which group a card falls in.
pub fn group(kind: CardKind) -> &'static str {
    match kind {
        CardKind::Question => "questions",
        CardKind::PlanApproval
        | CardKind::ChangeConfirm
        | CardKind::Proposal
        | CardKind::CiApproval
        | CardKind::Budget => "approvals",
        CardKind::PrReady => "ready",
        CardKind::Failed => "failed",
        CardKind::Message
        | CardKind::TaskStuck
        | CardKind::Untested
        | CardKind::EnvFault
        | CardKind::PartialDelivery => "decisions",
    }
}

/// Whether an item matches a search: every word appears in its title, body, campaign or repo.
pub fn matches(haystack: &str, query: &str) -> bool {
    let haystack = haystack.to_lowercase();
    query
        .split_whitespace()
        .all(|word| haystack.contains(&word.to_lowercase()))
}

/// Everything waiting on the owner, newest first, as the page shows it.
pub async fn items() -> laravel::Result<Vec<Value>> {
    let cards = crate::campaigns::cards::waiting().await?;
    let ids: Vec<u64> = cards.iter().map(|card| card.campaign_id).collect();
    let campaigns = Campaign::query().filter(Campaign::id.is_in(ids)).get().await?;
    let repositories = Repository::query().get().await?;
    let repo_name = |id: u64| {
        repositories
            .iter()
            .find(|repo| repo.id == id)
            .map(Repository::full_name)
            .unwrap_or_default()
    };
    let mut out: Vec<(laravel::time::Timestamp, Value)> = Vec::new();
    for card in &cards {
        let Some(campaign) = campaigns.iter().find(|campaign| campaign.id == card.campaign_id) else {
            continue;
        };
        out.push((
            card.created_at,
            card_item(card, campaign, &repo_name(campaign.repository_id)),
        ));
    }
    for review in Review::query()
        .filter(Review::status.is_in(ReviewStatus::NEEDS_YOU.to_vec()))
        .get()
        .await?
    {
        out.push((review.created_at, review_item(&review)));
    }
    out.sort_by_key(|item| std::cmp::Reverse(item.0));
    Ok(out.into_iter().map(|(_, item)| item).collect())
}

fn card_item(card: &CampaignCard, campaign: &Campaign, repo: &str) -> Value {
    json!({
        "id": format!("card-{}", card.id),
        "group": group(card.kind),
        "kind": card.kind,
        "cardId": card.id,
        "title": crate::campaigns::cards::title(campaign, card.kind),
        "body": card.body,
        "campaign": campaign.label(),
        "campaignId": campaign.id,
        "issue": format!("#{} {}", campaign.issue_number, campaign.issue_title),
        "repo": repo,
        "href": campaign.url(),
        "options": card.choices(),
        "recommended": card.recommended,
        "createdAt": card.created_at,
    })
}

fn review_item(review: &Review) -> Value {
    let waiting = review.status == ReviewStatus::AwaitingApproval;
    json!({
        "id": format!("review-{}", review.id),
        "group": "reviews",
        "kind": if waiting { "review_approval" } else { "review_ready" },
        "reviewId": review.id,
        "title": if waiting {
            format!("Approve the review of {}", review.label())
        } else {
            format!("Post the review of {}", review.label())
        },
        "body": review.title,
        "campaign": null,
        "issue": null,
        "repo": review.repo,
        "href": format!("/reviews/{}", review.id),
        "options": [],
        "createdAt": review.created_at,
    })
}

/// The count beside Inbox in the sidebar.
pub async fn badge() -> laravel::Result<u64> {
    Ok(crate::campaigns::cards::open_count().await? + crate::reviews::badge().await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_fall_into_groups() {
        assert_eq!(group(CardKind::Question), "questions");
        assert_eq!(group(CardKind::PlanApproval), "approvals");
        assert_eq!(group(CardKind::TaskStuck), "decisions");
        assert_eq!(group(CardKind::PrReady), "ready");
        assert!(GROUPS.contains(&group(CardKind::Failed)));
    }

    #[test]
    fn search_needs_every_word() {
        assert!(matches("C-4 Add CSV export example-org/example-app", "csv c-4"));
        assert!(!matches("C-4 Add CSV export", "csv pdf"));
        assert!(matches("anything", ""));
    }
}
