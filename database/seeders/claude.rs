//! Sample Claude data for development and screenshots: `anaya db:seed claude`. Fictional calls on
//! both billing routes, a plan-limits reading with an hour of samples, and two past limit hits.
//! Nothing runs the CLI and nothing notifies a browser.

use laravel::db::{self, seeder};
use laravel::time::{Timestamp, ToSpan};

use crate::claude::limits::{Kind, Snapshot, Window};
use crate::claude::state;

#[seeder]
pub async fn claude() -> laravel::Result<()> {
    let now = laravel::now().timestamp();

    let calls = [
        call(
            "review",
            Some("review:101"),
            "api",
            "claude-sonnet-5-6",
            (18_400, 1_250),
            0.0741,
            None,
            160,
        ),
        call(
            "review",
            Some("review:101"),
            "api",
            "claude-haiku-5-5",
            (6_200, 310),
            0.0068,
            None,
            150,
        ),
        call(
            "campaign",
            Some("campaign:7"),
            "subscription",
            "claude-sonnet-5-6",
            (42_000, 3_900),
            0.0,
            None,
            95,
        ),
        call(
            "assistant",
            None,
            "api",
            "claude-haiku-5-5",
            (2_100, 180),
            0.0029,
            None,
            50,
        ),
        call(
            "review",
            Some("review:102"),
            "api",
            "claude-sonnet-5-6",
            (0, 0),
            0.0,
            Some("API Error: 529 overloaded_error"),
            30,
        ),
        call(
            "review",
            Some("review:102"),
            "subscription",
            "claude-sonnet-5-6",
            (15_800, 1_020),
            0.0,
            None,
            29,
        ),
    ];
    for Call {
        purpose,
        reference,
        billing,
        model,
        tokens: (input, output),
        cost,
        error,
        minutes_ago,
    } in calls
    {
        let success = error.is_none();
        let at = now - minutes_ago.minutes();
        let ms = 4_200_i32;
        db::query!(
            "INSERT INTO claude_usage_events (purpose, reference, billing, mode, model, input_tokens, output_tokens,
               cost_usd, duration_ms, success, error, created_at)
             VALUES ({purpose}, {reference}, {billing}, 'one_shot', {model}, {input}, {output}, {cost}, {ms},
               {success}, {error}, {at})"
        )
        .insert()
        .await?;
    }

    let session_reset = now + 2.hours() + 10.minutes();
    let weekly_reset = now + 70.hours();
    let windows = vec![
        window("session", "Session", Kind::Session, 64.0, Some(session_reset)),
        window("weekly", "Weekly", Kind::Weekly, 38.5, Some(weekly_reset)),
        window("weekly_opus", "Weekly, Opus", Kind::Weekly, 21.0, Some(weekly_reset)),
    ];
    for step in 0..12_i64 {
        let at = now - (60 - step * 5).minutes();
        for w in &windows {
            let used = (w.used - (11 - step) as f64 * if w.kind == Kind::Session { 0.8 } else { 0.1 }).max(0.0);
            let (id, label, resets_at) = (&w.id, &w.label, w.resets_at);
            db::query!(
                "INSERT INTO claude_limit_samples (window_id, label, used, resets_at, sampled_at)
                 VALUES ({id}, {label}, {used}, {resets_at}, {at})"
            )
            .insert()
            .await?;
        }
    }
    state::put(
        state::LIMITS,
        &Snapshot {
            ok: true,
            reason: None,
            error: None,
            stale: false,
            checked_at: Some(now),
            last_ok_at: Some(now),
            subscription: Some("max".into()),
            windows,
        },
    )
    .await?;

    for (label, id, hours_ago, locked_minutes) in
        [("Session", "session", 30_i64, 48_i64), ("Session", "session", 200, 95)]
    {
        let hit_at = now - hours_ago.hours();
        let resets_at = hit_at + locked_minutes.minutes();
        let recovered_at: Option<Timestamp> = Some(resets_at);
        db::query!(
            "INSERT INTO claude_limit_hits (window_id, label, hit_at, resets_at, recovered_at)
             VALUES ({id}, {label}, {hit_at}, {resets_at}, {recovered_at})"
        )
        .insert()
        .await?;
    }
    Ok(())
}

fn window(id: &str, label: &str, kind: Kind, used: f64, resets_at: Option<Timestamp>) -> Window {
    Window {
        id: id.into(),
        label: label.into(),
        kind,
        used,
        resets_at,
    }
}

struct Call {
    purpose: &'static str,
    reference: Option<&'static str>,
    billing: &'static str,
    model: &'static str,
    tokens: (i64, i64),
    cost: f64,
    error: Option<&'static str>,
    minutes_ago: i64,
}

#[allow(clippy::too_many_arguments)]
fn call(
    purpose: &'static str,
    reference: Option<&'static str>,
    billing: &'static str,
    model: &'static str,
    tokens: (i64, i64),
    cost: f64,
    error: Option<&'static str>,
    minutes_ago: i64,
) -> Call {
    Call {
        purpose,
        reference,
        billing,
        model,
        tokens,
        cost,
        error,
        minutes_ago,
    }
}
