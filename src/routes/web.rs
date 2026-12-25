use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::prelude::*;

use crate::http::handlers::{
    auth, backups, car, deadlines, home, internet, more, power, privacy, push, server, services, settings, tasks,
};
use crate::http::middleware::ensure_two_factor;

pub fn routes(route: &mut Router) {
    route.get("/privacy", privacy::show);

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", auth::session::create);
        route.post("/login", auth::session::store);
        route.get("/login/two-factor", auth::two_factor::create);
        route.post("/login/two-factor", auth::two_factor::store);
        route.post("/login/passkey/options", auth::passkey::options);
        route.post("/login/passkey", auth::passkey::store);
    });

    route
        .middleware(Authenticate)
        .middleware(ensure_two_factor)
        .group(|route| {
            route.get("/", home::show);
            route.get("/more", more::show);
            route.get("/tasks", tasks::index);
            route.post("/tasks", tasks::store);
            route.put("/tasks/{id}", tasks::update);
            route.delete("/tasks/{id}", tasks::destroy);
            route.post("/tasks/{id}/snooze/{preset}", tasks::snooze);
            route.post("/tasks/{id}/{action}", tasks::act);
            route.post("/deadlines/{id}/{choice}", deadlines::choose);
            route.get("/internet", internet::index);
            route.post("/internet/sweep", internet::sweep);
            route.post("/internet/speedtest", internet::speedtest);
            route.post("/internet/devices/{id}/rename", internet::rename);
            route.post("/internet/devices/{id}/limit", internet::limit);
            route.post("/internet/devices/{id}/{action}", internet::act);
            route.get("/backups", backups::index);
            route.post("/backups/run", backups::run_now);
            route.post("/backups/restore", backups::restore);
            route.get("/backups/download", backups::download);
            route.get("/backups/drive/connect", backups::connect);
            route.get("/backups/drive/callback", backups::callback);
            route.post("/backups/drive/unlink", backups::unlink);
            route.get("/car", car::index);
            route.post("/car/sync", car::sync);
            route.get("/car/{id}", car::show);
            route.post("/car/{id}/active", car::toggle_active);
            route.post("/car/{id}/documents", car::store_document);
            route.put("/car/{id}/documents/{document}", car::update_document);
            route.delete("/car/{id}/documents/{document}", car::destroy_document);
            route.post("/car/{id}/services", car::store_service);
            route.delete("/car/{id}/services/{service}", car::destroy_service);
            route.get("/power", power::show);
            route.get("/server", server::show);
            route.post("/server/refresh", server::refresh);
            route.get("/services", services::index);
            route.get("/settings", settings::index::show);
            route.get("/settings/appearance", settings::appearance::show);
            route.get("/settings/general", settings::general::show);
            route.get("/settings/notifications", settings::notifications::show);
            route.get("/settings/deadlines", deadlines::show);
            route.post("/settings/deadlines/feeds", deadlines::store);
            route.post("/settings/deadlines/feeds/{id}/sync", deadlines::sync);
            route.delete("/settings/deadlines/feeds/{id}", deadlines::destroy);
            route.post("/settings/notifications/test", push::test);
            route.delete("/settings/notifications/browsers/{id}", push::destroy);
            route.post("/push/subscriptions", push::subscribe);
            route.delete("/push/subscriptions", push::unsubscribe);
            route.get("/settings/security", settings::security::show);
            route.put("/settings/{section}", settings::sections::update);
            route.post(
                "/settings/security/confirm-password",
                settings::security::confirm_password,
            );
            route.post("/settings/security/totp", settings::security::start_totp);
            route.post("/settings/security/totp/confirm", settings::security::confirm_totp);
            route.delete("/settings/security/totp/pending", settings::security::cancel_totp);
            route.delete("/settings/security/totp", settings::security::disable_totp);
            route.delete(
                "/settings/security/trusted-browsers/{id}",
                settings::devices::forget_browser,
            );
            route.post("/settings/security/sign-out-others", settings::devices::sign_out_others);
            route.post("/settings/security/passkeys/options", settings::passkeys::options);
            route.post("/settings/security/passkeys", settings::passkeys::store);
            route.delete("/settings/security/passkeys/{id}", settings::passkeys::destroy);
            route.post("/logout", auth::session::destroy);
        });

    route.fallback(async || laravel::abort(404));
}
