use laravel::http::middleware::Throttle;
use laravel::prelude::*;
use serde_json::json;

use crate::http::handlers::{power, sms};

pub fn routes(route: &mut Router) {
    route.get("/version", async || Json(json!({ "laravel": laravel::VERSION })));
    route
        .post("/power/ingest", power::ingest)
        .middleware(Throttle::per_minute(240));
    route
        .post("/sms/ingest", sms::ingest)
        .middleware(Throttle::per_minute(240));
}
