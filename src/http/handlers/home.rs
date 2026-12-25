//! The Overview: what needs the owner now, today's plan, the month's money and a glance at home.

use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

use crate::expenses::stats;
use crate::http::handlers::calendar;
use crate::models::{Task, TaskStatus, User};

/// The most items the Today list shows.
const TODAY_LIMIT: usize = 8;

/// One card in "Needs you".
/// `module` names the module registry entry whose icon and hue the card wears.
fn need(id: &str, module: &str, title: String, detail: &str, href: &str, action: &str) -> Value {
    json!({ "id": id, "module": module, "title": title, "detail": detail, "href": href, "action": action })
}

fn plural(count: u64, one: &str, many: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {many}")
    }
}

/// Everything that waits on the owner, most urgent first.
async fn needs(user: &User) -> laravel::Result<Vec<Value>> {
    let mut out = Vec::new();
    if crate::power::badge().await? > 0 {
        out.push(need(
            "power",
            "power",
            "The power is out".into(),
            "The grid sensor reports an open outage.",
            "/power",
            "See power",
        ));
    }
    let services = crate::uptime::attention().await? as u64;
    if services > 0 {
        out.push(need(
            "services",
            "services",
            format!("{} down or slow", plural(services, "service", "services")),
            "Uptime monitors report a problem.",
            "/services",
            "See services",
        ));
    }
    if crate::server::badge().await? > 0 {
        out.push(need(
            "server",
            "server",
            "The server needs a look".into(),
            "TrueNAS reports a serious alert or a sick pool.",
            "/server",
            "See server",
        ));
    }
    if crate::claude::login::any_down().await? {
        out.push(need(
            "claude-login",
            "settings",
            "Claude is signed out".into(),
            "Renew the login so Claude calls and the plan limits work again.",
            "/settings/claude",
            "Fix",
        ));
    }
    if let Some(window) = crate::claude::limits::locked().await?.first() {
        out.push(need(
            "claude-limits",
            "settings",
            format!("Claude's {} limit is used up", window.label.to_lowercase()),
            "Background Claude work waits until the window resets.",
            "/settings/claude",
            "See limits",
        ));
    }
    if crate::backups::badge().await? > 0 {
        out.push(need(
            "backups",
            "backups",
            "Backups need a look".into(),
            "The newest backup failed or the offsite copy is overdue.",
            "/backups",
            "See backups",
        ));
    }
    let (urgent, exploited) = crate::security::urgent().await?;
    if urgent > 0 {
        let title = if exploited > 0 {
            format!(
                "{} actively exploited",
                plural(exploited, "security alert is", "security alerts are")
            )
        } else {
            format!(
                "{} open",
                plural(
                    urgent,
                    "critical or high security alert",
                    "critical or high security alerts"
                )
            )
        };
        out.push(need(
            "security",
            "security",
            title,
            "Dependabot reports vulnerable dependencies in your repositories.",
            "/security",
            "See security",
        ));
    }
    let overdue = Task::query()
        .filter(Task::user_id.eq(user.id))
        .filter(Task::status.is_in(TaskStatus::ACTIVE))
        .filter(Task::due_at.lt(Timestamp::now()))
        .count()
        .await?;
    if overdue > 0 {
        out.push(need(
            "overdue",
            "tasks",
            format!("{} past due", plural(overdue, "task", "tasks")),
            "Finish, move or drop them.",
            "/tasks",
            "Open tasks",
        ));
    }
    let inbox = Task::query()
        .filter(Task::user_id.eq(user.id))
        .filter(Task::status.is_in(TaskStatus::INBOX))
        .count()
        .await?;
    if inbox > 0 {
        out.push(need(
            "inbox",
            "tasks",
            format!("{} to decide", plural(inbox, "suggested task", "suggested tasks")),
            "Keep or drop what Anaya found, or answer its question.",
            "/tasks",
            "Review",
        ));
    }
    let campaigns = crate::campaigns::badge().await?;
    if campaigns > 0 {
        out.push(need(
            "campaigns",
            "campaigns",
            format!("{} from your campaigns", plural(campaigns, "question", "questions")),
            "Answer the team, or approve a plan so the build starts.",
            "/inbox",
            "Open Inbox",
        ));
    }
    let reviews = crate::reviews::badge().await?;
    if reviews > 0 {
        out.push(need(
            "reviews",
            "reviews",
            format!("{} waiting for you", plural(reviews, "review", "reviews")),
            "Approve a review so Claude starts, or post one that is done.",
            "/reviews",
            "Open reviews",
        ));
    }
    let mail = crate::mail::badge().await?;
    if mail > 0 {
        out.push(need(
            "mail",
            "mail",
            format!("{} waiting", plural(mail, "urgent mail", "urgent mails")),
            "Mail Anaya judged worth reading now.",
            "/mail",
            "Read mail",
        ));
    }
    let pending = crate::expenses::badge().await?;
    if pending > 0 {
        out.push(need(
            "money",
            "money",
            format!("{} to review", plural(pending, "expense", "expenses")),
            "Read from bank messages and waiting to be logged.",
            "/money",
            "Review",
        ));
    }
    let car = crate::car::badge().await?;
    if car > 0 {
        out.push(need(
            "car",
            "car",
            format!(
                "{} due for the car",
                plural(car, "paper or service", "papers or services")
            ),
            "Renew or book before the date passes.",
            "/car",
            "See car",
        ));
    }
    let devices = crate::internet::badge().await?;
    if devices > 0 {
        out.push(need(
            "internet",
            "internet",
            format!("{} on the network", plural(devices, "new device", "new devices")),
            "Allow or block what joined.",
            "/internet",
            "Decide",
        ));
    }
    let people = crate::people::badge().await?;
    if people > 0 {
        out.push(need(
            "people",
            "people",
            format!("{} to get in touch with", plural(people, "person", "people")),
            "They are past the cadence you set.",
            "/people",
            "See people",
        ));
    }
    let notes = crate::notes::badge().await?;
    if notes > 0 {
        out.push(need(
            "notes",
            "notes",
            format!("{} failed to read", plural(notes, "note", "notes")),
            "Try them again or remove them.",
            "/notes",
            "See notes",
        ));
    }
    let failed = db::table("failed_jobs").count().await?;
    if failed > 0 {
        out.push(need(
            "activity",
            "settings",
            format!("{} failed in the background", plural(failed, "job", "jobs")),
            "Run them again or clear them.",
            "/settings/activity",
            "See activity",
        ));
    }
    Ok(out)
}

