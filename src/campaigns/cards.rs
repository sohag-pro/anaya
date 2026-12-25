//! Cards. A card is one record that is both a chat message and, while open, an item waiting on
//! the owner: the campaign chat shows it, the Inbox lists it, web push announces it once and
//! WhatsApp gets its buttons. Answering is a compare-and-set from open, so a tap on WhatsApp and
//! a click on the page never both act.

use async_trait::async_trait;
use laravel::model::{create, update};
use laravel::time::ToSpan;
use serde_json::Value;

use crate::models::{Campaign, CampaignCard, CardKind, CardOption, CardStatus, Member, User, WaButton};
use crate::push::{self, Notification};
use crate::whatsapp::Outgoing;
use crate::whatsapp::cards::{CardHandler, ReplyId};

use super::{Event, FAILED_INBOX_HOURS, actions, clip, record};

/// The WhatsApp card kind.
pub const KIND: &str = "campaign";
/// The longest card body.
pub const BODY_MAX: usize = 4000;
/// The longest typed answer.
pub const ANSWER_MAX: usize = 2000;

/// A card about to open.
#[derive(Debug, Clone)]
pub struct NewCard {
    pub kind: CardKind,
    pub author: Member,
    pub body: String,
    pub options: Vec<CardOption>,
    pub recommended: Option<String>,
    pub task_id: Option<u64>,
    /// Work stops until the owner answers, so WhatsApp may reach them outside the window.
    pub blocking: bool,
    pub pinned: bool,
    pub meta: Option<Value>,
}

impl NewCard {
    pub fn new(kind: CardKind, author: Member, body: impl Into<String>) -> Self {
        Self {
            kind,
            author,
            body: body.into(),
            options: Vec::new(),
            recommended: None,
            task_id: None,
            blocking: false,
            pinned: false,
            meta: None,
        }
    }

    pub fn options(mut self, options: Vec<CardOption>) -> Self {
        self.options = options;
        self
    }

    pub fn task(mut self, task_id: u64) -> Self {
        self.task_id = Some(task_id);
        self
    }

    pub fn blocking(mut self) -> Self {
        self.blocking = true;
        self
    }

    pub fn pinned(mut self) -> Self {
        self.pinned = true;
        self
    }

    pub fn recommended(mut self, answer: Option<String>) -> Self {
        self.recommended = answer;
        self
    }

    pub fn meta(mut self, meta: Value) -> Self {
        self.meta = Some(meta);
        self
    }
}

/// Opens a card in the chat, records it and tells the owner once.
pub async fn open(campaign: &Campaign, card: NewCard) -> laravel::Result<CampaignCard> {
    let kind_key = serde_json::to_value(card.kind)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default();
    let row = create!(CampaignCard {
        campaign_id: campaign.id,
        task_id: card.task_id,
        kind: card.kind,
        author: card.author,
        body: clip(&card.body, BODY_MAX),
        options: Some(laravel::db::Json(card.options)),
        recommended: card.recommended,
        status: CardStatus::Open,
        pinned: card.pinned,
        blocking: card.blocking,
        meta: card.meta.map(laravel::db::Json),
    })
    .await?;
    record(
        campaign.id,
        card.task_id,
        card.author,
        Event::CardOpened {
            card: row.id,
            kind: kind_key,
        },
    )
    .await?;
    announce(campaign, &row).await?;
    Ok(row)
}

/// Posts a plain message in the chat.
pub async fn say(campaign_id: u64, author: Member, body: impl Into<String>) -> laravel::Result<CampaignCard> {
    let body: String = body.into();
    create!(CampaignCard {
        campaign_id: campaign_id,
        kind: CardKind::Message,
        author: author,
        body: clip(&body, BODY_MAX),
        status: CardStatus::Info,
    })
    .await
}

/// The title web push and WhatsApp show for a card.
pub fn title(campaign: &Campaign, kind: CardKind) -> String {
    let label = campaign.label();
    match kind {
        CardKind::Message => format!("{label}: a message from the PM"),
        CardKind::Question => format!("{label} has a question"),
        CardKind::PlanApproval => format!("{label}'s plan waits for you"),
        CardKind::ChangeConfirm => format!("{label}: confirm a change"),
        CardKind::Proposal => format!("New campaign proposed: {label}"),
        CardKind::TaskStuck => format!("{label}: a task is stuck"),
        CardKind::Untested => format!("{label}: tests could not run"),
        CardKind::CiApproval => format!("{label}: approve a CI change"),
        CardKind::EnvFault => format!("{label}: the environment is down"),
        CardKind::PartialDelivery => format!("{label}: part of the work is down"),
        CardKind::Budget => format!("{label} used every call it may make"),
        CardKind::PrReady => format!("{label} is ready for your review"),
        CardKind::Failed => format!("{label} failed"),
    }
}

