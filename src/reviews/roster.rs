//! The agents a review uses, as shipped: triage, the specialists and the summary, each with its
//! default model, its flags and its first prompt. The migration copies this table into
//! `specialists` and `prompt_versions` once; from then on the Prompts screen owns the rows.

use laravel::db;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Picks which specialists a pull request needs.
    Triage,
    /// Reviews one area of the change.
    Specialist,
    /// Writes the review's summary from the findings.
    Summary,
}

impl Kind {
    pub fn key(self) -> &'static str {
        match self {
            Kind::Triage => "triage",
            Kind::Specialist => "specialist",
            Kind::Summary => "summary",
        }
    }
}

pub struct Agent {
    pub key: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub kind: Kind,
    /// opus, sonnet or haiku.
    pub model: &'static str,
    /// Reads the whole pull request even when it is big, because its question spans files.
    pub whole_pr: bool,
    /// Runs on every review whatever triage picks.
    pub always_run: bool,
    pub enabled: bool,
    pub prompt: &'static str,
}

/// The triage agent's key.
pub const TRIAGE: &str = "_triage";
/// The summary agent's key.
pub const SUMMARY: &str = "_summary";

macro_rules! prompt {
    ($file:literal) => {
        include_str!(concat!("../../resources/prompts/reviews/", $file, ".md"))
    };
}

const fn specialist(
    key: &'static str,
    name: &'static str,
    description: &'static str,
    model: &'static str,
    prompt: &'static str,
) -> Agent {
    Agent {
        key,
        name,
        description,
        kind: Kind::Specialist,
        model,
        whole_pr: false,
        always_run: false,
        enabled: true,
        prompt,
    }
}

const fn whole(agent: Agent) -> Agent {
    Agent {
        whole_pr: true,
        ..agent
    }
}

const fn off(agent: Agent) -> Agent {
    Agent {
        enabled: false,
        ..agent
    }
}

pub static ROSTER: &[Agent] = &[
    Agent {
        key: TRIAGE,
        name: "Triage",
        description: "Reads the pull request first and picks the specialists it needs.",
        kind: Kind::Triage,
        model: "opus",
        whole_pr: false,
        always_run: false,
        enabled: true,
        prompt: prompt!("triage"),
    },
    Agent {
        always_run: true,
        ..specialist(
            "security",
            "Security",
            "Injection, access checks, secrets, unsafe input handling.",
            "opus",
            prompt!("security"),
        )
    },
    specialist(
        "code_quality",
        "Code quality",
        "Dead code, misleading names, swallowed errors, framework conventions.",
        "sonnet",
        prompt!("code_quality"),
    ),
    specialist(
        "testing",
        "Tests",
        "Whether changed behaviour is covered by tests that would catch a break.",
        "sonnet",
        prompt!("testing"),
    ),
    specialist(
        "requirement",
        "Requirements",
        "Whether the change does what its description and linked issue ask.",
        "opus",
        prompt!("requirement"),
    ),
    specialist(
        "performance",
        "Performance",
        "Queries in loops, unbounded reads, blocking calls on hot paths.",
        "sonnet",
        prompt!("performance"),
    ),
    specialist(
        "documentation",
        "Documentation",
        "Docs, changelogs and example config that drift from the change.",
        "sonnet",
        prompt!("documentation"),
    ),
    specialist(
        "migration_safety",
        "Migrations",
        "Locking or destructive schema changes, backfills, deploy order.",
        "opus",
        prompt!("migration_safety"),
    ),
    specialist(
        "supply_chain",
        "Dependencies",
        "New or changed packages and lockfiles.",
        "opus",
        prompt!("supply_chain"),
    ),
    specialist(
        "observability",
        "Observability",
        "Logs, metrics and traces on new code paths.",
        "sonnet",
        prompt!("observability"),
    ),
    whole(specialist(
        "api_contract",
        "API contracts",
        "Breaking changes to endpoints, events, config and exported code.",
        "opus",
        prompt!("api_contract"),
    )),
    off(specialist(
        "compliance",
        "Card payments",
        "PCI DSS handling of card data. For repositories that process cards.",
        "sonnet",
        prompt!("compliance"),
    )),
    off(whole(specialist(
        "ledger",
        "Money math",
        "Amounts, currencies, rounding and balanced entries.",
        "sonnet",
        prompt!("ledger"),
    ))),
    off(whole(specialist(
        "idempotency",
        "Retry safety",
        "Operations that must not repeat when a request or job retries.",
        "sonnet",
        prompt!("idempotency"),
    ))),
    specialist(
        "webhook",
        "Webhooks",
        "Signature checks, replay and delivery of webhooks.",
        "sonnet",
        prompt!("webhook"),
    ),
    whole(specialist(
        "concurrency",
        "Concurrency",
        "Races, locks and check-then-write without constraints.",
        "sonnet",
        prompt!("concurrency"),
    )),
    specialist(
        "pii_leak",
        "Personal data leaks",
        "Personal data and secrets in logs, responses and third-party calls.",
        "opus",
        prompt!("pii_leak"),
    ),
    specialist(
        "query_hygiene",
        "Queries",
        "Raw SQL, queries in loops, unbounded reads, missing indexes.",
        "sonnet",
        prompt!("query_hygiene"),
    ),
    specialist(
        "accessibility",
        "Accessibility",
        "Labels, keyboard use, roles and contrast in interface changes.",
        "sonnet",
        prompt!("accessibility"),
    ),
    specialist(
        "ux_copy",
        "Interface copy",
        "Wording people see, against the repository's own style.",
        "sonnet",
        prompt!("ux_copy"),
    ),
    specialist(
        "jvm_hygiene",
        "JVM code",
        "Java and Kotlin pitfalls. Skips itself on other code.",
        "sonnet",
        prompt!("jvm_hygiene"),
    ),
    specialist(
        "spa_hygiene",
        "Web front ends",
        "Single-page app pitfalls. Skips itself on other code.",
        "sonnet",
        prompt!("spa_hygiene"),
    ),
    specialist(
        "infra_safety",
        "Infrastructure",
        "Containers, cloud config and CI pipelines.",
        "opus",
        prompt!("infra_safety"),
    ),
    specialist(
        "data_privacy",
        "Privacy",
        "Consent, retention and sharing of personal data.",
        "opus",
        prompt!("data_privacy"),
    ),
    specialist(
        "feature_flags",
        "Feature flags",
        "Rollout of risky changes behind flags.",
        "sonnet",
        prompt!("feature_flags"),
    ),
    specialist(
        "rate_limit",
        "Rate limits",
        "Throttles, timeouts and cost caps on new surfaces.",
        "sonnet",
        prompt!("rate_limit"),
    ),
    Agent {
        key: SUMMARY,
        name: "Summary",
        description: "Writes the review's summary from the findings.",
        kind: Kind::Summary,
        model: "sonnet",
        whole_pr: false,
        always_run: false,
        enabled: true,
        prompt: prompt!("summary"),
    },
];

