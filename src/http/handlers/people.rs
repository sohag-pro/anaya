//! The People screens: the list, a person's page, the editor, the trash and the People settings.

use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::InvalidInput;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::models::{
    ContactEvent, Person, PersonAddress, PersonChannel, PersonDate, PersonField, PersonGroup, Relationship,
    RelationshipType,
};
use crate::people::{self, Cadence, reminders};

const LIST_CAP: usize = 500;
const TIMELINE: u64 = 50;

fn text(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

async fn groups_json() -> laravel::Result<Vec<Value>> {
    Ok(PersonGroup::query()
        .order_by(PersonGroup::position)
        .order_by(PersonGroup::name)
        .get()
        .await?
        .iter()
        .map(|group| json!({ "id": group.id, "name": group.name }))
        .collect())
}

async fn types_json() -> laravel::Result<Vec<Value>> {
    Ok(RelationshipType::query()
        .order_by(RelationshipType::position)
        .get()
        .await?
        .iter()
        .map(|kind| {
            json!({
                "id": kind.id,
                "label": kind.label,
                "inverseLabel": kind.inverse_label,
                "symmetric": kind.is_symmetric,
            })
        })
        .collect())
}

async fn memberships() -> laravel::Result<Vec<(u64, u64)>> {
    #[derive(laravel::db::FromRow)]
    struct Row {
        group_id: i64,
        person_id: i64,
    }
    let rows: Vec<Row> = laravel::db::table("group_person").get().await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.group_id as u64, row.person_id as u64))
        .collect())
}

/// The soonest yearly date for a person, as the list shows it.
fn next_date(dates: &[&PersonDate], today: laravel::time::civil::Date) -> Option<Value> {
    dates
        .iter()
        .filter_map(|date| {
            let on = people::next_occurrence(date.month, date.day, today)?;
            let days = today.until(on).map(|span| span.get_days()).unwrap_or(0);
            Some((on, days, *date))
        })
        .min_by_key(|(on, _, _)| *on)
        .map(|(on, days, date)| {
            json!({
                "kind": date.kind,
                "label": match (date.kind.as_str(), date.title.as_deref()) {
                    ("custom", Some(title)) => title.to_owned(),
                    (kind, _) => people::date_kind(kind).unwrap_or("Date").to_owned(),
                },
                "on": on,
                "days": days,
                "turns": people::turns(date.year, on),
            })
        })
}

#[laravel::query]
pub struct ListQuery {
    q: Option<String>,
    filter: Option<String>,
    group: Option<u64>,
    sort: Option<String>,
}

