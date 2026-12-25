mod support;

use app::campaigns::cards::{self, NewCard};
use app::models::{
    Campaign, CampaignCard, CampaignSource, CampaignStatus, CardKind, CardOption, CardStatus, Member, RepoSource,
    Repository, Review, ReviewSource, ReviewStatus,
};
use laravel::model::create;
use laravel::testing::prelude::*;
use support::*;

async fn campaign(number: i32, title: &str) -> laravel::Result<Campaign> {
    let repo = match Repository::query().first().await? {
        Some(repo) => repo,
        None => {
            create!(Repository {
                owner: "example-org",
                name: "example-app",
                default_branch: "main",
                archived: false,
                disabled: false,
                can_push: true,
                enabled: true,
                auto_review: false,
                source: RepoSource::Github,
            })
            .await?
        }
    };
    create!(Campaign {
        repository_id: repo.id,
        source: CampaignSource::Owner,
        issue_url: format!("https://github.com/example-org/example-app/issues/{number}"),
        issue_number: number,
        issue_title: title.to_owned(),
        base_branch: "main",
        feature_branch: format!("anaya/{number}-work"),
        status: CampaignStatus::AwaitingPlanApproval,
        calls_cap: 50,
    })
    .await
}

async fn ask(campaign: &Campaign, kind: CardKind, body: &str) -> laravel::Result<CampaignCard> {
    cards::open(
        campaign,
        NewCard::new(kind, Member::Pm, body).options(vec![
            CardOption::new("yes", "Yes"),
            CardOption::new("other", "Something else").with_text(5),
        ]),
    )
    .await
}

#[laravel::test]
async fn the_inbox_lists_open_cards_and_waiting_reviews(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let orders = campaign(12, "Export orders as CSV").await?;
    let login = campaign(30, "Fix the login page").await?;
    let question = ask(&orders, CardKind::Question, "Should cancelled orders be included?").await?;
    ask(&login, CardKind::PlanApproval, "The plan is ready.").await?;
    // Plain messages and answered cards stay out.
    cards::say(orders.id, Member::Pm, "I'm reading the issue now.").await?;
    let done = ask(&login, CardKind::Question, "Keep the old page?").await?;
    laravel::model::update!(CampaignCard::query().filter(CampaignCard::id.eq(done.id)) {
        status: CardStatus::Answered,
    })
    .await?;
    create!(Review {
        repo: "example-org/example-app",
        number: 40,
        url: "https://github.com/example-org/example-app/pull/40",
        title: "Add a dark theme",
        status: ReviewStatus::AwaitingApproval,
        source: ReviewSource::Manual,
    })
    .await?;
    assert_eq!(app::inbox::badge().await?, 3);

    let get = |query: &str| {
        app.get(format!("/inbox{query}"))
            .acting_as(&user)
            .with_session(passed_session())
    };
    get("")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Inbox/Index")
        .has_count("items", 3)
        .equals("total", 3)
        .equals("counts.questions", 1)
        .equals("counts.approvals", 1)
        .equals("counts.reviews", 1)
        .equals("badges.inbox", 3)
        .equals("badges.campaigns", 2);
    get("?filter=questions")
        .await
        .assert_inertia()
        .has_count("items", 1)
        .equals("items.0.cardId", question.id)
        .equals("items.0.campaign", orders.label());
    get("?q=login%20plan")
        .await
        .assert_inertia()
        .has_count("items", 1)
        .equals("items.0.group", "approvals");
    get("?filter=nonsense")
        .await
        .assert_inertia()
        .equals("filter", "all")
        .has_count("items", 3);

    // An answer from the Inbox settles the same card the chat shows.
    let post = |option: &str, text: &str| {
        app.post(format!("/campaign-cards/{}", question.id))
            .acting_as(&user)
            .with_session(passed_session())
            .form([("option", option.to_owned()), ("text", text.to_owned())])
    };
    post("other", "no").await.assert_invalid(&["text"]);
    post("missing", "").await.assert_invalid(&["text"]);
    post("other", "Only paid orders.").await.assert_redirect();
    let answered = CampaignCard::find(question.id).await?.unwrap();
    assert_eq!(answered.status, CardStatus::Answered);
    assert_eq!(answered.answer.as_deref(), Some("Only paid orders."));
    assert_eq!(answered.answered_with.as_deref(), Some("other"));
    post("yes", "").await.assert_invalid(&["text"]);
    get("").await.assert_inertia().has_count("items", 2);
    Ok(())
}

#[laravel::test]
async fn the_inbox_is_empty_without_waiting_work(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    app.get("/inbox")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("items", 0)
        .equals("total", 0)
        .equals("badges.inbox", 0);
    Ok(())
}
