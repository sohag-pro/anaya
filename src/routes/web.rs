use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::http::middleware::LimitUploads;
use laravel::prelude::*;

use crate::http::handlers::{
    assistant, auth, backups, calendar, campaigns, car, claude, deadlines, github, home, inbox, internet, mail, money,
    more, notes, ops, people, power, privacy, prompts, push, repositories, reviews, runner, search, security, server,
    services, settings, sms, tasks, whatsapp,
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
            route.get("/search", search::index);
            route.get("/more", more::show);
            route.get("/tasks", tasks::index);
            route.post("/tasks", tasks::store);
            route.post("/tasks/extract", tasks::extract);
            route.post("/tasks/{id}/clarify", tasks::clarify);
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
            route.get("/calendar", calendar::index);
            route.get("/car", car::index);
            route.post("/car/sync", car::sync);
            route.get("/car/{id}", car::show);
            route.post("/car/{id}/active", car::toggle_active);
            route.post("/car/{id}/documents", car::store_document);
            route.put("/car/{id}/documents/{document}", car::update_document);
            route.delete("/car/{id}/documents/{document}", car::destroy_document);
            route.post("/car/{id}/services", car::store_service);
            route.delete("/car/{id}/services/{service}", car::destroy_service);
            route.get("/money", money::index);
            route.post("/money", money::store);
            route.get("/money/export.csv", money::export);
            route.post("/money/log-ready", money::log_ready);
            route.put("/money/{id}", money::update);
            route.post("/money/{id}/log", money::log);
            route.post("/money/{id}/discard", money::discard);
            route.post("/money/{id}/restore", money::restore);
            route.post("/money/{id}/merge", money::merge);
            route.post("/money/{id}/separate", money::separate);
            route.get("/mail", mail::index);
            route.post("/mail/accounts", mail::store_account);
            route.post("/mail/accounts/{id}/enabled", mail::toggle_account);
            route.delete("/mail/accounts/{id}", mail::destroy_account);
            route.post("/mail/rules", mail::store_rule);
            route.delete("/mail/rules/{id}", mail::destroy_rule);
            route.post("/mail/{id}/{action}", mail::act);
            route.get("/settings/mail", mail::settings);
            route.get("/notes", notes::index);
            route
                .post("/notes", notes::store)
                .middleware(LimitUploads::megabytes(400));
            route.get("/notes/trash", notes::trash);
            route.get("/notes/packets/{id}", notes::show_packet);
            route.post("/notes/packets/{id}/reindex", notes::reindex_packet);
            route
                .post("/notes/packets/{id}/add", notes::add_packet)
                .middleware(LimitUploads::megabytes(400));
            route.delete("/notes/packets/{id}", notes::destroy_packet);
            route.post("/notes/packets/{id}/restore", notes::restore_packet);
            route.get("/notes/{id}", notes::show);
            route.get("/notes/{id}/file", notes::file);
            route.post("/notes/{id}/reindex", notes::reindex);
            route.post("/notes/{id}/tasks", notes::find_tasks);
            route.put("/notes/{id}/mine", notes::save_mine);
            route.put("/notes/{id}/text", notes::save_text);
            route
                .post("/notes/{id}/add", notes::add)
                .middleware(LimitUploads::megabytes(400));
            route.delete("/notes/{id}", notes::destroy);
            route.post("/notes/{id}/restore", notes::restore);
            route.get("/people", people::index);
            route.post("/people", people::store);
            route.get("/people/new", people::create_form);
            route.get("/people/trash", people::trash);
            route.get("/people/search", people::search);
            route.get("/people/{id}", people::show);
            route.get("/people/{id}/edit", people::edit);
            route.put("/people/{id}", people::update);
            route.delete("/people/{id}", people::destroy);
            route.post("/people/{id}/restore", people::restore);
            route.delete("/people/{id}/purge", people::purge);
            route.post("/people/{id}/vip", people::toggle_vip);
            route.post("/people/{id}/contact", people::log_contact);
            route.delete("/people/{id}/contact/{event}", people::unlog_contact);
            route.post("/people/{id}/relationships", people::link);
            route.delete("/people/{id}/relationships/{edge}", people::unlink);
            route.get("/settings/claude", claude::show);
            route.post("/settings/claude/probe", claude::probe);
            route.post("/settings/claude/billing/probe", claude::probe_api);
            route.post("/settings/claude/logins/{login}/recheck", claude::recheck);
            route.get("/settings/activity", ops::index);
            route.post("/settings/activity/failed/{id}/retry", ops::retry);
            route.delete("/settings/activity/failed/{id}", ops::forget);
            route.get("/settings/money", money::settings);
            route.post("/settings/money/categories", money::store_category);
            route.put("/settings/money/categories/{id}", money::update_category);
            route.post("/settings/money/categories/{id}/archive", money::archive_category);
            route.post("/settings/money/categories/{id}/move/{direction}", money::move_category);
            route.put("/settings/money/sources/{id}", money::update_source);
            route.put("/settings/money/rules/{id}", money::update_rule);
            route.delete("/settings/money/rules/{id}", money::destroy_rule);
            route.get("/settings/people", people::settings);
            route.post("/settings/people/groups", people::store_group);
            route.delete("/settings/people/groups/{id}", people::destroy_group);
            route.post("/settings/people/types", people::store_type);
            route.delete("/settings/people/types/{id}", people::destroy_type);
            route.get("/repositories", repositories::index);
            route.post("/repositories", repositories::store);
            route.post("/repositories/sync", repositories::sync);
            route.get("/repositories/{id}", repositories::show);
            route.put("/repositories/{id}", repositories::update);
            route.delete("/repositories/{id}", repositories::destroy);
            route.delete("/repositories/{id}/lessons/{lesson}", repositories::destroy_lesson);
            route.get("/security", security::index);
            route.get("/security/{id}", security::show);
            route.post("/security/{id}/scan", security::scan);
            route.post("/security/{id}/acknowledge", security::acknowledge_all);
            route.post("/security/alerts/{id}/acknowledge", security::acknowledge);
            route.post("/security/alerts/{id}/dismiss", security::dismiss);
            route.post("/security/alerts/{id}/restore", security::restore);
            route.get("/settings/vulnerabilities", security::settings);
            route.post("/settings/vulnerabilities/scan", security::scan_all);
            route.get("/campaigns", campaigns::index);
            route.post("/campaigns", campaigns::store);
            route.get("/campaigns/{id}", campaigns::show);
            route.post("/campaigns/{id}/chat", campaigns::message);
            route.get("/campaigns/{id}/tasks/{number}", campaigns::task);
            route.post("/campaigns/{id}/{action}", campaigns::act);
            route.post("/campaign-cards/{id}", campaigns::answer);
            route.get("/settings/campaigns", campaigns::settings);
            route.post("/settings/campaigns/watch", campaigns::watch);
            route.get("/inbox", inbox::index);
            route.get("/reviews", reviews::index);
            route.post("/reviews", reviews::store);
            route.get("/reviews/prompts", prompts::index);
            route.get("/reviews/prompts/{key}", prompts::show);
            route.put("/reviews/prompts/{key}", prompts::update);
            route.post("/reviews/prompts/{key}/versions", prompts::store_version);
            route.post("/reviews/prompts/{key}/versions/{id}/activate", prompts::activate);
            route.get("/reviews/{id}", reviews::show);
            route.post("/reviews/{id}/retry", reviews::retry);
            route.post("/reviews/{id}/runs/{run}/retry", reviews::retry_run);
            route.post("/reviews/{id}/findings/{finding}/flip", reviews::flip);
            route.post("/reviews/{id}/{action}", reviews::act);
            route.get("/settings/reviews", reviews::settings);
            route.post("/settings/reviews/check", reviews::check);
            route.post("/repositories/{id}/runner", runner::arm_repository);
            route.get("/settings/runner", runner::settings);
            route.post("/settings/runner/probe", runner::probe);
            route.post("/settings/runner/reap", runner::reap);
            route.post("/settings/runner/orphans/{container}", runner::remove_orphan);
            route.post("/runner/environments/{id}/arm", runner::arm);
            route.post("/runner/environments/{id}/stop", runner::stop);
            route.post("/runner/environments/{id}/restart", runner::restart);
            route.post("/runner/environments/{id}/destroy", runner::destroy);
            route.get("/settings/github", github::settings);
            route.post("/settings/github/check", github::check);
            route.get("/power", power::show);
            route.get("/server", server::show);
            route.post("/server/refresh", server::refresh);
            route.get("/services", services::index);
            route.get("/sms", sms::index);
            route.get("/settings/sms", sms::settings);
            route.get("/assistant", assistant::index);
            route.post("/assistant/messages", assistant::store);
            route.post("/assistant/messages/{id}/{action}", assistant::message_act);
            route.post("/assistant/sessions", assistant::create);
            route.put("/assistant/sessions/{id}", assistant::update);
            route.post("/assistant/sessions/{id}/{action}", assistant::session_act);
            route.get("/settings/assistant", assistant::settings);
            route.get("/whatsapp", whatsapp::index);
            route.get("/settings/whatsapp", whatsapp::settings);
            route.post("/settings/whatsapp/test", whatsapp::test);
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