/// `GET /people`.
pub async fn index(Query(query): Query<ListQuery>) -> laravel::Result<Page> {
    let now = Timestamp::now();
    let zone = crate::settings::timezone().await?;
    let today = people::today(&zone);
    let search = query.q.as_deref().map(str::trim).filter(|q| !q.is_empty());
    let found = match search {
        Some(q) => people::search(q, LIST_CAP * 4).await?,
        None => {
            Person::query()
                .filter(Person::deleted_at.is_null())
                .order_by(Person::display_name)
                .get()
                .await?
        }
    };
    let ids: Vec<u64> = found.iter().map(|person| person.id).collect();
    let channels = PersonChannel::query()
        .filter(PersonChannel::person_id.is_in(ids.clone()))
        .get()
        .await?;
    let dates = PersonDate::query()
        .filter(PersonDate::person_id.is_in(ids.clone()))
        .get()
        .await?;
    let members = memberships().await?;

    let filter = query.filter.as_deref().unwrap_or("all");
    let mut rows: Vec<(Value, Option<i64>, Option<Timestamp>)> = Vec::new();
    for person in &found {
        let state = people::cadence(person, now);
        let mine: Vec<&PersonDate> = dates.iter().filter(|date| date.person_id == person.id).collect();
        let next = next_date(&mine, today);
        let next_days = next.as_ref().and_then(|next| next["days"].as_i64());
        let group_ids: Vec<u64> = members
            .iter()
            .filter(|(_, p)| *p == person.id)
            .map(|(g, _)| *g)
            .collect();
        let keep = match filter {
            "overdue" => state.is_some_and(|state| state.state == Cadence::Overdue),
            "upcoming" => next_days.is_some_and(|days| days <= 14),
            "vip" => person.vip,
            _ => true,
        } && query.group.is_none_or(|group| group_ids.contains(&group));
        if !keep {
            continue;
        }
        let primary = channels
            .iter()
            .filter(|channel| channel.person_id == person.id)
            .min_by_key(|channel| (!channel.is_primary, channel.position));
        rows.push((
            json!({
                "id": person.id,
                "name": person.display_name,
                "organization": person.organization,
                "jobTitle": person.job_title,
                "vip": person.vip,
                "channel": primary.map(|channel| json!({ "kind": channel.kind, "value": channel.value })),
                "cadence": state,
                "lastContactAt": person.last_contact_at,
                "nextDate": next,
                "groups": group_ids,
            }),
            next_days,
            person.last_contact_at,
        ));
    }
    match query.sort.as_deref() {
        // Never contacted first, then the longest ago.
        Some("contact") => rows.sort_by_key(|(_, _, last)| last.map_or(i64::MIN, |at| at.as_second())),
        Some("next_date") => rows.sort_by_key(|(_, days, _)| days.unwrap_or(i64::MAX)),
        _ => {}
    }
    let total = Person::query().filter(Person::deleted_at.is_null()).count().await?;
    let trashed = Person::query().filter(Person::deleted_at.is_not_null()).count().await?;
    rows.truncate(LIST_CAP);
    Ok(inertia::render(
        "People/Index",
        props! {
            people => rows.into_iter().map(|(row, _, _)| row).collect::<Vec<_>>(),
            total => total,
            trashed => trashed,
            overdue => people::badge().await?,
            groups => groups_json().await?,
            query => json!({
                "q": query.q,
                "filter": filter,
                "group": query.group,
                "sort": query.sort.as_deref().unwrap_or("name"),
            }),
        },
    ))
}

async fn person(id: u64) -> laravel::Result<Person> {
    Person::find(id).await?.or_abort(404)
}

async fn live_person(id: u64) -> laravel::Result<Person> {
    let found = person(id).await?;
    if found.deleted_at.is_some() {
        laravel::abort!(404);
    }
    Ok(found)
}

async fn children(person_id: u64) -> laravel::Result<Value> {
    let channels = PersonChannel::query()
        .filter(PersonChannel::person_id.eq(person_id))
        .order_by(PersonChannel::position)
        .get()
        .await?;
    let addresses = PersonAddress::query()
        .filter(PersonAddress::person_id.eq(person_id))
        .order_by(PersonAddress::position)
        .get()
        .await?;
    let dates = PersonDate::query()
        .filter(PersonDate::person_id.eq(person_id))
        .get()
        .await?;
    let fields = PersonField::query()
        .filter(PersonField::person_id.eq(person_id))
        .order_by(PersonField::position)
        .get()
        .await?;
    let groups: Vec<u64> = memberships()
        .await?
        .into_iter()
        .filter(|(_, p)| *p == person_id)
        .map(|(g, _)| g)
        .collect();
    let zone = crate::settings::timezone().await?;
    let today = people::today(&zone);
    Ok(json!({
        "channels": channels.iter().map(|channel| json!({
            "id": channel.id,
            "kind": channel.kind,
            "label": channel.label,
            "value": channel.value,
            "isPrimary": channel.is_primary,
            "href": people::quick_link(&channel.kind, &channel.value),
        })).collect::<Vec<_>>(),
        "addresses": addresses.iter().map(|address| json!({
            "id": address.id,
            "label": address.label,
            "line1": address.line1,
            "line2": address.line2,
            "city": address.city,
            "region": address.region,
            "postalCode": address.postal_code,
            "countryCode": address.country_code,
        })).collect::<Vec<_>>(),
        "dates": dates.iter().map(|date| {
            let on = people::next_occurrence(date.month, date.day, today);
            json!({
                "id": date.id,
                "kind": date.kind,
                "title": date.title,
                "month": date.month,
                "day": date.day,
                "year": date.year,
                "remind": date.remind,
                "leadDays": date.lead_days,
                "next": on,
                "days": on.map(|on| today.until(on).map(|span| span.get_days()).unwrap_or(0)),
                "turns": on.and_then(|on| people::turns(date.year, on)),
            })
        }).collect::<Vec<_>>(),
        "fields": fields.iter().map(|field| json!({ "id": field.id, "label": field.label, "value": field.value })).collect::<Vec<_>>(),
        "groups": groups,
    }))
}

