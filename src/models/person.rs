use laravel::model::model;
use laravel::time::Timestamp;

#[model]
pub struct Person {
    pub id: u64,
    pub display_name: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub nickname: Option<String>,
    pub organization: Option<String>,
    pub job_title: Option<String>,
    pub bio: Option<String>,
    pub relationship_type_id: Option<u64>,
    pub contact_every_days: Option<i32>,
    pub cadence_set_at: Option<Timestamp>,
    pub last_contact_at: Option<Timestamp>,
    pub vip: bool,
    pub search_blob: String,
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct PersonChannel {
    pub id: u64,
    pub person_id: u64,
    pub kind: String,
    pub label: Option<String>,
    pub value: String,
    pub is_primary: bool,
    pub position: i32,
}

#[model]
pub struct PersonAddress {
    pub id: u64,
    pub person_id: u64,
    pub label: Option<String>,
    pub line1: Option<String>,
    pub line2: Option<String>,
    pub city: Option<String>,
    pub region: Option<String>,
    pub postal_code: Option<String>,
    pub country_code: Option<String>,
    pub position: i32,
}

#[model]
pub struct PersonDate {
    pub id: u64,
    pub person_id: u64,
    pub kind: String,
    pub title: Option<String>,
    pub month: i16,
    pub day: i16,
    pub year: Option<i32>,
    pub remind: bool,
    pub lead_days: i32,
}

#[model]
pub struct PersonField {
    pub id: u64,
    pub person_id: u64,
    pub label: String,
    pub value: String,
    pub position: i32,
}

#[model(table = "person_groups")]
pub struct PersonGroup {
    pub id: u64,
    pub name: String,
    pub position: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct RelationshipType {
    pub id: u64,
    pub label: String,
    pub inverse_label: String,
    pub is_symmetric: bool,
    pub position: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Relationship {
    pub id: u64,
    pub from_person_id: u64,
    pub to_person_id: u64,
    pub relationship_type_id: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ContactEvent {
    pub id: u64,
    pub person_id: u64,
    pub kind: String,
    pub occurred_at: Timestamp,
    pub summary: Option<String>,
    pub task_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct PeopleReminder {
    pub id: u64,
    pub person_id: u64,
    pub key: String,
    pub kind: String,
    pub task_id: Option<u64>,
    pub superseded_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
