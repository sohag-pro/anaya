//! Which alerts reach the owner, and how. This is the only copy of the rule: the badge, the
//! Overview, the board and every push read [`reason`].

use crate::models::{AlertState, DependencyScope, SecurityAlert, Severity};

/// Why an alert pages, lowest first. A later scan pages again only for a higher reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Reason {
    Low,
    Medium,
    Unknown,
    High,
    /// The exploit probability reached the threshold.
    Epss,
    Critical,
    /// On the CISA list of actively exploited vulnerabilities. Always pages.
    Kev,
}

impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Reason::Low => "low",
            Reason::Medium => "medium",
            Reason::Unknown => "unknown",
            Reason::High => "high",
            Reason::Epss => "epss",
            Reason::Critical => "critical",
            Reason::Kev => "kev",
        }
    }

    pub fn parse(value: &str) -> Option<Reason> {
        Some(match value {
            "low" => Reason::Low,
            "medium" => Reason::Medium,
            "unknown" => Reason::Unknown,
            "high" => Reason::High,
            "epss" => Reason::Epss,
            "critical" => Reason::Critical,
            "kev" => Reason::Kev,
            _ => return None,
        })
    }

    /// Pushed at once. Everything else waits for the digest.
    pub fn is_urgent(self) -> bool {
        matches!(self, Reason::Kev | Reason::Critical)
    }

    fn of(severity: Severity) -> Reason {
        match severity {
            Severity::Critical => Reason::Critical,
            Severity::High => Reason::High,
            Severity::Medium => Reason::Medium,
            Severity::Low => Reason::Low,
            Severity::Unknown => Reason::Unknown,
        }
    }
}

/// The owner's paging choices.
#[derive(Debug, Clone, PartialEq)]
pub struct Rules {
    pub severities: Vec<Severity>,
    pub epss_threshold: f64,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            severities: vec![Severity::Critical, Severity::High, Severity::Medium, Severity::Unknown],
            epss_threshold: 0.10,
        }
    }
}

/// The facts the rule reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Facts {
    pub state: AlertState,
    pub dismissed: bool,
    pub kev: bool,
    pub scope: DependencyScope,
    pub severity: Severity,
    pub epss: Option<f64>,
}

impl From<&SecurityAlert> for Facts {
    fn from(alert: &SecurityAlert) -> Self {
        Facts {
            state: alert.state,
            dismissed: alert.dismissed_at.is_some(),
            kev: alert.kev,
            scope: alert.scope,
            severity: alert.severity,
            epss: alert.epss,
        }
    }
}

/// Why this alert should reach the owner, or `None`. Fixed and dismissed alerts never do;
/// actively exploited ones always do; development-only dependencies never do.
pub fn reason(facts: &Facts, rules: &Rules) -> Option<Reason> {
    if facts.state != AlertState::Open || facts.dismissed {
        return None;
    }
    if facts.kev {
        return Some(Reason::Kev);
    }
    if facts.scope == DependencyScope::Dev {
        return None;
    }
    let epss = facts
        .epss
        .filter(|epss| *epss >= rules.epss_threshold)
        .map(|_| Reason::Epss);
    let severity = rules
        .severities
        .contains(&facts.severity)
        .then(|| Reason::of(facts.severity));
    epss.max(severity)
}

/// What to do with an alert after a scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Tell the owner.
    Page(Reason),
    /// Record the level without a word: a repository's first scan would otherwise flood.
    Silent(Reason),
}

/// `notified` is the highest reason already announced. A first scan of a repository pages only
/// for urgent reasons and records the rest silently.
pub fn decide(facts: &Facts, notified: Option<Reason>, baseline: bool, rules: &Rules) -> Option<Decision> {
    let reason = reason(facts, rules)?;
    if notified.is_some_and(|notified| reason <= notified) {
        return None;
    }
    if baseline && !reason.is_urgent() {
        return Some(Decision::Silent(reason));
    }
    Some(Decision::Page(reason))
}

