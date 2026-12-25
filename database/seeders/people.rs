//! Sample People data for development and screenshots: `anaya db:seed people`. Six fictional
//! people with channels, dates, a group, relationships and a little contact history, one of them
//! overdue for a check-in.

use laravel::db::{self, seeder};
use laravel::time::{Timestamp, ToSpan};

use crate::models::{Person, RelationshipType};
use crate::people;

struct Sample {
    name: &'static str,
    organization: Option<&'static str>,
    job_title: Option<&'static str>,
    every: Option<i32>,
    vip: bool,
    email: &'static str,
    phone: Option<&'static str>,
    birthday: Option<(i16, i16, Option<i32>)>,
    contacted_days_ago: Option<i64>,
}

const SAMPLES: &[Sample] = &[
    Sample {
        name: "Maya Chen",
        organization: Some("Example Studio"),
        job_title: Some("Product designer"),
        every: Some(14),
        vip: true,
        email: "maya@example.com",
        phone: Some("+1 555 0101"),
        birthday: Some((1, 3, Some(1991))),
        contacted_days_ago: Some(4),
    },
    Sample {
        name: "Jonas Berg",
        organization: Some("Northwind"),
        job_title: Some("Engineering manager"),
        every: Some(30),
        vip: false,
        email: "jonas@example.com",
        phone: None,
        birthday: Some((3, 14, None)),
        contacted_days_ago: Some(41),
    },
    Sample {
        name: "Priya Raman",
        organization: None,
        job_title: None,
        every: Some(7),
        vip: true,
        email: "priya@example.com",
        phone: Some("+1 555 0103"),
        birthday: Some((6, 22, Some(1988))),
        contacted_days_ago: Some(5),
    },
    Sample {
        name: "Tomás Ortega",
        organization: Some("Contoso"),
        job_title: Some("Founder"),
        every: Some(60),
        vip: false,
        email: "tomas@example.com",
        phone: None,
        birthday: None,
        contacted_days_ago: Some(12),
    },
    Sample {
        name: "Lea Novak",
        organization: Some("City library"),
        job_title: Some("Archivist"),
        every: None,
        vip: false,
        email: "lea@example.com",
        phone: None,
        birthday: Some((11, 2, Some(1979))),
        contacted_days_ago: None,
    },
    Sample {
        name: "Sam Okafor",
        organization: None,
        job_title: None,
        every: Some(90),
        vip: false,
        email: "sam@example.com",
        phone: Some("+1 555 0106"),
        birthday: None,
        contacted_days_ago: Some(70),
    },
];

#[seeder]
pub async fn people() -> laravel::Result<()> {
    let now = Timestamp::now();
    db::query!("INSERT INTO person_groups (name, position, created_at, updated_at) VALUES ('Close friends', 0, {now}, {now}), ('Work', 1, {now}, {now}) ON CONFLICT (name) DO NOTHING")
        .insert()
        .await?;

    let mut ids = Vec::new();
    for sample in SAMPLES {
        let (name, organization, job_title, every, vip) = (
            sample.name,
            sample.organization,
            sample.job_title,
            sample.every,
            sample.vip,
        );
        let set_at = now - (24 * 100).hours();
        db::query!(
            "INSERT INTO people (display_name, organization, job_title, contact_every_days, cadence_set_at, vip, search_blob, created_at, updated_at)
             VALUES ({name}, {organization}, {job_title}, {every}, {set_at}, {vip}, '', {now}, {now})"
        )
        .insert()
        .await?;
        let mut person = Person::query()
            .filter(Person::display_name.eq(name))
            .order_by(Person::id.desc())
            .first()
            .await?
            .expect("the person was just added");
        let id = person.id as i64;
        let email = sample.email;
        db::query!("INSERT INTO person_channels (person_id, kind, value, is_primary, position) VALUES ({id}, 'email', {email}, true, 0)")
            .insert()
            .await?;
        if let Some(phone) = sample.phone {
            db::query!("INSERT INTO person_channels (person_id, kind, label, value, is_primary, position) VALUES ({id}, 'phone', 'Mobile', {phone}, true, 1)")
                .insert()
                .await?;
        }
        if let Some((month, day, year)) = sample.birthday {
            db::query!("INSERT INTO person_dates (person_id, kind, month, day, year, remind, lead_days) VALUES ({id}, 'birthday', {month}, {day}, {year}, true, 7)")
                .insert()
                .await?;
        }
        let group = if organization.is_some() {
            "Work"
        } else {
            "Close friends"
        };
        db::query!(
            "INSERT INTO group_person (group_id, person_id) SELECT id, {id} FROM person_groups WHERE name = {group}"
        )
        .insert()
        .await?;
        if let Some(days) = sample.contacted_days_ago {
            let at = now - (24 * days).hours();
            people::log_contact(
                &mut person,
                "manual",
                at - (24 * 30).hours(),
                Some("Coffee".to_owned()),
                None,
            )
            .await?;
            people::log_contact(&mut person, "manual", at, Some("Long call".to_owned()), None).await?;
        }
        people::refresh_search(&mut person).await?;
        ids.push(person.id);
    }

    let types = RelationshipType::query().get().await?;
    let kind = |label: &str| types.iter().find(|kind| kind.label == label);
    if let (Some(friend), Some(manager)) = (kind("Friend"), kind("Manager")) {
        people::link(ids[0], ids[2], friend).await?;
        people::link(ids[0], ids[1], manager).await?;
        people::link(ids[3], ids[1], friend).await?;
    }
    Ok(())
}