fn person_json(person: &Person) -> Value {
    json!({
        "id": person.id,
        "displayName": person.display_name,
        "firstName": person.first_name,
        "lastName": person.last_name,
        "nickname": person.nickname,
        "organization": person.organization,
        "jobTitle": person.job_title,
        "bio": person.bio,
        "relationshipTypeId": person.relationship_type_id,
        "contactEveryDays": person.contact_every_days,
        "lastContactAt": person.last_contact_at,
        "vip": person.vip,
        "deletedAt": person.deleted_at,
    })
}

/// `GET /people/{id}`.
pub async fn show(Params(id): Params<u64>) -> laravel::Result<Page> {
    let found = live_person(id).await?;
    let mut edges = Vec::new();
    for edge in people::edges(found.id).await? {
        if let Some(other) = Person::find(edge.other)
            .await?
            .filter(|other| other.deleted_at.is_none())
        {
            edges.push(json!({ "id": edge.id, "label": edge.label, "personId": other.id, "name": other.display_name }));
        }
    }
    let timeline = ContactEvent::query()
        .filter(ContactEvent::person_id.eq(found.id))
        .order_by(ContactEvent::occurred_at.desc())
        .limit(TIMELINE)
        .get()
        .await?;
    let relationship = match found.relationship_type_id {
        Some(type_id) => RelationshipType::find(type_id).await?.map(|kind| kind.label),
        None => None,
    };
    Ok(inertia::render(
        "People/Show",
        props! {
            person => person_json(&found),
            relationship => relationship,
            cadence => people::cadence(&found, Timestamp::now()),
            details => children(found.id).await?,
            edges => edges,
            timeline => timeline.iter().map(|event| json!({
                "id": event.id,
                "kind": event.kind,
                "at": event.occurred_at,
                "summary": event.summary,
            })).collect::<Vec<_>>(),
            groups => groups_json().await?,
            types => types_json().await?,
        },
    ))
}

async fn editor(found: Option<&Person>) -> laravel::Result<Page> {
    let details = match found {
        Some(found) => children(found.id).await?,
        None => json!({ "channels": [], "addresses": [], "dates": [], "fields": [], "groups": [] }),
    };
    Ok(inertia::render(
        "People/Edit",
        props! {
            person => found.map(person_json),
            details => details,
            groups => groups_json().await?,
            types => types_json().await?,
            channelKinds => people::CHANNEL_KINDS.iter().map(|(value, label)| json!({ "value": value, "label": label })).collect::<Vec<_>>(),
            dateKinds => people::DATE_KINDS.iter().map(|(value, label)| json!({ "value": value, "label": label })).collect::<Vec<_>>(),
            cadencePresets => people::CADENCE_PRESETS,
        },
    ))
}

/// `GET /people/new`.
pub async fn create_form() -> laravel::Result<Page> {
    editor(None).await
}

/// `GET /people/{id}/edit`.
pub async fn edit(Params(id): Params<u64>) -> laravel::Result<Page> {
    let found = live_person(id).await?;
    editor(Some(&found)).await
}

/// Blank fields arrive as null; read them as empty text.
fn blank<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Deserialize)]
struct ChannelInput {
    #[serde(default, deserialize_with = "blank")]
    kind: String,
    label: Option<String>,
    #[serde(default, deserialize_with = "blank")]
    value: String,
    #[serde(default)]
    is_primary: bool,
}