async fn owner_of(campaign: &Campaign) -> laravel::Result<Option<u64>> {
    if campaign.user_id.is_some() {
        return Ok(campaign.user_id);
    }
    Ok(User::query().order_by(User::id).first().await?.map(|user| user.id))
}

/// One web push per card, mirrored to WhatsApp with the card's buttons.
async fn announce(campaign: &Campaign, card: &CampaignCard) -> laravel::Result<()> {
    let Some(user_id) = owner_of(campaign).await? else {
        return Ok(());
    };
    let claimed = update!(CampaignCard::query()
        .filter(CampaignCard::id.eq(card.id))
        .filter(CampaignCard::pushed.eq(false)) {
        pushed: true,
    })
    .await?;
    if claimed == 0 {
        return Ok(());
    }
    let title = title(campaign, card.kind);
    let body = clip(&card.body, 400);
    let mut notification =
        Notification::new(title.clone(), body.clone(), campaign.url()).tag("campaigns", format!("card{}", card.id));
    notification = notification.whatsapp(whatsapp_card(&title, &body, card));
    if card.blocking {
        notification = notification.urgent();
    }
    push::notify(user_id, &notification).await;
    Ok(())
}

/// The WhatsApp copy: the card's buttons that need no typed text, up to three.
pub fn whatsapp_card(title: &str, body: &str, card: &CampaignCard) -> Outgoing {
    let buttons: Vec<WaButton> = card
        .choices()
        .into_iter()
        .filter(|option| option.text.is_none())
        .map(|option| WaButton {
            id: ReplyId::format(KIND, card.id, &option.id),
            title: clip(&option.label, 20),
        })
        .collect();
    let mut text = format!("*{title}*\n{body}");
    if card.choices().iter().any(|option| option.text.is_some()) {
        text.push_str("\n\nOpen Anaya to answer in your own words.");
    }
    Outgoing::new(text).card(KIND, card.id, buttons)
}

/// Withdraws one open card.
pub async fn withdraw(card_id: u64) -> laravel::Result<bool> {
    let moved = update!(CampaignCard::query()
        .filter(CampaignCard::id.eq(card_id))
        .filter(CampaignCard::status.eq(CardStatus::Open)) {
        status: CardStatus::Withdrawn,
    })
    .await?;
    Ok(moved > 0)
}

/// Withdraws a campaign's open cards of these kinds.
pub async fn withdraw_kinds(campaign_id: u64, kinds: &[CardKind]) -> laravel::Result<()> {
    update!(CampaignCard::query()
        .filter(CampaignCard::campaign_id.eq(campaign_id))
        .filter(CampaignCard::status.eq(CardStatus::Open))
        .filter(CampaignCard::kind.is_in(kinds.to_vec())) {
        status: CardStatus::Withdrawn,
    })
    .await?;
    Ok(())
}

/// Withdraws a campaign's open cards of one kind that aren't about a task.
pub async fn withdraw_kinds_without_task(campaign_id: u64, kind: CardKind) -> laravel::Result<()> {
    update!(CampaignCard::query()
        .filter(CampaignCard::campaign_id.eq(campaign_id))
        .filter(CampaignCard::status.eq(CardStatus::Open))
        .filter(CampaignCard::task_id.is_null())
        .filter(CampaignCard::kind.eq(kind)) {
        status: CardStatus::Withdrawn,
    })
    .await?;
    Ok(())
}

/// Withdraws the open cards about one task.
pub async fn withdraw_task(task_id: u64) -> laravel::Result<()> {
    update!(CampaignCard::query()
        .filter(CampaignCard::task_id.eq(task_id))
        .filter(CampaignCard::status.eq(CardStatus::Open)) {
        status: CardStatus::Withdrawn,
    })
    .await?;
    Ok(())
}

/// Withdraws every open card of a campaign, as it ends.
pub async fn withdraw_all(campaign_id: u64) -> laravel::Result<()> {
    update!(CampaignCard::query()
        .filter(CampaignCard::campaign_id.eq(campaign_id))
        .filter(CampaignCard::status.eq(CardStatus::Open)) {
        status: CardStatus::Withdrawn,
    })
    .await?;
    Ok(())
}

/// The open cards of a campaign.
pub async fn open_cards(campaign_id: u64) -> laravel::Result<Vec<CampaignCard>> {
    CampaignCard::query()
        .filter(CampaignCard::campaign_id.eq(campaign_id))
        .filter(CampaignCard::status.eq(CardStatus::Open))
        .order_by(CampaignCard::id)
        .get()
        .await
}

