//! Sample Car data for development and screenshots: `anaya db:seed car`. One fictional car with a
//! day of banked fixes, a month of trips, two events, papers in each state and two services.

use laravel::db::{self, seeder};
use laravel::model::create;
use laravel::time::{Timestamp, ToSpan};

use crate::car::papers;
use crate::models::{Vehicle, VehicleDocument, VehicleService};

#[seeder]
pub async fn car() -> laravel::Result<()> {
    let vehicle = create!(Vehicle {
        device_id: "sample-1".to_owned(),
        name: "Blue hatchback".to_owned(),
        plate: Some("TEST-0001".to_owned()),
        model: Some("GT06".to_owned()),
        active: true,
        last_synced_at: Some(Timestamp::now()),
        last_fix_at: Some(Timestamp::now() - 2.minutes()),
    })
    .await?;
    let id = vehicle.id as i64;
    let now = Timestamp::now();

    // A day of fixes every three minutes around a fictional city centre, parked for the last hour.
    db::query!(
        "INSERT INTO vehicle_positions (vehicle_id, recorded_at, lat, lng, speed, course, ignition, odometer_km, battery, gsm, satellites)
         SELECT {id}, t,
           23.78 + 0.02 * sin(n / 40.0), 90.40 + 0.02 * cos(n / 40.0),
           CASE WHEN n % 120 BETWEEN 20 AND 60 THEN (20 + random() * 40)::int ELSE 0 END,
           (n * 7) % 360,
           n % 120 BETWEEN 15 AND 65,
           41200 + n * 0.12, 86, 4, 11
         FROM (
           SELECT t, row_number() OVER (ORDER BY t) AS n
           FROM generate_series({now}::timestamptz - interval '24 hours', {now}::timestamptz - interval '62 minutes', interval '3 minutes') AS t
         ) AS fixes
         ON CONFLICT (vehicle_id, recorded_at) DO NOTHING"
    )
    .insert()
    .await?;

    db::query!(
        "INSERT INTO vehicle_trips (vehicle_id, day, distance_km, top_speed, engine_hours, moving_seconds, idle_seconds, stop_seconds, source, created_at, updated_at)
         SELECT {id}, d::date,
           CASE WHEN extract(dow FROM d) IN (5) THEN 0 ELSE round((12 + random() * 50)::numeric, 1)::float8 END,
           (55 + random() * 35)::int, 1.4, (2400 + random() * 3000)::int, (600 + random() * 900)::int, 80000, 'report', now(), now()
         FROM generate_series(current_date - 30, current_date - 1, interval '1 day') AS d
         ON CONFLICT (vehicle_id, day) DO NOTHING"
    )
    .insert()
    .await?;

    let speeding = now - 5.hours();
    let left = now - 26.hours();
    db::query!(
        "INSERT INTO vehicle_events (vehicle_id, kind, occurred_at, speed, zone)
         VALUES ({id}, 'overspeed', {speeding}, 96, NULL), ({id}, 'geofence_out', {left}, 32, 'Home base')
         ON CONFLICT DO NOTHING"
    )
    .insert()
    .await?;

    let zone = crate::settings::timezone().await?;
    let today = papers::today(&zone);
    for (kind, label, days) in [
        ("insurance", "Insurance", 9),
        ("tax_token", "Tax token 2027", 140),
        ("fitness", "Fitness certificate", -4),
        ("device_sim", "Tracker SIM", 61),
    ] {
        create!(VehicleDocument {
            vehicle_id: vehicle.id,
            kind: kind.to_owned(),
            label: label.to_owned(),
            expires_on: today.checked_add(days.days()).unwrap_or(today),
            remind_days: papers::DEFAULT_REMIND.to_owned(),
            automatic: kind == "device_sim",
        })
        .await?;
    }
    for (kind, days_ago, odometer) in [("engine_oil", 150, 37_400.0), ("brake_service", 60, 40_100.0)] {
        let performed_on = today.checked_sub((days_ago as i64).days()).unwrap_or(today);
        let (next_due_on, next_due_km) = papers::next_due(kind, performed_on, Some(odometer));
        create!(VehicleService {
            vehicle_id: vehicle.id,
            kind: kind.to_owned(),
            performed_on: performed_on,
            odometer_km: Some(odometer),
            next_due_on: next_due_on,
            next_due_km: next_due_km,
        })
        .await?;
    }
    Ok(())
}