#[derive(Debug, Deserialize)]
struct AddressInput {
    label: Option<String>,
    line1: Option<String>,
    line2: Option<String>,
    city: Option<String>,
    region: Option<String>,
    postal_code: Option<String>,
    country_code: Option<String>,
}

#[derive(Debug, Deserialize, PartialEq)]
struct DateInput {
    #[serde(default, deserialize_with = "blank")]
    kind: String,
    title: Option<String>,
    month: i16,
    day: i16,
    year: Option<i32>,
    #[serde(default = "yes")]
    remind: bool,
    #[serde(default = "seven")]
    lead_days: i32,
}

fn yes() -> bool {
    true
}

fn seven() -> i32 {
    7
}

#[derive(Debug, Deserialize)]
struct FieldInput {
    #[serde(default, deserialize_with = "blank")]
    label: String,
    #[serde(default, deserialize_with = "blank")]
    value: String,
}

#[derive(Debug, Deserialize)]
struct PersonInput {
    #[serde(default, deserialize_with = "blank")]
    display_name: String,
    first_name: Option<String>,
    last_name: Option<String>,
    nickname: Option<String>,
    organization: Option<String>,
    job_title: Option<String>,
    bio: Option<String>,
    relationship_type_id: Option<u64>,
    contact_every_days: Option<i32>,
    #[serde(default)]
    channels: Vec<ChannelInput>,
    #[serde(default)]
    addresses: Vec<AddressInput>,
    #[serde(default)]
    dates: Vec<DateInput>,
    #[serde(default)]
    fields: Vec<FieldInput>,
    #[serde(default)]
    groups: Vec<u64>,
}

fn too_long(value: &Option<String>, max: usize) -> bool {
    value.as_deref().is_some_and(|value| value.chars().count() > max)
}

impl PersonInput {
    async fn check(&mut self) -> laravel::Result<()> {
        let mut errors = InvalidInput::new();
        self.display_name = self.display_name.trim().to_owned();
        if self.display_name.is_empty() {
            errors.add("display_name", "Give this person a name.");
        } else if self.display_name.chars().count() > 160 {
            errors.add("display_name", "Keep the name to 160 characters or fewer.");
        }
        for (field, value, max) in [
            ("first_name", &self.first_name, 80),
            ("last_name", &self.last_name, 80),
            ("nickname", &self.nickname, 80),
            ("organization", &self.organization, 160),
            ("job_title", &self.job_title, 160),
            ("bio", &self.bio, 10_000),
        ] {
            if too_long(value, max) {
                errors.add(field, format!("Keep it to {max} characters or fewer."));
            }
        }
        if let Some(type_id) = self.relationship_type_id
            && RelationshipType::find(type_id).await?.is_none()
        {
            errors.add("relationship_type_id", "Choose one of the relationships.");
        }
        if self.contact_every_days.is_some_and(|days| !(1..=3650).contains(&days)) {
            errors.add("contact_every_days", "Choose a number of days from 1 to 3650.");
        }
        self.channels.retain(|channel| !channel.value.trim().is_empty());
        for (index, channel) in self.channels.iter().enumerate() {
            if people::channel_kind(&channel.kind).is_none() {
                errors.add(format!("channels.{index}.kind"), "Choose a kind.");
            }
            if channel.value.trim().chars().count() > 255 || too_long(&channel.label, 60) {
                errors.add(format!("channels.{index}.value"), "Keep it to 255 characters or fewer.");
            }
        }
        self.addresses.retain(|address| {
            [
                &address.line1,
                &address.line2,
                &address.city,
                &address.region,
                &address.postal_code,
            ]
            .iter()
            .any(|part| text(part).is_some())
        });
        for (index, address) in self.addresses.iter().enumerate() {
            if text(&address.country_code)
                .is_some_and(|code| code.len() != 2 || !code.chars().all(|c| c.is_ascii_alphabetic()))
            {
                errors.add(
                    format!("addresses.{index}.country_code"),
                    "Use a two-letter country code.",
                );
            }
        }
        let mut birthdays = 0;
        for (index, date) in self.dates.iter().enumerate() {
            if people::date_kind(&date.kind).is_none() {
                errors.add(format!("dates.{index}.kind"), "Choose a kind.");
            }
            let year = date.year.and_then(|year| i16::try_from(year).ok()).unwrap_or(2000);
            let valid = i8::try_from(date.month)
                .ok()
                .zip(i8::try_from(date.day).ok())
                .is_some_and(|(month, day)| laravel::time::civil::Date::new(year, month, day).is_ok());
            if !valid {
                errors.add(format!("dates.{index}.day"), "That day doesn't exist.");
            }
            if date.year.is_some_and(|year| !(1900..=2100).contains(&year)) {
                errors.add(format!("dates.{index}.year"), "Use a year from 1900 to 2100.");
            }
            if !(0..=60).contains(&date.lead_days) {
                errors.add(format!("dates.{index}.lead_days"), "Remind from 0 to 60 days ahead.");
            }
            if date.kind == "custom" && text(&date.title).is_none() {
                errors.add(format!("dates.{index}.title"), "Name this date.");
            }
            if date.kind == "birthday" {
                birthdays += 1;
                if birthdays > 1 {
                    errors.add(format!("dates.{index}.kind"), "A person has one birthday.");
                }
            }
        }
        self.fields
            .retain(|field| !field.label.trim().is_empty() || !field.value.trim().is_empty());
        for (index, field) in self.fields.iter().enumerate() {
            if field.label.trim().is_empty() {
                errors.add(format!("fields.{index}.label"), "Name this field.");
            }
            if field.label.chars().count() > 80 || field.value.chars().count() > 2000 {
                errors.add(format!("fields.{index}.value"), "Keep it shorter.");
            }
        }
        let known: Vec<u64> = PersonGroup::query().get().await?.iter().map(|group| group.id).collect();
        self.groups.retain(|group| known.contains(group));
        self.groups.dedup();
        if errors.is_empty() { Ok(()) } else { Err(errors.into()) }
    }
}

