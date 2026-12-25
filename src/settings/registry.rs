//! Every setting the app reads. Modules add their section here when they land.

use super::{Kind, Setting};

pub static REGISTRY: &[Setting] = &[
    // General.
    Setting {
        key: "general.timezone",
        section: "general",
        kind: Kind::Timezone,
        default: "\"UTC\"",
    },
    // Appearance (§6.8). The values match `UiSettings` in `@anaya/ui`.
    Setting {
        key: "appearance.mode",
        section: "appearance",
        kind: Kind::Choice(&["system", "light", "dark"]),
        default: "\"system\"",
    },
    Setting {
        key: "appearance.accent",
        section: "appearance",
        kind: Kind::Choice(&["blue", "purple", "pink", "red", "orange", "yellow", "green", "graphite"]),
        default: "\"blue\"",
    },
    Setting {
        key: "appearance.text_size",
        section: "appearance",
        kind: Kind::Choice(&["smaller", "default", "larger", "largest"]),
        default: "\"default\"",
    },
    Setting {
        key: "appearance.reduce_transparency",
        section: "appearance",
        kind: Kind::Bool,
        default: "false",
    },
    Setting {
        key: "appearance.increase_contrast",
        section: "appearance",
        kind: Kind::Bool,
        default: "false",
    },
    Setting {
        key: "appearance.reduce_motion",
        section: "appearance",
        kind: Kind::Bool,
        default: "false",
    },
    // Deadlines: which calendar events count, and the morning list. One phrase per line.
    Setting {
        key: "deadlines.track_phrases",
        section: "deadlines",
        kind: Kind::Text { max: 2000 },
        default: "\"assignment\\nquiz\\nexam\\ndeadline\\nlast day\\nwithdrawal\\ncourse drop\\nregistration period ends\\nlate registration ends\"",
    },
    Setting {
        key: "deadlines.ignore_phrases",
        section: "deadlines",
        kind: Kind::Text { max: 2000 },
        default: "\"grades published\\nfirst day of\\nstarts\\ndiscussion forum\\nkick off\\nregister for next term\"",
    },
    Setting {
        key: "deadlines.digest",
        section: "deadlines",
        kind: Kind::Bool,
        default: "true",
    },
    Setting {
        key: "deadlines.digest_hour",
        section: "deadlines",
        kind: Kind::Int { min: 0, max: 23 },
        default: "7",
    },
    Setting {
        key: "internet.monitoring",
        section: "internet",
        kind: Kind::Bool,
        default: "true",
    },
    Setting {
        key: "internet.writes",
        section: "internet",
        kind: Kind::Bool,
        default: "true",
    },
    Setting {
        key: "car.monitoring",
        section: "car",
        kind: Kind::Bool,
        default: "true",
    },
    Setting {
        key: "car.alert_overspeed",
        section: "car",
        kind: Kind::Bool,
        default: "true",
    },
    Setting {
        key: "car.alert_geofence",
        section: "car",
        kind: Kind::Bool,
        default: "true",
    },
    Setting {
        key: "car.alert_papers",
        section: "car",
        kind: Kind::Bool,
        default: "true",
    },
    Setting {
        key: "car.alert_service",
        section: "car",
        kind: Kind::Bool,
        default: "true",
    },
    Setting {
        key: "car.brief",
        section: "car",
        kind: Kind::Bool,
        default: "true",
    },
    Setting {
        key: "car.brief_hour",
        section: "car",
        kind: Kind::Int { min: 0, max: 23 },
        default: "8",
    },
    Setting {
        key: "money.budget_alerts",
        section: "money",
        kind: Kind::Bool,
        default: "true",
    },
    Setting {
        key: "ops.notify_failed",
        section: "ops",
        kind: Kind::Bool,
        default: "true",
    },
    // SMS: push each one-time code to the owner's browsers.
    Setting {
        key: "sms.otp_push",
        section: "sms",
        kind: Kind::Bool,
        default: "true",
    },
    // Assistant: briefs twice a day, the limit coach, and answers to free text on WhatsApp.
    Setting {
        key: "assistant.briefs",
        section: "assistant",
        kind: Kind::Bool,
        default: "true",
    },
    Setting {
        key: "assistant.coach",
        section: "assistant",
        kind: Kind::Bool,
        default: "true",
    },
    Setting {
        key: "assistant.whatsapp",
        section: "assistant",
        kind: Kind::Bool,
        default: "true",
    },
    // WhatsApp: alerts and cards on the owner's phone, and reminders before the window closes.
    Setting {
        key: "whatsapp.enabled",
        section: "whatsapp",
        kind: Kind::Bool,
        default: "true",
    },
    Setting {
        key: "whatsapp.window_reminders",
        section: "whatsapp",
        kind: Kind::Bool,
        default: "true",
    },
    // Mail: alerts for urgent mail, digests at these hours, and quiet hours that hold alerts.
    Setting {
        key: "mail.alerts",
        section: "mail",
        kind: Kind::Bool,
        default: "true",
    },
    Setting {
        key: "mail.digest_hours",
        section: "mail",
        kind: Kind::Text { max: 100 },
        default: "\"8, 11, 14, 17, 20\"",
    },
    Setting {
        key: "mail.quiet_from",
        section: "mail",
        kind: Kind::Int { min: 0, max: 23 },
        default: "23",
    },
    Setting {
        key: "mail.quiet_to",
        section: "mail",
        kind: Kind::Int { min: 0, max: 23 },
        default: "8",
    },
    // Claude: alerts for logins, credit and limits, and the levels at which background work waits.
    Setting {
        key: "claude.alerts",
        section: "claude",
        kind: Kind::Bool,
        default: "true",
    },
    Setting {
        key: "claude.session_level",
        section: "claude",
        kind: Kind::Int { min: 50, max: 100 },
        default: "85",
    },
    Setting {
        key: "claude.weekly_level",
        section: "claude",
        kind: Kind::Int { min: 50, max: 100 },
        default: "95",
    },
    // Security: Dependabot scans, how often they run, and which alerts reach the owner.
    Setting {
        key: "vulnerabilities.enabled",
        section: "vulnerabilities",
        kind: Kind::Bool,
        default: "true",
    },
    Setting {
        key: "vulnerabilities.alerts",
        section: "vulnerabilities",
        kind: Kind::Bool,
        default: "true",
    },
    Setting {
        key: "vulnerabilities.scan_minutes",
        section: "vulnerabilities",
        kind: Kind::Choice(&["5", "15", "30", "60"]),
        default: "\"15\"",
    },
    Setting {
        key: "vulnerabilities.epss_threshold",
        section: "vulnerabilities",
        kind: Kind::Choice(&["0.05", "0.10", "0.20", "0.50"]),
        default: "\"0.10\"",
    },
    // Severities that page, comma separated. Exploited CVEs always page.
    Setting {
        key: "vulnerabilities.severities",
        section: "vulnerabilities",
        kind: Kind::Text { max: 100 },
        default: "\"critical, high, medium, unknown\"",
    },
    // Reviews: whether a new review waits for the owner's approval before Claude spends on it.
    Setting {
        key: "reviews.approval_gate",
        section: "reviews",
        kind: Kind::Bool,
        default: "true",
    },
    // Watcher: looks at the open pull requests of repositories set to auto review and starts
    // reviews for new heads. The approval gate above still applies.
    Setting {
        key: "watcher.enabled",
        section: "watcher",
        kind: Kind::Bool,
        default: "true",
    },
    Setting {
        key: "watcher.skip_drafts",
        section: "watcher",
        kind: Kind::Bool,
        default: "true",
    },
    // Pull requests opened longer ago than this are left alone.
    Setting {
        key: "watcher.max_age_days",
        section: "watcher",
        kind: Kind::Int { min: 1, max: 30 },
        default: "3",
    },
    // A pull request reviewed this recently waits before a new push starts another review.
    Setting {
        key: "watcher.debounce_minutes",
        section: "watcher",
        kind: Kind::Int { min: 0, max: 1440 },
        default: "30",
    },
    // With the gate off: the most automatic reviews running at once, and started in a day.
    Setting {
        key: "watcher.max_running",
        section: "watcher",
        kind: Kind::Int { min: 1, max: 20 },
        default: "3",
    },
    Setting {
        key: "watcher.daily_cap",
        section: "watcher",
        kind: Kind::Int { min: 1, max: 200 },
        default: "20",
    },
    // Campaigns: whether issues assigned to you become proposals, and for how long after their
    // last change.
    Setting {
        key: "campaigns.issue_watch",
        section: "campaigns",
        kind: Kind::Bool,
        default: "true",
    },
    Setting {
        key: "campaigns.issue_max_age_days",
        section: "campaigns",
        kind: Kind::Int { min: 1, max: 60 },
        default: "14",
    },
    // The most engineer lanes at once, across every campaign.
    Setting {
        key: "campaigns.max_lanes",
        section: "campaigns",
        kind: Kind::Int { min: 1, max: 8 },
        default: "4",
    },
    // Claude calls a new campaign may make before it asks you to raise the cap.
    Setting {
        key: "campaigns.calls_cap",
        section: "campaigns",
        kind: Kind::Int { min: 10, max: 500 },
        default: "50",
    },
    // Feedback rounds that start by themselves; later ones wait for "Sweep feedback".
    Setting {
        key: "campaigns.feedback_auto_rounds",
        section: "campaigns",
        kind: Kind::Int { min: 0, max: 10 },
        default: "3",
    },
    // Runner: alerts when the host is down, its disk fills or a build fails.
    Setting {
        key: "runner.alerts",
        section: "runner",
        kind: Kind::Bool,
        default: "true",
    },
];
