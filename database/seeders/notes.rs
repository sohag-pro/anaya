//! Sample Notes for development and screenshots: `anaya db:seed notes`. Fictional notes, already
//! catalogued, so no model is called: pasted text, links, a document and a packet of two.

use laravel::db::Json;
use laravel::db::seeder;
use laravel::model::create;
use laravel::storage;

use crate::models::{Note, NotePacket};
use crate::notes;

struct Sample {
    kind: &'static str,
    title: &'static str,
    caption: &'static str,
    summary: &'static str,
    tags: &'static [&'static str],
    text: &'static str,
    url: Option<&'static str>,
    file: Option<&'static str>,
    mine: Option<&'static str>,
}

const SAMPLES: &[Sample] = &[
    Sample {
        kind: "text",
        title: "Sourdough starter routine",
        caption: "How often to feed the starter and how to tell it is ready.",
        summary: "Feed the starter twice a day at equal weights of flour and water. It is ready when it doubles within six hours and smells mildly sour. Keep it in the fridge between bakes and feed it the day before.",
        tags: &["baking", "sourdough", "kitchen"],
        text: "Feed twice a day: 50 g flour, 50 g water, 50 g starter.\nReady when it doubles in about 6 hours.\nFridge between bakes; feed the day before baking.",
        url: None,
        file: Some("starter.txt"),
        mine: Some("Use the wholemeal flour from the corner shop."),
    },
    Sample {
        kind: "link",
        title: "Brewing green tea well",
        caption: "Water temperature and steeping times for green tea.",
        summary: "Green tea turns bitter with boiling water. Use water around 80 degrees and steep for two minutes. Good leaves can be steeped three times, adding a little time each round.",
        tags: &["tea", "brewing"],
        text: "# Brewing green tea well\n\nWater at 80 degrees, two minutes, no longer.",
        url: Some("https://example.com/guides/green-tea"),
        file: None,
        mine: None,
    },
    Sample {
        kind: "doc",
        title: "Bike service checklist",
        caption: "What the shop checks at the yearly bike service.",
        summary: "A yearly service covers the chain, brakes, gears and tyres. Replace the chain once it stretches past the wear mark. Brake pads last about two thousand kilometres in the city.",
        tags: &["bike", "maintenance", "checklist"],
        text: "Chain: check wear, clean and oil.\nBrakes: pads and cables.\nGears: index and adjust.\nTyres: pressure and tread.",
        url: None,
        file: Some("bike-service.txt"),
        mine: Some("Next service in March."),
    },
    Sample {
        kind: "link",
        title: "Balcony herb garden",
        caption: "Which herbs grow well in pots on a sunny balcony.",
        summary: "Basil, thyme, rosemary and mint grow well in pots with six hours of sun. Mint needs its own pot because it spreads. Water in the morning and let the soil dry between waterings.",
        tags: &["garden", "herbs"],
        text: "# Balcony herb garden\n\nBasil, thyme, rosemary, mint.",
        url: Some("https://example.org/balcony-herbs"),
        file: None,
        mine: None,
    },
];

async fn note(sample: &Sample, packet_id: Option<u64>) -> laravel::Result<Note> {
    let path = match sample.file {
        Some(name) => {
            let path = notes::new_path(name);
            storage::put(&path, sample.text.as_bytes()).await?;
            Some(path)
        }
        None => None,
    };
    let tags: Vec<String> = sample.tags.iter().map(|tag| (*tag).to_owned()).collect();
    create!(Note {
        packet_id: packet_id,
        kind: sample.kind,
        title: Some(sample.title.to_owned()),
        source_url: sample.url.map(str::to_owned),
        original_filename: sample.file.map(str::to_owned),
        storage_path: path,
        mime: sample.file.map(|_| "text/plain".to_owned()),
        size_bytes: sample.text.len() as i64,
        raw_text: Some(sample.text.to_owned()),
        ai_title: Some(sample.title.to_owned()),
        ai_caption: Some(sample.caption.to_owned()),
        ai_summary: Some(sample.summary.to_owned()),
        ai_tags: Some(Json(tags)),
        ai_aliases: Some(Json(Vec::<String>::new())),
        ai_entities: Some(Json(Vec::<String>::new())),
        search_blob: Some(sample.caption.to_owned()),
        user_notes: sample.mine.map(str::to_owned),
        status: "ready",
    })
    .await
}

#[seeder]
pub async fn notes() -> laravel::Result<()> {
    for sample in SAMPLES {
        note(sample, None).await?;
    }
    let packet = create!(NotePacket {
        title: "Kitchen move",
        description: Some("Measurements and quotes for the new kitchen.".to_owned()),
        ai_title: Some("Kitchen move plans".to_owned()),
        ai_caption: Some("Measurements and two quotes for the new kitchen.".to_owned()),
        ai_summary: Some(
            "Two quotes for fitting the new kitchen and the room measurements they are based on.".to_owned()
        ),
        ai_tags: Some(Json(vec!["home".to_owned(), "kitchen".to_owned()])),
        status: "ready",
    })
    .await?;
    for (title, text) in [
        ("Kitchen measurements", "Wall A: 3.2 m. Wall B: 2.4 m. Ceiling: 2.6 m."),
        ("Fitting quote", "Fitting, two days, includes removal of the old units."),
    ] {
        let sample = Sample {
            kind: "text",
            title,
            caption: title,
            summary: text,
            tags: &["kitchen"],
            text,
            url: None,
            file: Some("kitchen.txt"),
            mine: None,
        };
        note(&sample, Some(packet.id)).await?;
    }
    Ok(())
}
