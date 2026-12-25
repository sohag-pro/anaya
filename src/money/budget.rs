//! The budget meter: how much of a category's monthly budget is spent.

use serde::Serialize;

/// Where spending stands against the budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MeterState {
    /// Below 80%.
    Ok,
    /// From 80% to below 100%.
    Warn,
    /// 100% or more.
    Over,
}

/// The warn threshold, in percent.
pub const WARN_PERCENT: i64 = 80;

/// The over threshold, in percent.
pub const OVER_PERCENT: i64 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Meter {
    /// Whole percent spent, rounded down, so the state never disagrees with the figure.
    pub percent: u32,
    pub state: MeterState,
}

/// Compares `spent` with `budget`, both in the same minor units. Negative spending counts as
/// zero. A budget of zero or less is over as soon as anything is spent.
pub fn meter(spent: i64, budget: i64) -> Meter {
    let spent = i128::from(spent.max(0));
    if budget <= 0 {
        let state = if spent > 0 { MeterState::Over } else { MeterState::Ok };
        return Meter { percent: 0, state };
    }
    let budget = i128::from(budget);
    let state = if spent * 100 >= budget * i128::from(OVER_PERCENT) {
        MeterState::Over
    } else if spent * 100 >= budget * i128::from(WARN_PERCENT) {
        MeterState::Warn
    } else {
        MeterState::Ok
    };
    let percent = u32::try_from(spent * 100 / budget).unwrap_or(u32::MAX);
    Meter { percent, state }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ok_below_eighty_percent() {
        assert_eq!(
            meter(0, 1_000_000),
            Meter {
                percent: 0,
                state: MeterState::Ok
            }
        );
        assert_eq!(
            meter(325_000, 500_000),
            Meter {
                percent: 65,
                state: MeterState::Ok
            }
        );
        assert_eq!(
            meter(799_999, 1_000_000),
            Meter {
                percent: 79,
                state: MeterState::Ok
            }
        );
    }

    #[test]
    fn warn_from_eighty_to_below_one_hundred() {
        assert_eq!(
            meter(800_000, 1_000_000),
            Meter {
                percent: 80,
                state: MeterState::Warn
            }
        );
        assert_eq!(
            meter(812_000, 1_000_000),
            Meter {
                percent: 81,
                state: MeterState::Warn
            }
        );
        assert_eq!(
            meter(999_999, 1_000_000),
            Meter {
                percent: 99,
                state: MeterState::Warn
            }
        );
    }

    #[test]
    fn over_at_one_hundred_or_more() {
        assert_eq!(
            meter(1_000_000, 1_000_000),
            Meter {
                percent: 100,
                state: MeterState::Over
            }
        );
        assert_eq!(
            meter(1_045_000, 1_000_000),
            Meter {
                percent: 104,
                state: MeterState::Over
            }
        );
        assert_eq!(meter(i64::MAX, 1).state, MeterState::Over);
        assert_eq!(meter(i64::MAX, 1).percent, u32::MAX);
    }

    #[test]
    fn edge_budgets_and_negative_spending() {
        assert_eq!(
            meter(-500, 1_000),
            Meter {
                percent: 0,
                state: MeterState::Ok
            }
        );
        assert_eq!(
            meter(0, 0),
            Meter {
                percent: 0,
                state: MeterState::Ok
            }
        );
        assert_eq!(
            meter(1, 0),
            Meter {
                percent: 0,
                state: MeterState::Over
            }
        );
    }
}