/// Copies the roster into the tables, each agent with its first prompt as active version 1.
/// Agents already there are left as they are.
pub async fn seed() -> laravel::Result<()> {
    let now = laravel::now();
    for (position, agent) in ROSTER.iter().enumerate() {
        let position = position as i64;
        let (key, name, description, kind, model) =
            (agent.key, agent.name, agent.description, agent.kind.key(), agent.model);
        let (whole_pr, always_run, enabled, prompt) = (agent.whole_pr, agent.always_run, agent.enabled, agent.prompt);
        if !db::query!("SELECT id FROM specialists WHERE key = {key}")
            .select()
            .await?
            .is_empty()
        {
            continue;
        }
        db::query!(
            "INSERT INTO specialists (key, name, description, kind, default_model, whole_pr, always_run, enabled,
               position, created_at, updated_at)
             VALUES ({key}, {name}, {description}, {kind}, {model}, {whole_pr}, {always_run}, {enabled},
               {position}, {now}, {now})"
        )
        .insert()
        .await?;
        let rows = db::query!("SELECT id FROM specialists WHERE key = {key}")
            .select()
            .await?;
        let id: i64 = rows
            .first()
            .map(|row| row.try_get("id"))
            .transpose()?
            .unwrap_or_default();
        db::query!(
            "INSERT INTO prompt_versions (specialist_id, version, body, active, source, notes, activated_at,
               created_at, updated_at)
             VALUES ({id}, 1, {prompt}, TRUE, 'shipped', 'The prompt Anaya ships with.', {now}, {now}, {now})"
        )
        .insert()
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_unique_and_every_agent_has_a_prompt() {
        let mut keys: Vec<&str> = ROSTER.iter().map(|agent| agent.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), ROSTER.len());
        assert!(ROSTER.iter().all(|agent| agent.prompt.len() > 100));
        assert!(
            ROSTER
                .iter()
                .all(|agent| matches!(agent.model, "opus" | "sonnet" | "haiku"))
        );
        assert_eq!(ROSTER.iter().filter(|agent| agent.kind == Kind::Triage).count(), 1);
        assert_eq!(ROSTER.iter().filter(|agent| agent.kind == Kind::Summary).count(), 1);
        assert!(
            ROSTER
                .iter()
                .filter(|agent| agent.always_run)
                .all(|agent| agent.key == "security")
        );
    }
}