async fn save_children(person: &Person, input: &PersonInput) -> laravel::Result<()> {
    PersonChannel::query()
        .filter(PersonChannel::person_id.eq(person.id))
        .delete()
        .await?;
    let primary = input
        .channels
        .iter()
        .position(|channel| channel.is_primary)
        .unwrap_or(0);
    for (position, channel) in input.channels.iter().enumerate() {
        create!(PersonChannel {
            person_id: person.id,
            kind: channel.kind.clone(),
            label: text(&channel.label),
            value: channel.value.trim().to_owned(),
            is_primary: position == primary,
            position: position as i32,
        })
        .await?;
    }
    PersonAddress::query()
        .filter(PersonAddress::person_id.eq(person.id))
        .delete()
        .await?;
    for (position, address) in input.addresses.iter().enumerate() {
        create!(PersonAddress {
            person_id: person.id,
            label: text(&address.label),
            line1: text(&address.line1),
            line2: text(&address.line2),
            city: text(&address.city),
            region: text(&address.region),
            postal_code: text(&address.postal_code),
            country_code: text(&address.country_code).map(|code| code.to_uppercase()),
            position: position as i32,
        })
        .await?;
    }
    // Dates that did not change keep their rows, so their reminders stay as they are.
    let existing = PersonDate::query()
        .filter(PersonDate::person_id.eq(person.id))
        .get()
        .await?;
    let mut kept = Vec::new();
    for date in existing {
        let same = input.dates.iter().position(|wanted| {
            wanted.kind == date.kind
                && text(&wanted.title) == date.title
                && wanted.month == date.month
                && wanted.day == date.day
                && wanted.year == date.year
                && wanted.remind == date.remind
                && wanted.lead_days == date.lead_days
        });
        match same.filter(|index| !kept.contains(index)) {
            Some(index) => kept.push(index),
            None => {
                reminders::supersede_date(person.id, date.id).await?;
                date.delete().await?;
            }
        }
    }
    for (index, date) in input.dates.iter().enumerate() {
        if kept.contains(&index) {
            continue;
        }
        create!(PersonDate {
            person_id: person.id,
            kind: date.kind.clone(),
            title: text(&date.title),
            month: date.month,
            day: date.day,
            year: date.year,
            remind: date.remind,
            lead_days: date.lead_days,
        })
        .await?;
    }
    PersonField::query()
        .filter(PersonField::person_id.eq(person.id))
        .delete()
        .await?;
    for (position, field) in input.fields.iter().enumerate() {
        create!(PersonField {
            person_id: person.id,
            label: field.label.trim().to_owned(),
            value: field.value.trim().to_owned(),
            position: position as i32,
        })
        .await?;
    }
    let person_id = person.id as i64;
    laravel::db::query!("DELETE FROM group_person WHERE person_id = {person_id}")
        .statement()
        .await?;
    for group in &input.groups {
        let group_id = *group as i64;
        laravel::db::query!(
            "INSERT INTO group_person (group_id, person_id) VALUES ({group_id}, {person_id}) ON CONFLICT DO NOTHING"
        )
        .insert()
        .await?;
    }
    Ok(())
}

