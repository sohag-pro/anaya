use laravel::db::{self, Transaction};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("relationship_types", |table| {
            table.id();
            table.string("label").length(60);
            table.string("inverse_label").length(60);
            table.boolean("is_symmetric").default(false);
            table.integer("position").default(0);
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("people", |table| {
            table.id();
            table.string("display_name").length(160);
            table.string("first_name").length(80).nullable();
            table.string("last_name").length(80).nullable();
            table.string("nickname").length(80).nullable();
            table.string("organization").length(160).nullable();
            table.string("job_title").length(160).nullable();
            table.text("bio").nullable();
            // How this person relates to the owner, such as Friend or Manager.
            table.foreign_id("relationship_type_id").nullable().references("relationship_types").null_on_delete();
            table.integer("contact_every_days").nullable();
            table.timestamp("cadence_set_at").nullable();
            table.timestamp("last_contact_at").nullable();
            table.boolean("vip").default(false);
            // Lowercased, accent-folded names, organization and channel values, for search.
            table.text("search_blob");
            table.timestamp("deleted_at").nullable();
            table.timestamps();
            table.index(["display_name"]);
            table.index(["last_contact_at"]);
        })
        .await?;

    tx.schema()
        .create("person_channels", |table| {
            table.id();
            table.foreign_id("person_id").references("people").cascade_on_delete();
            table.string("kind").length(16);
            table.string("label").length(60).nullable();
            table.string("value").length(255);
            table.boolean("is_primary").default(false);
            table.integer("position").default(0);
        })
        .await?;

    tx.schema()
        .create("person_addresses", |table| {
            table.id();
            table.foreign_id("person_id").references("people").cascade_on_delete();
            table.string("label").length(60).nullable();
            table.string("line1").length(255).nullable();
            table.string("line2").length(255).nullable();
            table.string("city").length(120).nullable();
            table.string("region").length(120).nullable();
            table.string("postal_code").length(20).nullable();
            table.string("country_code").length(2).nullable();
            table.integer("position").default(0);
        })
        .await?;

    // Dates that repeat each year. The year is optional; with it the screen shows an age.
    tx.schema()
        .create("person_dates", |table| {
            table.id();
            table.foreign_id("person_id").references("people").cascade_on_delete();
            table.string("kind").length(16);
            table.string("title").length(120).nullable();
            table.small_integer("month");
            table.small_integer("day");
            table.integer("year").nullable();
            table.boolean("remind").default(true);
            table.integer("lead_days").default(7);
        })
        .await?;

    tx.schema()
        .create("person_fields", |table| {
            table.id();
            table.foreign_id("person_id").references("people").cascade_on_delete();
            table.string("label").length(80);
            table.text("value");
            table.integer("position").default(0);
        })
        .await?;

    tx.schema()
        .create("person_groups", |table| {
            table.id();
            table.string("name").length(60).unique();
            table.integer("position").default(0);
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("group_person", |table| {
            table.foreign_id("group_id").references("person_groups").cascade_on_delete();
            table.foreign_id("person_id").references("people").cascade_on_delete();
            table.primary(["group_id", "person_id"]);
        })
        .await?;

    // One row per edge; the reverse reads through the type's inverse label. Symmetric edges keep
    // the lower person id first so each pair is stored once.
    tx.schema()
        .create("relationships", |table| {
            table.id();
            table.foreign_id("from_person_id").references("people").cascade_on_delete();
            table.foreign_id("to_person_id").references("people").cascade_on_delete();
            table.foreign_id("relationship_type_id").references("relationship_types").cascade_on_delete();
            table.timestamps();
            table.unique(["from_person_id", "to_person_id", "relationship_type_id"]);
        })
        .await?;

    tx.schema()
        .create("contact_events", |table| {
            table.id();
            table.foreign_id("person_id").references("people").cascade_on_delete();
            // manual, task or assistant.
            table.string("kind").length(16);
            table.timestamp("occurred_at");
            table.string("summary").length(500).nullable();
            table.foreign_id("task_id").nullable().references("tasks").null_on_delete();
            table.timestamps();
            table.index(["person_id", "occurred_at"]);
        })
        .await?;

    // The tasks People opened, by occurrence, so a closed reminder is never opened again.
    tx.schema()
        .create("people_reminders", |table| {
            table.id();
            table.foreign_id("person_id").references("people").cascade_on_delete();
            table.string("key").length(80).unique();
            table.string("kind").length(10);
            table.foreign_id("task_id").nullable().references("tasks").null_on_delete();
            table.timestamp("superseded_at").nullable();
            table.timestamps();
        })
        .await?;

    let now = laravel::now();
    for (position, (label, inverse, symmetric)) in [
        ("Friend", "Friend", true),
        ("Spouse", "Spouse", true),
        ("Sibling", "Sibling", true),
        ("Teammate", "Teammate", true),
        ("Parent", "Child", false),
        ("Manager", "Report", false),
        ("Mentor", "Mentee", false),
        ("Client", "Vendor", false),
    ]
    .into_iter()
    .enumerate()
    {
        let position = position as i64;
        db::query!(
            "INSERT INTO relationship_types (label, inverse_label, is_symmetric, position, created_at, updated_at)
             VALUES ({label}, {inverse}, {symmetric}, {position}, {now}, {now})"
        )
        .insert()
        .await?;
    }
    Ok(())
}
