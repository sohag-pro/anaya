//! The Car screens: every car on a map, one car's live state, papers, maintenance and trips.

use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::{InvalidInput, ValidRequest};
use serde_json::{Value, json};

use crate::car::{self, papers, stats, tracker::Fix};
use crate::models::{Vehicle, VehicleDocument, VehicleService};

fn settings_json(values: serde_json::Map<String, Value>) -> Value {
    Value::Object(values)
}

async fn fixes() -> Vec<Fix> {
    if !car::config().configured() {
        return Vec::new();
    }
    car::tracker().devices_cached().await.iter().map(Fix::parse).collect()
}

fn kinds(list: &[(&str, &str)]) -> Vec<Value> {
    list.iter()
        .filter(|(value, _)| *value != "device_sim")
        .map(|(value, label)| json!({ "value": value, "label": label }))
        .collect()
}

fn service_kinds() -> Vec<Value> {
    papers::SERVICE_KINDS
        .iter()
        .map(|(value, label, interval)| {
            json!({
                "value": value,
                "label": label,
                "everyKm": interval.map(|(km, _)| km),
                "everyDays": interval.map(|(_, days)| days),
            })
        })
        .collect()
}

/// `GET /car`. With one car, go straight to it.
pub async fn index() -> laravel::Result<Response> {
    let vehicles = Vehicle::query().get().await?;
    if let [only] = vehicles.as_slice() {
        return Ok(Redirect::to(format!("/car/{}", only.id)).into_response());
    }
    let fixes = fixes().await;
    Ok(inertia::render(
        "Car/Index",
        props! {
            configured => car::config().configured(),
            monitoring => car::monitoring().await?,
            settings => settings_json(crate::settings::section("car").await?),
            vehicles => stats::fleet(&fixes).await?,
        },
    )
    .into_response())
}

async fn vehicle(id: u64) -> laravel::Result<Vehicle> {
    Vehicle::find(id).await?.or_abort(404)
}

/// `GET /car/{id}`.
pub async fn show(Params(id): Params<u64>) -> laravel::Result<Page> {
    let found = vehicle(id).await?;
    let fixes = fixes().await;
    let others = Vehicle::query()
        .order_by(Vehicle::name)
        .get()
        .await?
        .iter()
        .map(|other| json!({ "id": other.id, "name": other.name }))
        .collect::<Vec<_>>();
    Ok(inertia::render(
        "Car/Show",
        props! {
            configured => car::config().configured(),
            monitoring => car::monitoring().await?,
            settings => settings_json(crate::settings::section("car").await?),
            vehicles => others,
            detail => stats::detail(&found, &fixes).await?,
            documentKinds => kinds(papers::DOCUMENT_KINDS),
            serviceKinds => service_kinds(),
        },
    ))
}

/// `POST /car/sync`: read the tracker's roster now.
pub async fn sync() -> laravel::Result<Redirect> {
    if !car::config().configured() {
        return Ok(Redirect::back().with("error", car::NOT_CONFIGURED));
    }
    Ok(match car::sync().await? {
        Ok(0) => Redirect::back().with("status", "The tracker has no devices yet."),
        Ok(1) => Redirect::back().with("status", "Synced 1 car from the tracker."),
        Ok(count) => Redirect::back().with("status", format!("Synced {count} cars from the tracker.")),
        Err(error) => Redirect::back().with("error", error.to_string()),
    })
}

