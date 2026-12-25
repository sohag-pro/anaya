mod support;

use app::models::{ContactEvent, Person, PersonDate, RelationshipType, Task, TaskStatus};
use app::people::{self, reminders};
use app::tasks::{self, Action};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::json;
use support::*;

async fn sam() -> laravel::Result<Person> {
    let mut person = create!(Person {
        display_name: "Sam Rivera".to_owned(),
        organization: Some("Example Co".to_owned()),
        vip: false,
        search_blob: String::new(),
    })
    .await?;
    people::refresh_search(&mut person).await?;
    Ok(person)
}

#[laravel::test]
async fn the_editor_saves_a_person_with_everything(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let friend = RelationshipType::query().first().await?.unwrap();
    let response = app
        .post("/people")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({
            "display_name": "  Ana Lima ",
            "organization": "Example Co",
            "relationship_type_id": friend.id,
            "contact_every_days": 30,
            "channels": [
                {"kind": "email", "value": "ana@example.com"},
                {"kind": "whatsapp", "value": "+1 555 0100", "is_primary": true},
                {"kind": "phone", "value": "  "}
            ],
            "dates": [{"kind": "birthday", "month": 2, "day": 29, "year": 1992}],
            "fields": [{"label": "Coffee", "value": "Flat white"}]
        }))
        .await;
    let ana = Person::query().first().await?.expect("the person is saved");
    response.assert_redirect_to(format!("/people/{}", ana.id));
    assert_eq!(ana.display_name, "Ana Lima");
    assert!(ana.search_blob.contains("ana@example.com"));
    assert!(ana.cadence_set_at.is_some());

    app.get(format!("/people/{}", ana.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("People/Show")
        .equals("person.displayName", "Ana Lima")
        .equals("relationship", "Friend")
        .equals("cadence.state", "on_track")
        .has_count("details.channels", 2)
        .equals("details.channels.1.href", "https://wa.me/15550100")
        .equals("details.channels.1.isPrimary", true)
        .has_count("details.dates", 1);
    Ok(())
}

#[laravel::test]
async fn the_editor_explains_what_is_wrong(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    app.post("/people")
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({
            "display_name": "",
            "dates": [
                {"kind": "birthday", "month": 2, "day": 30},
                {"kind": "custom", "month": 1, "day": 1}
            ],
            "channels": [{"kind": "pager", "value": "123"}]
        }))
        .await
        .assert_invalid(&["display_name", "dates.0.day", "dates.1.title", "channels.0.kind"]);
    assert_eq!(Person::query().count().await?, 0);
    Ok(())
}

#[laravel::test]
async fn search_folds_accents_and_forgives_typos(_app: Application) -> laravel::Result<()> {
    sam().await?;
    let mut jose = create!(Person {
        display_name: "José Núñez".to_owned(),
        vip: false,
        search_blob: String::new(),
    })
    .await?;
    people::refresh_search(&mut jose).await?;
    let names = |found: Vec<Person>| found.into_iter().map(|person| person.display_name).collect::<Vec<_>>();
    assert_eq!(names(people::search("jose", 10).await?), vec!["José Núñez"]);
    assert_eq!(names(people::search("example", 10).await?), vec!["Sam Rivera"]);
    assert_eq!(names(people::search("rivere", 10).await?), vec!["Sam Rivera"]);
    Ok(())
}

#[laravel::test]
async fn a_birthday_opens_one_task_and_an_edit_does_not_duplicate_it(_app: Application) -> laravel::Result<()> {
    let owner = enrolled_operator().await?;
    let person = sam().await?;
    let zone = app::settings::timezone().await?;
    let soon = people::today(&zone).checked_add(3.days()).unwrap();
    create!(PersonDate {
        person_id: person.id,
        kind: "birthday".to_owned(),
        month: soon.month() as i16,
        day: soon.day() as i16,
        year: Some(1990),
        remind: true,
        lead_days: 7,
    })
    .await?;
    assert_eq!(reminders::tick().await?, 1);
    assert_eq!(reminders::tick().await?, 0);
    let tasks = Task::query().filter(Task::user_id.eq(owner.id)).get().await?;
    assert_eq!(tasks.len(), 1);
    assert!(tasks[0].title.starts_with("Sam Rivera's birthday · turns"));

    // Closed by the owner: never opened again for this year.
    let mut task = tasks[0].clone();
    tasks::apply(&mut task, Action::Discard).await?;
    assert_eq!(reminders::tick().await?, 0);
    Ok(())
}