/// One home system: its state word and a line of detail.
fn glance(id: &str, state: &str, value: &str, detail: String) -> Value {
    json!({ "id": id, "state": state, "value": value, "detail": detail })
}

/// The Home section: one tile per home system, or "Not set up".
async fn home() -> laravel::Result<Vec<Value>> {
    let off = |id: &str| glance(id, "off", "Not set up", String::new());
    let mut out = Vec::new();
    out.push(if crate::power::config().configured() {
        if crate::power::badge().await? > 0 {
            glance("power", "critical", "Out", "Grid outage open".into())
        } else {
            glance("power", "ok", "On", "Grid power steady".into())
        }
    } else {
        off("power")
    });
    let devices = crate::internet::badge().await?;
    out.push(if crate::internet::config().configured() || devices > 0 {
        if devices > 0 {
            glance(
                "internet",
                "warning",
                "Online",
                plural(devices, "new device", "new devices"),
            )
        } else {
            glance("internet", "ok", "Online", "No new devices".into())
        }
    } else {
        off("internet")
    });
    out.push(if crate::server::config().configured() {
        let issues = crate::server::badge().await?;
        if issues > 0 {
            glance("server", "critical", "Needs a look", plural(issues, "issue", "issues"))
        } else {
            glance("server", "ok", "Healthy", "No serious alerts".into())
        }
    } else {
        off("server")
    });
    // Monitors already on the board count even while the sync is not set up.
    let total = crate::uptime::board().await?.len() as u64;
    out.push(if crate::uptime::config().configured() || total > 0 {
        let down = crate::uptime::attention().await? as u64;
        if down > 0 {
            glance(
                "services",
                "critical",
                &format!("{down} down"),
                format!("of {}", plural(total, "service", "services")),
            )
        } else {
            glance("services", "ok", "All up", plural(total, "service", "services"))
        }
    } else {
        off("services")
    });
    out.push(if crate::backups::config().armed() {
        if crate::backups::badge().await? > 0 {
            glance("backups", "critical", "Needs a look", "Failed or overdue".into())
        } else {
            glance("backups", "ok", "Up to date", "Newest backup succeeded".into())
        }
    } else {
        off("backups")
    });
    let car = crate::car::badge().await?;
    out.push(if car > 0 {
        glance("car", "warning", &format!("{car} due"), "Papers or services".into())
    } else {
        glance("car", "ok", "All current", "Papers and services".into())
    });
    Ok(out)
}

/// `GET /`.
#[laravel::auth::page(home)]
pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let zone = crate::settings::timezone().await?;
    let now = Timestamp::now();
    let today = calendar::local_day(now, &zone);
    let from = calendar::start_of(today, &zone);
    let to = calendar::start_of(today.saturating_add(1.days()), &zone);
    let mut plan = calendar::items(&user, from, to, &zone).await?;
    plan.truncate(TODAY_LIMIT);
    let budgets: Vec<Value> = stats::budgets(today).await?.iter().map(stats::budget_json).collect();
    Ok(inertia::render(
        "Home",
        props! {
            now => now.to_string(),
            timezone => zone.iana_name().unwrap_or("UTC").to_owned(),
            name => user.name.clone(),
            needs => needs(&user).await?,
            today => plan,
            money => stats::summary(today).await?,
            budgets => budgets,
            home => home().await?,
        },
    ))
}
