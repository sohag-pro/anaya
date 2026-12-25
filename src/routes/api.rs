use laravel::http::middleware::Throttle;
use laravel::prelude::*;
use serde_json::json;

use crate::http::handlers::{power, sms, whatsapp};

pub fn routes(route: &mut Router) {
    route.get("/version", async || Json(json!({ "laravel": laravel::VERSION })));
    route
        .post("/power/ingest", power::ingest)
        .middleware(Throttle::per_minute(240));
    route
        .post("/sms/ingest", sms::ingest)
        .middleware(Throttle::per_minute(240));
    route
        .get("/whatsapp/webhook", whatsapp::verify)
        .middleware(Throttle::per_minute(30));
    route
        .post("/whatsapp/webhook", whatsapp::receive)
        .middleware(Throttle::per_minute(120));
}