#[laravel::test]
async fn an_overdue_person_gets_a_check_in_and_doing_it_logs_contact(_app: Application) -> laravel::Result<()> {
    let _owner = enrolled_operator().await?;
    let mut person = sam().await?;
    let long_ago = Timestamp::now() - (40 * 24).hours();
    update!(person {
        contact_every_days: Some(30),
        cadence_set_at: Some(long_ago),
    })
    .await?;
    assert_eq!(people::badge().await?, 1);
    assert_eq!(reminders::tick().await?, 1);
    let mut task = Task::query().first().await?.unwrap();
    assert_eq!(task.title, "Check in with Sam Rivera");

    tasks::apply(&mut task, Action::Done).await?;
    assert_eq!(ContactEvent::query().count().await?, 1);
    let person = Person::find(person.id).await?.unwrap();
    assert!(person.last_contact_at.is_some());
    assert_eq!(people::badge().await?, 0);

    // Reopening takes the contact back.
    tasks::apply(&mut task, Action::Reopen).await?;
    assert_eq!(ContactEvent::query().count().await?, 0);
    Ok(())
}

#[laravel::test]
async fn logging_contact_closes_the_open_check_in(_app: Application) -> laravel::Result<()> {
    let _owner = enrolled_operator().await?;
    let mut person = sam().await?;
    update!(person {
        contact_every_days: Some(7),
        cadence_set_at: Some(Timestamp::now() - (10 * 24).hours()),
    })
    .await?;
    reminders::tick().await?;
    people::log_contact(&mut person, "manual", Timestamp::now(), Some("Coffee".into()), None).await?;
    let task = Task::query().first().await?.unwrap();
    assert_eq!(task.status, TaskStatus::Done);
    // Only the manual entry: closing the task did not log a second one.
    assert_eq!(ContactEvent::query().count().await?, 1);
    Ok(())
}

#[laravel::test]
async fn the_trash_discards_reminders_and_restores(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let mut person = sam().await?;
    update!(person {
        contact_every_days: Some(7),
        cadence_set_at: Some(Timestamp::now() - (10 * 24).hours()),
    })
    .await?;
    reminders::tick().await?;
    app.delete(format!("/people/{}", person.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect_to("/people");
    assert_eq!(Task::query().first().await?.unwrap().status, TaskStatus::Discarded);
    assert_eq!(people::badge().await?, 0);

    app.post(format!("/people/{}/restore", person.id))
        .acting_as(&user)
        .with_session(passed_session())
        .header("referer", "/people/trash")
        .await
        .assert_redirect_to("/people/trash");
    // Superseded by People itself, so the check-in may open again.
    assert_eq!(
        Task::query().filter(Task::status.eq(TaskStatus::Todo)).count().await?,
        1
    );
    Ok(())
}

#[laravel::test]
async fn relationships_read_from_both_sides(_app: Application) -> laravel::Result<()> {
    let sam = sam().await?;
    let ana = create!(Person {
        display_name: "Ana Lima".to_owned(),
        vip: false,
        search_blob: String::new(),
    })
    .await?;
    let parent = RelationshipType::query()
        .filter(RelationshipType::label.eq("Parent"))
        .first()
        .await?
        .unwrap();
    // Ana is Sam's parent.
    assert!(people::link(sam.id, ana.id, &parent).await?);
    assert!(!people::link(sam.id, ana.id, &parent).await?);
    assert!(!people::link(sam.id, sam.id, &parent).await?);
    let from_sam = people::edges(sam.id).await?;
    assert_eq!((from_sam[0].other, from_sam[0].label.as_str()), (ana.id, "Parent"));
    let from_ana = people::edges(ana.id).await?;
    assert_eq!((from_ana[0].other, from_ana[0].label.as_str()), (sam.id, "Child"));
    Ok(())
}