fn input(request: &Request) -> laravel::Result<PersonInput> {
    let body: Value = request.json().unwrap_or(Value::Null);
    serde_json::from_value(body).map_err(|_| {
        InvalidInput::new()
            .with("display_name", "Something in the form didn't read. Try again.")
            .into()
    })
}

/// `POST /people`.
pub async fn store(request: Request) -> laravel::Result<Redirect> {
    let mut form = input(&request)?;
    form.check().await?;
    let mut found = create!(Person {
        display_name: form.display_name.clone(),
        first_name: text(&form.first_name),
        last_name: text(&form.last_name),
        nickname: text(&form.nickname),
        organization: text(&form.organization),
        job_title: text(&form.job_title),
        bio: text(&form.bio),
        relationship_type_id: form.relationship_type_id,
        contact_every_days: form.contact_every_days,
        cadence_set_at: form.contact_every_days.map(|_| Timestamp::now()),
        vip: false,
        search_blob: String::new(),
    })
    .await?;
    save_children(&found, &form).await?;
    people::refresh_search(&mut found).await?;
    reminders::recheck(&found).await?;
    Ok(Redirect::to(format!("/people/{}", found.id)).with("status", "Added."))
}

/// `PUT /people/{id}`.
pub async fn update(Params(id): Params<u64>, request: Request) -> laravel::Result<Redirect> {
    let mut found = live_person(id).await?;
    let mut form = input(&request)?;
    form.check().await?;
    let cadence_changed = found.contact_every_days != form.contact_every_days;
    let cadence_set_at = if cadence_changed {
        form.contact_every_days.map(|_| Timestamp::now())
    } else {
        found.cadence_set_at
    };
    update!(found {
        display_name: form.display_name.clone(),
        first_name: text(&form.first_name),
        last_name: text(&form.last_name),
        nickname: text(&form.nickname),
        organization: text(&form.organization),
        job_title: text(&form.job_title),
        bio: text(&form.bio),
        relationship_type_id: form.relationship_type_id,
        contact_every_days: form.contact_every_days,
        cadence_set_at: cadence_set_at,
    })
    .await?;
    if cadence_changed {
        reminders::supersede(found.id, Some("contact")).await?;
    }
    save_children(&found, &form).await?;
    people::refresh_search(&mut found).await?;
    reminders::recheck(&found).await?;
    Ok(Redirect::to(format!("/people/{}", found.id)).with("status", "Saved."))
}

/// `DELETE /people/{id}`: to the trash.
pub async fn destroy(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let mut found = live_person(id).await?;
    people::trash(&mut found).await?;
    Ok(Redirect::to("/people").with("status", format!("{} moved to the trash.", found.display_name)))
}

/// `GET /people/trash`.
pub async fn trash() -> laravel::Result<Page> {
    let trashed = Person::query()
        .filter(Person::deleted_at.is_not_null())
        .order_by(Person::deleted_at.desc())
        .get()
        .await?;
    Ok(inertia::render(
        "People/Trash",
        props! {
            people => trashed.iter().map(|person| json!({
                "id": person.id,
                "name": person.display_name,
                "deletedAt": person.deleted_at,
            })).collect::<Vec<_>>(),
            days => people::TRASH_DAYS,
        },
    ))
}

