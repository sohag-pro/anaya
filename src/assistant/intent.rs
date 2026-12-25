//! What the owner wants from a turn, decided by rules in a fixed order: brief, limits, capture,
//! spend, notes, plan, people, then a general answer. The quick prompts match exactly.

use std::sync::LazyLock;

use regex::Regex;

/// Where a turn goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    Brief,
    Limits,
    /// A statement to save as a task, a note or an expense.
    Capture,
    Spend,
    Notes,
    Plan,
    People,
    General,
}

impl Intent {
    pub fn key(self) -> &'static str {
        match self {
            Intent::Brief => "brief",
            Intent::Limits => "limits",
            Intent::Capture => "capture",
            Intent::Spend => "spend",
            Intent::Notes => "notes",
            Intent::Plan => "plan",
            Intent::People => "people",
            Intent::General => "general",
        }
    }
}

/// The quick prompts under the composer, with the intent each one asks for.
pub const PROMPTS: &[(&str, Intent)] = &[
    ("Brief me", Intent::Brief),
    ("Plan my day", Intent::Plan),
    ("Limit outlook", Intent::Limits),
    ("People check", Intent::People),
    ("Spend check", Intent::Spend),
];

/// What "Ask my notes" puts in the composer.
pub const NOTES_PREFIX: &str = "From my notes:";

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("intent pattern compiles")
}

static BRIEF: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)\b(brief me|briefing|catch me up|what did i miss|morning brief|evening brief)\b"));
static LIMITS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)\b(limit outlook|usage limits?|rate limits?|claude (usage|limits?|quota))\b|\b(session|weekly) (limit|usage)\b",
    )
});
static CAPTURE_VERB: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)\A\s*(please\s+)?(remind me|add|create|make a (task|note)|note( that)?|save|remember( that)?|todo|to-do|task:|don't let me forget|i need to|i have to)\b",
    )
});
static SPEND_VERB: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\b(spent|paid|bought|spend)\b"));
static AMOUNT: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?i)(৳|\btk\.?|\bbdt\b|\btaka\b|\$|\busd\b)\s*[0-9]|[0-9][0-9,.]*\s*(৳|tk\b|taka\b|bdt\b|usd\b)")
});
static SPEND: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)\b(spend check|spend|spent|spending|expenses?|budgets?|how much did i)\b"));
static NOTES: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)\A\s*from my notes\b|\b(my notes|in my notes|did i (save|note)|i saved|i noted)\b"));
static PLAN: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)\b(plan my (day|morning|afternoon|evening)|plan (the|my) day|plan today|what should i (do|work on)( today| next)?)\b",
    )
});
static PEOPLE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)\b(people check|who should i (call|text|contact|reach out to|catch up with)|overdue (contacts?|people)|birthdays?|anniversar(y|ies))\b",
    )
});

/// Whether a turn is a statement worth saving: an imperative such as "remind me", or a spend with
/// an amount that is not a question.
pub fn is_capture(text: &str) -> bool {
    if CAPTURE_VERB.is_match(text) {
        return !text.trim_end().ends_with('?');
    }
    !text.contains('?') && SPEND_VERB.is_match(text) && AMOUNT.is_match(text)
}

/// Decides a turn's intent. `known_names` are people's names, folded to lower case.
pub fn route(text: &str, known_names: &[String]) -> Intent {
    let trimmed = text.trim();
    if let Some((_, intent)) = PROMPTS.iter().find(|(prompt, _)| prompt.eq_ignore_ascii_case(trimmed)) {
        return *intent;
    }
    if BRIEF.is_match(trimmed) {
        return Intent::Brief;
    }
    if LIMITS.is_match(trimmed) {
        return Intent::Limits;
    }
    if is_capture(trimmed) {
        return Intent::Capture;
    }
    if SPEND.is_match(trimmed) {
        return Intent::Spend;
    }
    if NOTES.is_match(trimmed) {
        return Intent::Notes;
    }
    if PLAN.is_match(trimmed) {
        return Intent::Plan;
    }
    if PEOPLE.is_match(trimmed) || mentions(trimmed, known_names) {
        return Intent::People;
    }
    Intent::General
}

/// Whether the text names one of `names` as whole words.
pub fn mentions(text: &str, names: &[String]) -> bool {
    let folded = format!(" {} ", words(text));
    names
        .iter()
        .map(|name| words(name))
        .any(|name| name.chars().count() >= 3 && folded.contains(&format!(" {name} ")))
}

fn words(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route_plain(text: &str) -> Intent {
        route(text, &[])
    }

    #[test]
    fn quick_prompts_match_exactly() {
        assert_eq!(route_plain("Brief me"), Intent::Brief);
        assert_eq!(route_plain("plan my day"), Intent::Plan);
        assert_eq!(route_plain("Limit outlook"), Intent::Limits);
        assert_eq!(route_plain("People check"), Intent::People);
        assert_eq!(route_plain("Spend check"), Intent::Spend);
    }

    #[test]
    fn rules_apply_in_order() {
        assert_eq!(route_plain("Catch me up on today"), Intent::Brief);
        assert_eq!(route_plain("How is my Claude usage looking?"), Intent::Limits);
        assert_eq!(route_plain("Remind me to call the plumber tomorrow"), Intent::Capture);
        assert_eq!(route_plain("Spent ৳450 on lunch"), Intent::Capture);
        assert_eq!(route_plain("How much did I spend on food this month?"), Intent::Spend);
        assert_eq!(route_plain("From my notes: green tea temperature"), Intent::Notes);
        assert_eq!(route_plain("What did I save about the router?"), Intent::Notes);
        assert_eq!(route_plain("Did I save the router password hint?"), Intent::Notes);
        assert_eq!(route_plain("What should I work on today?"), Intent::Plan);
        assert_eq!(route_plain("Who should I call this week?"), Intent::People);
        assert_eq!(route_plain("What is the capital of Peru?"), Intent::General);
    }

    #[test]
    fn a_question_is_never_a_capture() {
        assert!(!is_capture("Remind me what the plan was?"));
        assert!(!is_capture("Spent ৳450 on lunch?"));
        assert!(!is_capture("I spent a lot today"));
        assert!(is_capture("paid 1200 tk for internet"));
        assert!(is_capture("Note that the gate code changed"));
    }

    #[test]
    fn known_names_route_to_people() {
        let names = vec!["maya rahman".to_owned(), "jo".to_owned()];
        assert_eq!(route("How is Maya Rahman doing?", &names), Intent::People);
        assert_eq!(route("Jo ran fast", &names), Intent::General, "short names are ignored");
    }
}
