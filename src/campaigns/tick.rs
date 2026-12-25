//! The campaign's scheduled work: lapsed leases, limit pauses, branch reviews, card reminders and
//! pauses, reviewer feedback and the cost check.

use laravel::model::update;
use laravel::time::{Timestamp, ToSpan};

use crate::claude::Purpose;
use crate::claude::limits;
use crate::models::{Campaign, CampaignStatus, CampaignTask, CampaignTaskStatus, CardKind, Member};

use super::engine::{DispatchLanes, down};
use super::feedback::CollectFeedback;
use super::{
    CARD_PAUSE_HOURS, CARD_REMIND_HOURS, Event, MAX_RESUMES, OVERRUN_RATIO, actions, cards, move_task, record, spend,
};

/// Every minute: take back lapsed lanes, lift limit pauses and pick up finished branch reviews.
pub async fn minute() -> laravel::Result<()> {
    reconcile().await?;
    lift_limits().await?;
    wake_queued().await?;
    for campaign in Campaign::query()
        .filter(Campaign::status.eq(CampaignStatus::BranchReview))
        .get()
        .await?
    {
        super::engine::review_done(campaign.id).await?;
    }
    Ok(())
}

/// Tasks whose lane lease lapsed go back to the queue, up to three times; then they go down.
pub async fn reconcile() -> laravel::Result<usize> {
    let lapsed = CampaignTask::query()
        .filter(CampaignTask::status.is_in(CampaignTaskStatus::BUSY.to_vec()))
        .filter(CampaignTask::lease_until.lt(laravel::now()))
        .get()
        .await?;
    let mut count = 0;
    for task in lapsed {
        let Some(token) = task.owner_token.clone() else {
            continue;
        };
        if task.resumes >= MAX_RESUMES {
            down(task.campaign_id, &task, "Its lane was lost three times.").await?;
            count += 1;
            continue;
        }
        if move_task(
            task.id,
            CampaignTaskStatus::BUSY,
            CampaignTaskStatus::Queued,
            Some(&token),
        )
        .await?
        .is_some()
        {
            update!(CampaignTask::query().filter(CampaignTask::id.eq(task.id)) { resumes += 1 }).await?;
            record(
                task.campaign_id,
                Some(task.id),
                Member::System,
                Event::TaskRequeued {
                    number: task.number,
                    reason: "its lane stopped answering".into(),
                },
            )
            .await?;
            count += 1;
        }
    }
    if count > 0 {
        DispatchLanes.dispatch().await?;
    }
    Ok(count)
}

/// Hands out queued tasks of running campaigns, such as ones whose lane waited on a building
/// environment. The scheduler itself skips what isn't ready.
async fn wake_queued() -> laravel::Result<()> {
    let running: Vec<u64> = Campaign::query()
        .filter(Campaign::status.eq(CampaignStatus::Running))
        .filter(Campaign::limit_until.is_null())
        .get()
        .await?
        .into_iter()
        .map(|campaign| campaign.id)
        .collect();
    if running.is_empty() {
        return Ok(());
    }
    let queued = CampaignTask::query()
        .filter(CampaignTask::campaign_id.is_in(running))
        .filter(CampaignTask::status.eq(CampaignTaskStatus::Queued))
        .count()
        .await?;
    if queued > 0 {
        DispatchLanes.dispatch().await?;
    }
    Ok(())
}

/// Lifts limit pauses once Claude's guard lets background work through again.
async fn lift_limits() -> laravel::Result<()> {
    let held = Campaign::query()
        .filter(Campaign::limit_until.is_not_null())
        .get()
        .await?;
    if held.is_empty() || !limits::allow(Purpose::Campaign).await?.allowed() {
        return Ok(());
    }
    for mut campaign in held {
        update!(campaign {
            limit_until: None::<Timestamp>,
        })
        .await?;
        record(campaign.id, None, Member::System, Event::Resumed).await?;
        actions::kick(&campaign).await?;
    }
    Ok(())
}

/// Every ten minutes: remind about cards that waited a day, pause campaigns whose card waited two,
/// and stand down campaigns whose issue closed early.
pub async fn ten_minutes() -> laravel::Result<()> {
    expire_cards().await?;
    super::issues::guard_closures().await
}

pub async fn expire_cards() -> laravel::Result<()> {
    let pause_before = (laravel::now() - CARD_PAUSE_HOURS.hours()).timestamp();
    let remind_before = (laravel::now() - CARD_REMIND_HOURS.hours()).timestamp();
    for card in cards::waiting().await? {
        if !cards::expires(&card) {
            continue;
        }
        let Some(campaign) = Campaign::find(card.campaign_id).await? else {
            continue;
        };
        if card.created_at < pause_before {
            if card.kind == CardKind::ChangeConfirm {
                cards::withdraw(card.id).await?;
                cards::say(
                    campaign.id,
                    Member::Pm,
                    "Your change waited two days, so I withdrew it. The plan stays as it was.",
                )
                .await?;
                continue;
            }
            if actions::pause(campaign.id, "A card waited two days for you.").await? {
                record(
                    campaign.id,
                    card.task_id,
                    Member::System,
                    Event::CardExpired { card: card.id },
                )
                .await?;
            }
        } else if card.created_at < remind_before {
            cards::remind(&campaign, &card).await?;
        }
    }
    Ok(())
}

/// Every five minutes: read reviewer feedback on pull requests waiting for the owner.
pub async fn feedback() -> laravel::Result<()> {
    for campaign in Campaign::query()
        .filter(Campaign::status.eq(CampaignStatus::ReadyForReview))
        .get()
        .await?
    {
        CollectFeedback {
            campaign_id: campaign.id,
            forced: false,
        }
        .dispatch()
        .await?;
    }
    Ok(())
}

/// Every fifteen minutes: one notice per campaign whose spend passed 1.5 times the forecast.
pub async fn cost_check() -> laravel::Result<()> {
    for campaign in Campaign::query()
        .filter(Campaign::status.is_in(CampaignStatus::ENGAGED.to_vec()))
        .filter(Campaign::overrun_noticed.eq(false))
        .get()
        .await?
    {
        if campaign.forecast_usd <= 0.0 {
            continue;
        }
        let spent = spend(&campaign).await?;
        if spent < campaign.forecast_usd * OVERRUN_RATIO {
            continue;
        }
        let claimed = update!(Campaign::query()
            .filter(Campaign::id.eq(campaign.id))
            .filter(Campaign::overrun_noticed.eq(false)) {
            overrun_noticed: true,
        })
        .await?;
        if claimed == 0 {
            continue;
        }
        record(
            campaign.id,
            None,
            Member::System,
            Event::Overrun {
                spend_usd: spent,
                forecast_usd: campaign.forecast_usd,
            },
        )
        .await?;
        cards::tell(
            &campaign,
            format!("{} is over its forecast", campaign.label()),
            format!(
                "It has spent ${spent:.2} against a ${:.2} forecast.",
                campaign.forecast_usd
            ),
        )
        .await?;
    }
    Ok(())
}
