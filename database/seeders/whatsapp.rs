//! Sample WhatsApp data for development and screenshots: `anaya db:seed whatsapp`. A fictional
//! conversation with a fictional number: a reminder card and its button tap, a photo saved to
//! Notes, a voice note, and alerts sent and skipped while the window was closed. Nothing is sent.

use laravel::db::{Json, seeder};
use laravel::model::create;
use laravel::time::{Timestamp, ToSpan};

use crate::models::{WaButton, WaDirection, WaMedia, WaStatus, WhatsAppMessage};

/// A number from the range kept for fiction.
const OWNER: &str = "15550100123";

struct Sample {
    minutes_ago: i64,
    direction: WaDirection,
    kind: &'static str,
    body: &'static str,
    status: WaStatus,
    buttons: Vec<WaButton>,
    card: Option<(&'static str, &'static str)>,
    reply_id: Option<&'static str>,
    template: bool,
    media: Option<WaMedia>,
}

fn sample(
    minutes_ago: i64,
    direction: WaDirection,
    kind: &'static str,
    body: &'static str,
    status: WaStatus,
) -> Sample {
    Sample {
        minutes_ago,
        direction,
        kind,
        body,
        status,
        buttons: Vec::new(),
        card: None,
        reply_id: None,
        template: false,
        media: None,
    }
}

#[seeder]
pub async fn whatsapp() -> laravel::Result<()> {
    let now = Timestamp::now();
    let samples = vec![
        Sample {
            template: true,
            ..sample(
                30 * 60,
                WaDirection::Out,
                "template",
                "Services: the photo library is down.",
                WaStatus::Read,
            )
        },
        sample(
            29 * 60,
            WaDirection::Out,
            "text",
            "Daily money summary: 3 expenses waiting.",
            WaStatus::SkippedWindow,
        ),
        sample(180, WaDirection::In, "text", "/status", WaStatus::Processed),
        sample(
            179,
            WaDirection::Out,
            "text",
            "WhatsApp is open until tomorrow.",
            WaStatus::Read,
        ),
        Sample {
            buttons: vec![
                WaButton {
                    id: "task:1:done".into(),
                    title: "Done".into(),
                },
                WaButton {
                    id: "task:1:snooze".into(),
                    title: "Snooze 1 hour".into(),
                },
            ],
            card: Some(("task", "1")),
            ..sample(
                120,
                WaDirection::Out,
                "interactive",
                "Reminder: Renew the parking permit",
                WaStatus::Read,
            )
        },
        Sample {
            reply_id: Some("task:1:done"),
            ..sample(118, WaDirection::In, "button_reply", "Done", WaStatus::Processed)
        },
        sample(
            117,
            WaDirection::Out,
            "text",
            "Done: Renew the parking permit",
            WaStatus::Delivered,
        ),
        Sample {
            media: Some(WaMedia {
                id: "sample-media-1".into(),
                mime: Some("image/jpeg".into()),
                size_bytes: Some(182_000),
                ..WaMedia::default()
            }),
            ..sample(45, WaDirection::In, "image", "Corner shop receipt", WaStatus::Processed)
        },
        sample(44, WaDirection::Out, "text", "Saved to Notes: 1 photo.", WaStatus::Sent),
        Sample {
            media: Some(WaMedia {
                id: "sample-media-2".into(),
                mime: Some("audio/ogg".into()),
                voice: true,
                skipped: Some("Sample data has no file.".into()),
                ..WaMedia::default()
            }),
            ..sample(12, WaDirection::In, "voice", "", WaStatus::Processed)
        },
    ];

    for (index, sample) in samples.into_iter().enumerate() {
        let at = now - sample.minutes_ago.minutes();
        let (card_kind, card_ref) = sample
            .card
            .map(|(kind, reference)| (Some(kind.to_owned()), Some(reference.to_owned())))
            .unwrap_or((None, None));
        let wamid = (sample.status != WaStatus::SkippedWindow).then(|| format!("wamid.sample.{}", index + 1));
        create!(WhatsAppMessage {
            wamid: wamid,
            direction: sample.direction,
            kind: sample.kind,
            peer: OWNER,
            body: sample.body,
            status: sample.status,
            error: None::<String>,
            sent_at: Some(at),
            status_at: Some(at + 1.minutes()),
            context_wamid: None::<String>,
            reply_id: sample.reply_id.map(str::to_owned),
            card_kind: card_kind,
            card_ref: card_ref,
            buttons: (!sample.buttons.is_empty()).then_some(Json(sample.buttons)),
            alert: None::<String>,
            template: sample.template,
            urgent: sample.template,
            media: sample.media.map(Json),
            created_at: at,
            updated_at: at,
        })
        .await?;
    }
    Ok(())
}