/// Reads the severities setting: names separated by commas, unknown words ignored.
pub fn parse_severities(text: &str) -> Vec<Severity> {
    let mut out = Vec::new();
    for word in text.split(',').map(str::trim).filter(|word| !word.is_empty()) {
        let severity = Severity::parse(word);
        let known = severity != Severity::Unknown || word.eq_ignore_ascii_case("unknown");
        if known && !out.contains(&severity) {
            out.push(severity);
        }
    }
    out.sort_by_key(|severity| Severity::ALL.iter().position(|s| s == severity));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(severity: Severity) -> Facts {
        Facts {
            state: AlertState::Open,
            dismissed: false,
            kev: false,
            scope: DependencyScope::Runtime,
            severity,
            epss: None,
        }
    }

    #[test]
    fn the_rule_matches_its_table() {
        let rules = Rules::default();
        let cases: Vec<(Facts, Option<Reason>)> = vec![
            (open(Severity::Critical), Some(Reason::Critical)),
            (open(Severity::High), Some(Reason::High)),
            (open(Severity::Medium), Some(Reason::Medium)),
            (open(Severity::Unknown), Some(Reason::Unknown)),
            (open(Severity::Low), None),
            (
                Facts {
                    epss: Some(0.2),
                    ..open(Severity::Low)
                },
                Some(Reason::Epss),
            ),
            (
                Facts {
                    epss: Some(0.2),
                    ..open(Severity::Critical)
                },
                Some(Reason::Critical),
            ),
            (
                Facts {
                    epss: Some(0.2),
                    ..open(Severity::High)
                },
                Some(Reason::Epss),
            ),
            (
                Facts {
                    epss: Some(0.09),
                    ..open(Severity::Low)
                },
                None,
            ),
            (
                Facts {
                    scope: DependencyScope::Dev,
                    ..open(Severity::Critical)
                },
                None,
            ),
            (
                Facts {
                    scope: DependencyScope::Ci,
                    ..open(Severity::High)
                },
                Some(Reason::High),
            ),
            (
                Facts {
                    scope: DependencyScope::Dev,
                    kev: true,
                    ..open(Severity::Low)
                },
                Some(Reason::Kev),
            ),
            (
                Facts {
                    dismissed: true,
                    kev: true,
                    ..open(Severity::Critical)
                },
                None,
            ),
            (
                Facts {
                    state: AlertState::Fixed,
                    ..open(Severity::Critical)
                },
                None,
            ),
        ];
        for (facts, expected) in cases {
            assert_eq!(reason(&facts, &rules), expected, "{facts:?}");
        }
    }

    #[test]
    fn a_narrower_severity_list_pages_less() {
        let rules = Rules {
            severities: vec![Severity::Critical],
            epss_threshold: 0.5,
        };
        assert_eq!(reason(&open(Severity::High), &rules), None);
        assert_eq!(reason(&open(Severity::Critical), &rules), Some(Reason::Critical));
    }

    #[test]
    fn only_a_higher_reason_pages_again() {
        let rules = Rules::default();
        let high = open(Severity::High);
        assert_eq!(decide(&high, None, false, &rules), Some(Decision::Page(Reason::High)));
        assert_eq!(decide(&high, Some(Reason::High), false, &rules), None);
        assert_eq!(
            decide(&high, Some(Reason::Unknown), false, &rules),
            Some(Decision::Page(Reason::High)),
            "unknown turning high pages again"
        );
        assert_eq!(decide(&open(Severity::Medium), Some(Reason::High), false, &rules), None);
    }

    #[test]
    fn a_first_scan_pages_only_what_is_urgent() {
        let rules = Rules::default();
        assert_eq!(
            decide(&open(Severity::High), None, true, &rules),
            Some(Decision::Silent(Reason::High))
        );
        assert_eq!(
            decide(&open(Severity::Critical), None, true, &rules),
            Some(Decision::Page(Reason::Critical))
        );
        let kev = Facts {
            kev: true,
            ..open(Severity::Medium)
        };
        assert_eq!(
            decide(&kev, Some(Reason::Critical), true, &rules),
            Some(Decision::Page(Reason::Kev))
        );
    }

    #[test]
    fn severities_read_from_text_in_order() {
        assert_eq!(
            parse_severities("high, CRITICAL, bogus, unknown, high"),
            vec![Severity::Critical, Severity::High, Severity::Unknown]
        );
        assert!(parse_severities("").is_empty());
    }
}