/// `POST /people/{id}/restore`.
pub async fn restore(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let mut found = person(id).await?;
    people::restore(&mut found).await?;
    reminders::recheck(&found).await?;
    Ok(Redirect::back().with("status", format!("{} is back.", found.display_name)))
}

/// `DELETE /people/{id}/purge`: delete for good, from the trash only.
pub async fn purge(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let found = person(id).await?;
    if found.deleted_at.is_none() {
        return Ok(Redirect::back().with("error", "Move this person to the trash first."));
    }
    let name = found.display_name.clone();
    found.delete().await?;
    Ok(Redirect::back().with("status", format!("{name} is deleted.")))
}

/// `POST /people/{id}/vip`.
pub async fn toggle_vip(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let mut found = live_person(id).await?;
    let vip = !found.vip;
    update!(found { vip: vip }).await?;
    Ok(Redirect::back())
}

#[derive(Debug, Deserialize)]
struct ContactInput {
    summary: Option<String>,
}

/// `POST /people/{id}/contact`.
pub async fn log_contact(Params(id): Params<u64>, request: Request) -> laravel::Result<Redirect> {
    let mut found = live_person(id).await?;
    let body: ContactInput =
        serde_json::from_value(request.json().unwrap_or(Value::Null)).unwrap_or(ContactInput { summary: None });
    let summary = text(&body.summary);
    if summary.as_deref().is_some_and(|summary| summary.chars().count() > 500) {
        return Err(InvalidInput::new()
            .with("summary", "Keep it to 500 characters or fewer.")
            .into());
    }
    people::log_contact(&mut found, "manual", Timestamp::now(), summary, None).await?;
    Ok(Redirect::back().with("status", "Contact logged."))
}

/// `DELETE /people/{id}/contact/{event}`.
pub async fn unlog_contact(Params((id, event_id)): Params<(u64, u64)>) -> laravel::Result<Redirect> {
    let event = ContactEvent::query()
        .filter(ContactEvent::id.eq(event_id))
        .filter(ContactEvent::person_id.eq(id))
        .first()
        .await?
        .or_abort(404)?;
    people::unlog(event).await?;
    Ok(Redirect::back().with("status", "Removed from the log."))
}

#[derive(Debug, Deserialize)]
struct LinkInput {
    person_id: Option<u64>,
    type_id: Option<u64>,
}

/// `POST /people/{id}/relationships`: `person_id` is this person's `type_id`.
pub async fn link(Params(id): Params<u64>, request: Request) -> laravel::Result<Redirect> {
    let found = live_person(id).await?;
    let body: LinkInput = serde_json::from_value(request.json().unwrap_or(Value::Null)).unwrap_or(LinkInput {
        person_id: None,
        type_id: None,
    });
    let mut errors = InvalidInput::new();
    let other = match body.person_id {
        Some(other) if other != found.id => Person::find(other).await?.filter(|other| other.deleted_at.is_none()),
        _ => None,
    };
    let kind = match body.type_id {
        Some(type_id) => RelationshipType::find(type_id).await?,
        None => None,
    };
    if other.is_none() {
        errors.add("person_id", "Choose someone else from your people.");
    }
    if kind.is_none() {
        errors.add("type_id", "Choose a relationship.");
    }
    let (Some(other), Some(kind)) = (other, kind) else {
        return Err(errors.into());
    };
    if !people::link(found.id, other.id, &kind).await? {
        return Ok(Redirect::back().with("error", "That relationship is already there."));
    }
    Ok(Redirect::back().with("status", format!("Linked {}.", other.display_name)))
}

