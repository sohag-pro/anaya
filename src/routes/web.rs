use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::prelude::*;

use crate::http::handlers::{auth, home, settings};
use crate::http::middleware::ensure_two_factor;

pub fn routes(route: &mut Router) {
    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", auth::session::create);
        route.post("/login", auth::session::store);
        route.get("/login/two-factor", auth::two_factor::create);
        route.post("/login/two-factor", auth::two_factor::store);
    });

    route
        .middleware(Authenticate)
        .middleware(ensure_two_factor)
        .group(|route| {
            route.get("/", home::show);
            route.get("/settings/security", settings::security::show);
            route.post("/logout", auth::session::destroy);
        });

    route.fallback(async || laravel::abort(404));
}
