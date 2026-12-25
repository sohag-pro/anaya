//! Which archives to keep: the 6 newest, the newest of each of the last 7 days and the newest of
//! each of the last 6 months. Snapshots taken before a restore sit outside the tiers and go after
//! a fortnight. The newest archive always stays, however old.

use std::collections::BTreeMap;

use laravel::time::{Timestamp, ToSpan, tz::TimeZone};
use serde::Serialize;

pub const HOURLY: usize = 6;
pub const DAILY: i64 = 7;
pub const MONTHLY: i64 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    Hourly,
    Daily,
    Monthly,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Archive {
    pub name: String,
    pub at: Timestamp,
    pub pre_restore: bool,
}

/// The tiers each regular archive earns. Archives missing from the map have none.
pub fn tiers(archives: &[Archive], now: Timestamp, tz: &TimeZone) -> BTreeMap<String, Vec<Tier>> {
    let mut regular: Vec<&Archive> = archives.iter().filter(|archive| !archive.pre_restore).collect();
    regular.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| b.name.cmp(&a.name)));
    let mut out: BTreeMap<String, Vec<Tier>> = BTreeMap::new();
    let mut tag = |name: &str, tier: Tier| {
        let tags = out.entry(name.to_owned()).or_default();
        if !tags.contains(&tier) {
            tags.push(tier);
        }
    };

    for archive in regular.iter().take(HOURLY) {
        tag(&archive.name, Tier::Hourly);
    }

    let today = now.to_zoned_datetime(tz.clone()).date();
    for back in 0..DAILY {
        let Ok(day) = today.checked_sub(back.days()) else {
            continue;
        };
        if let Some(archive) = regular
            .iter()
            .find(|archive| archive.at.to_zoned_datetime(tz.clone()).date() == day)
        {
            tag(&archive.name, Tier::Daily);
        }
    }

    let first = today.first_of_month();
    for back in 0..MONTHLY {
        let Ok(month) = first.checked_sub(back.months()) else {
            continue;
        };
        if let Some(archive) = regular.iter().find(|archive| {
            let date = archive.at.to_zoned_datetime(tz.clone()).date();
            date.year() == month.year() && date.month() == month.month()
        }) {
            tag(&archive.name, Tier::Monthly);
        }
    }

    if let Some(newest) = regular.first() {
        out.entry(newest.name.clone()).or_insert_with(|| vec![Tier::Hourly]);
    }
    for tags in out.values_mut() {
        tags.sort();
    }
    out
}

/// The archives the sweep deletes.
pub fn expired(archives: &[Archive], now: Timestamp, tz: &TimeZone, pre_restore_days: i64) -> Vec<String> {
    let kept = tiers(archives, now, tz);
    let cutoff = now - (pre_restore_days * 24).hours();
    archives
        .iter()
        .filter(|archive| {
            if archive.pre_restore {
                archive.at < cutoff
            } else {
                !kept.contains_key(&archive.name)
            }
        })
        .map(|archive| archive.name.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use laravel::time::civil::date;

    fn tz() -> TimeZone {
        TimeZone::get("Asia/Dhaka").unwrap()
    }

    fn at(y: i16, m: i8, d: i8, h: i8) -> Timestamp {
        date(y, m, d)
            .at(h, 0, 0, 0)
            .to_zoned_datetime(tz())
            .unwrap()
            .timestamp()
    }

    fn archive(name: &str, at: Timestamp) -> Archive {
        Archive {
            name: name.to_owned(),
            at,
            pre_restore: false,
        }
    }

    #[test]
    fn the_newest_six_are_hourly_and_each_day_keeps_its_newest() {
        let now = at(2026, 12, 25, 12);
        let mut list: Vec<Archive> = (0..10)
            .map(|h| archive(&format!("h{h}"), at(2026, 12, 25, 11 - h)))
            .collect();
        list.push(archive("yesterday-late", at(2026, 12, 24, 23)));
        list.push(archive("yesterday-early", at(2026, 12, 24, 1)));
        let tiers = tiers(&list, now, &tz());
        for h in 0..6 {
            assert!(tiers[&format!("h{h}")].contains(&Tier::Hourly));
        }
        assert_eq!(tiers["h0"], vec![Tier::Hourly, Tier::Daily, Tier::Monthly]);
        assert!(!tiers.contains_key("h7"));
        assert_eq!(tiers["yesterday-late"], vec![Tier::Daily]);
        assert!(!tiers.contains_key("yesterday-early"));
    }

    #[test]
    fn days_follow_the_app_timezone() {
        // 01:00 in Dhaka on the 25th is still the 24th in UTC.
        let now = at(2026, 12, 25, 12);
        let list = vec![
            archive("a", at(2026, 12, 25, 11)),
            archive("b", at(2026, 12, 25, 1)),
            archive("c", at(2026, 12, 24, 23)),
        ];
        let tiers = tiers(&list, now, &tz());
        assert_eq!(tiers["c"], vec![Tier::Hourly, Tier::Daily]);
    }

    #[test]
    fn months_keep_their_newest_for_half_a_year() {
        let now = at(2026, 12, 25, 12);
        let list = vec![
            archive("dec", at(2026, 12, 25, 11)),
            archive("nov-late", at(2026, 11, 30, 22)),
            archive("nov-early", at(2026, 11, 2, 22)),
            archive("jul", at(2026, 7, 10, 9)),
            archive("jun", at(2026, 6, 10, 9)),
        ];
        let tiers = tiers(&list, now, &tz());
        assert!(tiers["nov-late"].contains(&Tier::Monthly));
        assert!(tiers["jul"].contains(&Tier::Monthly));
        // June is the seventh month back; it falls out once the hourly six fill up.
        let list: Vec<Archive> = list
            .into_iter()
            .chain((0..6).map(|h| archive(&format!("h{h}"), at(2026, 12, 25, 10 - h))))
            .collect();
        let expired = expired(&list, now, &tz(), 14);
        assert!(expired.contains(&"jun".to_owned()));
        assert!(expired.contains(&"nov-early".to_owned()));
        assert!(!expired.contains(&"jul".to_owned()));
    }

    #[test]
    fn the_newest_archive_stays_however_old_and_pre_restore_snapshots_expire() {
        let now = at(2026, 12, 25, 12);
        let list = vec![
            archive("ancient", at(2025, 1, 1, 0)),
            Archive {
                name: "pre-old".into(),
                at: at(2026, 12, 1, 0),
                pre_restore: true,
            },
            Archive {
                name: "pre-new".into(),
                at: at(2026, 12, 20, 0),
                pre_restore: true,
            },
        ];
        assert_eq!(tiers(&list, now, &tz())["ancient"], vec![Tier::Hourly]);
        assert_eq!(expired(&list, now, &tz(), 14), vec!["pre-old".to_owned()]);
    }
}