/// `POST /car/{id}/active`: hide a car from the poll and the alerts, or bring it back.
pub async fn toggle_active(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let mut found = vehicle(id).await?;
    let active = !found.active;
    update!(found { active: active }).await?;
    Ok(Redirect::back().with(
        "status",
        if active {
            "Tracking this car again."
        } else {
            "This car is paused. It stays on the list without alerts."
        },
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct DocumentForm {
    #[validate(required.message("Choose what kind of paper this is."))]
    kind: String,
    #[validate(required.message("Give it a name."), max_length(120))]
    label: String,
    issued_on: Option<Date>,
    #[validate(required.message("Choose when it expires."))]
    expires_on: Date,
    #[validate(max_length(60))]
    remind_days: Option<String>,
}

impl DocumentForm {
    fn check(&self) -> laravel::Result<()> {
        let mut errors = InvalidInput::new();
        if papers::document_kind(&self.kind).is_none() || self.kind == "device_sim" {
            errors.add("kind", "Choose one of the kinds.");
        }
        if self.issued_on.is_some_and(|issued| issued > self.expires_on) {
            errors.add("issued_on", "It can't be issued after it expires.");
        }
        if errors.is_empty() { Ok(()) } else { Err(errors.into()) }
    }

    fn remind(&self) -> String {
        papers::remind_text(&papers::parse_remind(self.remind_days.as_deref().unwrap_or_default()))
    }
}

/// `POST /car/{id}/documents`.
pub async fn store_document(Params(id): Params<u64>, form: ValidRequest<DocumentForm>) -> laravel::Result<Redirect> {
    let found = vehicle(id).await?;
    form.check()?;
    create!(VehicleDocument {
        vehicle_id: found.id,
        kind: form.kind.clone(),
        label: form.label.trim().to_owned(),
        issued_on: form.issued_on,
        expires_on: form.expires_on,
        remind_days: form.remind(),
        automatic: false,
    })
    .await?;
    Ok(Redirect::back().with("status", "Paper added."))
}

async fn document(vehicle_id: u64, id: u64) -> laravel::Result<VehicleDocument> {
    VehicleDocument::query()
        .filter(VehicleDocument::id.eq(id))
        .filter(VehicleDocument::vehicle_id.eq(vehicle_id))
        .first()
        .await?
        .or_abort(404)
}

/// `PUT /car/{id}/documents/{document}`. The tracker SIM keeps its kind and expiry.
pub async fn update_document(
    Params((id, document_id)): Params<(u64, u64)>,
    form: ValidRequest<DocumentForm>,
) -> laravel::Result<Redirect> {
    let mut found = document(id, document_id).await?;
    if !found.automatic {
        form.check()?;
    }
    let expiry_changed = found.expires_on != form.expires_on;
    let (kind, expires_on) = if found.automatic {
        (found.kind.clone(), found.expires_on)
    } else {
        (form.kind.clone(), form.expires_on)
    };
    let last_alerted_at = if expiry_changed && !found.automatic {
        None
    } else {
        found.last_alerted_at
    };
    update!(found {
        kind: kind,
        label: form.label.trim().to_owned(),
        issued_on: form.issued_on,
        expires_on: expires_on,
        remind_days: form.remind(),
        last_alerted_at: last_alerted_at,
    })
    .await?;
    Ok(Redirect::back().with("status", "Paper saved."))
}

/// `DELETE /car/{id}/documents/{document}`.
pub async fn destroy_document(Params((id, document_id)): Params<(u64, u64)>) -> laravel::Result<Redirect> {
    let found = document(id, document_id).await?;
    if found.automatic {
        return Ok(Redirect::back().with("error", "The tracker SIM comes from the tracker and can't be removed."));
    }
    found.delete().await?;
    Ok(Redirect::back().with("status", "Paper removed."))
}

#[laravel::input]
#[validate(authenticated)]
pub struct ServiceForm {
    #[validate(required.message("Choose what was done."))]
    kind: String,
    #[validate(required.message("Choose when it was done."))]
    performed_on: Date,
    odometer_km: Option<f64>,
    #[validate(max_length(2000))]
    notes: Option<String>,
}

/// `POST /car/{id}/services`. The next due date and distance follow from the kind.
pub async fn store_service(Params(id): Params<u64>, form: ValidRequest<ServiceForm>) -> laravel::Result<Redirect> {
    let found = vehicle(id).await?;
    let mut errors = InvalidInput::new();
    if papers::service_kind(&form.kind).is_none() {
        errors.add("kind", "Choose one of the kinds.");
    }
    if form.odometer_km.is_some_and(|km| !(0.0..=5_000_000.0).contains(&km)) {
        errors.add("odometer_km", "Enter the odometer in kilometres.");
    }
    let zone = crate::settings::timezone().await?;
    if form.performed_on > papers::today(&zone) {
        errors.add("performed_on", "Choose a day that has already happened.");
    }
    if !errors.is_empty() {
        return Err(errors.into());
    }
    let (next_due_on, next_due_km) = papers::next_due(&form.kind, form.performed_on, form.odometer_km);
    let notes = form
        .notes
        .as_deref()
        .map(str::trim)
        .filter(|notes| !notes.is_empty())
        .map(str::to_owned);
    create!(VehicleService {
        vehicle_id: found.id,
        kind: form.kind.clone(),
        performed_on: form.performed_on,
        odometer_km: form.odometer_km,
        next_due_on: next_due_on,
        next_due_km: next_due_km,
        notes: notes,
    })
    .await?;
    Ok(Redirect::back().with("status", "Service logged."))
}

/// `DELETE /car/{id}/services/{service}`.
pub async fn destroy_service(Params((id, service_id)): Params<(u64, u64)>) -> laravel::Result<Redirect> {
    let found = VehicleService::query()
        .filter(VehicleService::id.eq(service_id))
        .filter(VehicleService::vehicle_id.eq(id))
        .first()
        .await?
        .or_abort(404)?;
    found.delete().await?;
    Ok(Redirect::back().with("status", "Service removed."))
}
