use app::models::{Person, PersonAddress, PersonChannel};
use app::pii::{Kind, Known, PiiShield, known_values};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

async fn person(name: &str) -> laravel::Result<Person> {
    create!(Person {
        display_name: name.to_owned(),
        vip: false,
        search_blob: String::new(),
    })
    .await
}

async fn channel(person: &Person, kind: &str, value: &str) -> laravel::Result<()> {
    create!(PersonChannel {
        person_id: person.id,
        kind: kind.to_owned(),
        value: value.to_owned(),
        is_primary: false,
        position: 0,
    })
    .await?;
    Ok(())
}

#[laravel::test]
async fn known_values_read_people_channels_and_addresses(_app: Application) -> laravel::Result<()> {
    let sam = person("Sam Rivera").await?;
    channel(&sam, "email", "Sam@Corp.Example").await?;
    channel(&sam, "whatsapp", "+8801855500102").await?;
    channel(&sam, "signal", "sig-handle-77").await?;
    for (kind, value) in [
        ("github", "samrivera"),
        ("telegram", "samtg"),
        ("url", "https://sam.example.com"),
    ] {
        channel(&sam, kind, value).await?;
    }
    create!(PersonAddress {
        person_id: sam.id,
        line1: Some("House 12, Road 5".to_owned()),
        line2: Some("Elm Park R/A".to_owned()),
        city: Some("Springfield".to_owned()),
        postal_code: Some("EP-1209".to_owned()),
        position: 0,
    })
    .await?;

    // A trashed person's values stay known: masking too much is safe.
    let mut ana = person("Ana Lima").await?;
    channel(&ana, "phone", "sig-handle-99").await?;
    update!(ana {
        deleted_at: Some(Timestamp::now())
    })
    .await?;

    let mut known = known_values().await?;
    known.sort_by(|a, b| a.value.cmp(&b.value));
    assert_eq!(
        known,
        vec![
            Known::new(Kind::Phone, "+8801855500102"),
            Known::new(Kind::Addr, "EP-1209"),
            Known::new(Kind::Addr, "Elm Park R/A"),
            Known::new(Kind::Addr, "House 12, Road 5"),
            Known::new(Kind::Email, "Sam@Corp.Example"),
            Known::new(Kind::Phone, "sig-handle-77"),
            Known::new(Kind::Phone, "sig-handle-99"),
        ]
    );

    let mut shield = PiiShield::in_region("BD").with_known(known);
    let text = "Ping sam@corp.example at house 12, road 5 (EP-1209), sig-handle-99, \
                gh samrivera, Springfield";
    let masked = shield.mask(text).expect("masks");
    assert_eq!(
        masked,
        "Ping ⟦EMAIL_1⟧ at ⟦ADDR_1⟧ (⟦ADDR_2⟧), ⟦PHONE_1⟧, gh samrivera, Springfield"
    );
    assert_eq!(shield.restore(&masked), text);

    Ok(())
}

#[laravel::test]
async fn the_shield_reads_its_phone_region_from_config(_app: Application) -> laravel::Result<()> {
    assert_eq!(app::pii::phone_region(), "BD");

    let mut shield = PiiShield::new();
    let masked = shield.mask("call 01755500101").expect("masks");
    assert_eq!(masked, "call ⟦PHONE_1⟧");

    let mut shield = PiiShield::from_map(shield.map().clone());
    assert_eq!(shield.mask("again 01755500101").expect("masks"), "again ⟦PHONE_1⟧");

    Ok(())
}