/// Every open card waiting on the owner, oldest first. Failed cards drop out after 48 hours.
pub async fn waiting() -> laravel::Result<Vec<CampaignCard>> {
    let cutoff = (laravel::now() - FAILED_INBOX_HOURS.hours()).timestamp();
    let cards = CampaignCard::query()
        .filter(CampaignCard::status.eq(CardStatus::Open))
        .order_by(CampaignCard::id)
        .get()
        .await?;
    Ok(cards
        .into_iter()
        .filter(|card| card.kind != CardKind::Failed || card.created_at > cutoff)
        .collect())
}

pub async fn open_count() -> laravel::Result<u64> {
    Ok(waiting().await?.len() as u64)
}

/// The owner answers a card with one of its options, and the words it asks for. Returns what to
/// tell them, or why the answer was refused.
pub async fn answer(
    card_id: u64,
    option_id: &str,
    text: Option<&str>,
    by: &str,
) -> laravel::Result<Result<String, String>> {
    let Some(card) = CampaignCard::find(card_id).await? else {
        return Ok(Err("That card is gone.".into()));
    };
    if !card.is_open() {
        return Ok(Err("That card was already answered.".into()));
    }
    let Some(option) = card.option(option_id) else {
        return Ok(Err("That answer isn't one of the card's choices.".into()));
    };
    let text = text.map(str::trim).filter(|text| !text.is_empty());
    if let Some(min) = option.text {
        let length = text.map_or(0, |text| text.chars().count());
        if length < min as usize {
            return Ok(Err(format!(
                "Write at least {min} characters for \"{}\".",
                option.label
            )));
        }
    }
    if text.is_some_and(|text| text.chars().count() > ANSWER_MAX) {
        return Ok(Err(format!("Keep the answer under {ANSWER_MAX} characters.")));
    }
    let answer = text.map(str::to_owned).unwrap_or_else(|| option.label.clone());
    let claimed = update!(CampaignCard::query()
        .filter(CampaignCard::id.eq(card.id))
        .filter(CampaignCard::status.eq(CardStatus::Open)) {
        status: CardStatus::Answered,
        answer: Some(answer.clone()),
        answered_with: Some(option.id.clone()),
        answered_at: Some(laravel::now()),
    })
    .await?;
    if claimed == 0 {
        return Ok(Err("That card was already answered.".into()));
    }
    record(
        card.campaign_id,
        card.task_id,
        Member::Owner,
        Event::Answered {
            card: card.id,
            by: by.to_owned(),
        },
    )
    .await?;
    let card = CampaignCard::find(card.id).await?.unwrap_or(card);
    actions::on_answer(&card, &option, text).await
}

/// Reminds the owner once about a card that waited a day.
pub async fn remind(campaign: &Campaign, card: &CampaignCard) -> laravel::Result<()> {
    let claimed = update!(CampaignCard::query()
        .filter(CampaignCard::id.eq(card.id))
        .filter(CampaignCard::reminded_at.is_null()) {
        reminded_at: Some(laravel::now()),
    })
    .await?;
    if claimed == 0 {
        return Ok(());
    }
    record(
        campaign.id,
        card.task_id,
        Member::System,
        Event::CardReminded { card: card.id },
    )
    .await?;
    if let Some(user_id) = owner_of(campaign).await? {
        let notification = Notification::new(
            format!("Still waiting: {}", title(campaign, card.kind)),
            "This has waited a day. The campaign pauses if it waits another.",
            campaign.url(),
        )
        .tag("campaigns", format!("card{}", card.id));
        push::notify(user_id, &notification).await;
    }
    Ok(())
}

/// Whether a card's age counts toward the reminder and the pause.
pub fn expires(card: &CampaignCard) -> bool {
    !matches!(
        card.kind,
        CardKind::Message | CardKind::Proposal | CardKind::PrReady | CardKind::Failed
    )
}

/// Tells the owner about a campaign event that has no card, such as an overrun.
pub async fn tell(campaign: &Campaign, title: String, body: String) -> laravel::Result<()> {
    if let Some(user_id) = owner_of(campaign).await? {
        let notification = Notification::new(title, body, campaign.url()).tag("campaigns", campaign.id);
        push::notify(user_id, &notification).await;
    }
    Ok(())
}

/// Campaign cards on WhatsApp: a tap answers the card with that button.
pub struct CampaignCardHandler;

#[async_trait]
impl CardHandler for CampaignCardHandler {
    fn kind(&self) -> &'static str {
        KIND
    }

    async fn handle(&self, reference: &str, action: &str) -> laravel::Result<String> {
        let Ok(id) = reference.parse::<u64>() else {
            return Ok("That card is gone.".into());
        };
        Ok(match answer(id, action, None, "WhatsApp").await? {
            Ok(done) => done,
            Err(refused) => refused,
        })
    }
}