/// `DELETE /people/{id}/relationships/{edge}`.
pub async fn unlink(Params((id, edge_id)): Params<(u64, u64)>) -> laravel::Result<Redirect> {
    let edge = Relationship::find(edge_id).await?.or_abort(404)?;
    if edge.from_person_id != id && edge.to_person_id != id {
        laravel::abort!(404);
    }
    edge.delete().await?;
    Ok(Redirect::back().with("status", "Relationship removed."))
}

#[laravel::query]
pub struct SearchQuery {
    q: Option<String>,
}

/// `GET /people/search?q=`: a short list for pickers.
pub async fn search(Query(query): Query<SearchQuery>) -> laravel::Result<Response> {
    let q = query.q.unwrap_or_default();
    let found = if q.trim().is_empty() {
        Vec::new()
    } else {
        people::search(&q, 8).await?
    };
    Ok(Json(json!(
        found
            .iter()
            .map(|person| json!({ "id": person.id, "name": person.display_name, "organization": person.organization }))
            .collect::<Vec<_>>()
    ))
    .into_response())
}

/// `GET /settings/people`.
pub async fn settings() -> laravel::Result<Page> {
    Ok(inertia::render(
        "Settings/People",
        props! {
            groups => groups_json().await?,
            types => types_json().await?,
        },
    ))
}

#[derive(Debug, Deserialize)]
struct GroupInput {
    name: Option<String>,
}

/// `POST /settings/people/groups`.
pub async fn store_group(request: Request) -> laravel::Result<Redirect> {
    let body: GroupInput =
        serde_json::from_value(request.json().unwrap_or(Value::Null)).unwrap_or(GroupInput { name: None });
    let Some(name) = text(&body.name).filter(|name| name.chars().count() <= 60) else {
        return Err(InvalidInput::new()
            .with("name", "Name the group in 60 characters or fewer.")
            .into());
    };
    if PersonGroup::query()
        .filter(PersonGroup::name.eq(name.clone()))
        .first()
        .await?
        .is_some()
    {
        return Err(InvalidInput::new()
            .with("name", "There's a group with that name already.")
            .into());
    }
    let position = PersonGroup::query().count().await? as i32;
    create!(PersonGroup {
        name: name,
        position: position,
    })
    .await?;
    Ok(Redirect::back().with("status", "Group added."))
}

/// `DELETE /settings/people/groups/{id}`.
pub async fn destroy_group(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    PersonGroup::find(id).await?.or_abort(404)?.delete().await?;
    Ok(Redirect::back().with("status", "Group removed. The people in it stay."))
}

#[derive(Debug, Deserialize)]
struct TypeInput {
    label: Option<String>,
    inverse_label: Option<String>,
    #[serde(default)]
    symmetric: bool,
}

/// `POST /settings/people/types`.
pub async fn store_type(request: Request) -> laravel::Result<Redirect> {
    let body: TypeInput = serde_json::from_value(request.json().unwrap_or(Value::Null)).unwrap_or(TypeInput {
        label: None,
        inverse_label: None,
        symmetric: false,
    });
    let mut errors = InvalidInput::new();
    let label = text(&body.label).filter(|label| label.chars().count() <= 60);
    if label.is_none() {
        errors.add("label", "Name the relationship in 60 characters or fewer.");
    }
    let inverse = if body.symmetric {
        label.clone()
    } else {
        text(&body.inverse_label)
    };
    if inverse.as_deref().is_none_or(|inverse| inverse.chars().count() > 60) {
        errors.add("inverse_label", "Name the other side in 60 characters or fewer.");
    }
    let (Some(label), Some(inverse)) = (label, inverse) else {
        return Err(errors.into());
    };
    if !errors.is_empty() {
        return Err(errors.into());
    }
    let position = RelationshipType::query().count().await? as i32;
    create!(RelationshipType {
        label: label,
        inverse_label: inverse,
        is_symmetric: body.symmetric,
        position: position,
    })
    .await?;
    Ok(Redirect::back().with("status", "Relationship added."))
}

/// `DELETE /settings/people/types/{id}`.
pub async fn destroy_type(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    RelationshipType::find(id).await?.or_abort(404)?.delete().await?;
    Ok(Redirect::back().with("status", "Relationship removed, with every link of that kind."))
}
