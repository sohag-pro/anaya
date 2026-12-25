//! A small reader for iCalendar (RFC 5545) feeds: enough to pull events out of a course or
//! school calendar. It reads each VEVENT's own properties and skips anything nested in it,
//! such as alarms. Recurrence rules are not expanded, as feeds of deadlines list each one.

use laravel::time::Timestamp;
use laravel::time::civil::{Date, DateTime};
use laravel::time::tz::TimeZone;

/// When an event starts or ends: a whole day, or an instant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum When {
    Day(Date),
    At(Timestamp),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub uid: String,
    pub summary: String,
    pub description: Option<String>,
    pub location: Option<String>,
    pub start: When,
    pub end: Option<When>,
    pub sequence: i32,
    pub last_modified: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    NotACalendar,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseError::NotACalendar => f.write_str("The address did not return a calendar."),
        }
    }
}

struct Property<'a> {
    name: String,
    params: Vec<(String, String)>,
    value: &'a str,
}

impl Property<'_> {
    fn param(&self, name: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// Joins folded lines: a line that starts with a space or a tab continues the one before it.
fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(rest) = line.strip_prefix([' ', '\t'])
            && let Some(last) = lines.last_mut()
        {
            last.push_str(rest);
            continue;
        }
        if !line.is_empty() {
            lines.push(line.to_owned());
        }
    }
    lines
}

fn parse_line(line: &str) -> Option<Property<'_>> {
    // The value starts at the first colon outside a quoted parameter value.
    let mut quoted = false;
    let colon = line.char_indices().find_map(|(index, ch)| match ch {
        '"' => {
            quoted = !quoted;
            None
        }
        ':' if !quoted => Some(index),
        _ => None,
    })?;
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let mut parts = head.split(';');
    let name = parts.next()?.trim().to_ascii_uppercase();
    let params = parts
        .filter_map(|part| {
            let (key, value) = part.split_once('=')?;
            Some((key.trim().to_owned(), value.trim_matches('"').to_owned()))
        })
        .collect();
    Some(Property { name, params, value })
}

fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

fn digits(value: &str, from: usize, len: usize) -> Option<i64> {
    value.get(from..from + len)?.parse().ok()
}

fn parse_date(value: &str) -> Option<Date> {
    Date::new(
        i16::try_from(digits(value, 0, 4)?).ok()?,
        i8::try_from(digits(value, 4, 2)?).ok()?,
        i8::try_from(digits(value, 6, 2)?).ok()?,
    )
    .ok()
}

/// Reads DTSTART or DTEND. A floating time, with no `Z` and no TZID, is read in the feed's timezone.
fn parse_when(property: &Property<'_>, fallback: &TimeZone) -> Option<When> {
    let value = property.value.trim();
    let date = parse_date(value)?;
    if property
        .param("VALUE")
        .is_some_and(|kind| kind.eq_ignore_ascii_case("DATE"))
        || value.len() == 8
    {
        return Some(When::Day(date));
    }
    let time = value.get(8..)?.strip_prefix('T')?;
    let hour = i8::try_from(digits(time, 0, 2)?).ok()?;
    let minute = i8::try_from(digits(time, 2, 2)?).ok()?;
    let second = i8::try_from(digits(time, 4, 2).unwrap_or(0)).ok()?;
    let civil: DateTime = date.at(hour, minute, second.min(59), 0);
    let zone = if time.ends_with('Z') {
        TimeZone::UTC
    } else {
        property
            .param("TZID")
            .and_then(|name| TimeZone::get(name).ok())
            .unwrap_or_else(|| fallback.clone())
    };
    civil
        .to_zoned_datetime(zone)
        .ok()
        .map(|zoned| When::At(zoned.timestamp()))
}

#[derive(Default)]
struct Draft {
    uid: Option<String>,
    summary: Option<String>,
    description: Option<String>,
    location: Option<String>,
    start: Option<When>,
    end: Option<When>,
    sequence: i32,
    last_modified: Option<String>,
}

fn non_empty(value: String) -> Option<String> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Reads every event with a UID and a start. `fallback` is the timezone for floating times.
pub fn parse(text: &str, fallback: &TimeZone) -> Result<Vec<Event>, ParseError> {
    let lines = unfold(text.trim_start_matches('\u{feff}'));
    if !lines
        .iter()
        .any(|line| line.trim().eq_ignore_ascii_case("BEGIN:VCALENDAR"))
    {
        return Err(ParseError::NotACalendar);
    }

    let mut events = Vec::new();
    let mut draft: Option<Draft> = None;
    // How deep inside the current VEVENT we are: 0 is the event itself, more is a nested block.
    let mut depth = 0usize;
    for line in &lines {
        let Some(property) = parse_line(line) else { continue };
        let value = property.value.trim();
        match property.name.as_str() {
            "BEGIN" if value.eq_ignore_ascii_case("VEVENT") && draft.is_none() => {
                draft = Some(Draft::default());
                depth = 0;
            }
            "BEGIN" if draft.is_some() => depth += 1,
            "END" if draft.is_some() && depth > 0 => depth -= 1,
            "END" if value.eq_ignore_ascii_case("VEVENT") => {
                if let Some(done) = draft.take()
                    && let (Some(uid), Some(start)) = (done.uid, done.start)
                {
                    events.push(Event {
                        uid,
                        summary: done.summary.unwrap_or_default(),
                        description: done.description,
                        location: done.location,
                        start,
                        end: done.end,
                        sequence: done.sequence,
                        last_modified: done.last_modified,
                    });
                }
            }
            name if depth == 0 => {
                let Some(event) = draft.as_mut() else { continue };
                match name {
                    "UID" => event.uid = non_empty(value.to_owned()),
                    "SUMMARY" => event.summary = non_empty(unescape(property.value)),
                    "DESCRIPTION" => event.description = non_empty(unescape(property.value)),
                    "LOCATION" => event.location = non_empty(unescape(property.value)),
                    "DTSTART" => event.start = parse_when(&property, fallback),
                    "DTEND" => event.end = parse_when(&property, fallback),
                    "SEQUENCE" => event.sequence = value.parse().unwrap_or(0),
                    "LAST-MODIFIED" => event.last_modified = non_empty(value.to_owned()),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn la() -> TimeZone {
        TimeZone::get("America/Los_Angeles").unwrap()
    }

    #[test]
    fn it_reads_timed_all_day_and_zoned_events() {
        let text = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:a@example\r\nSUMMARY:Essay 2 - due\r\nDTSTART:20270115T075900Z\r\nLOCATION:HIS 1010 Week 3\r\nSEQUENCE:2\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:b@example\r\nSUMMARY:Last day to withdraw\r\nDTSTART;VALUE=DATE:20270120\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:c@example\r\nSUMMARY:Exam\r\nDTSTART;TZID=Europe/Berlin:20270201T100000\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let events = parse(text, &la()).unwrap();
        assert_eq!(events.len(), 3);
        assert_eq!(events[0].summary, "Essay 2 - due");
        assert_eq!(events[0].start, When::At("2027-01-15T07:59:00Z".parse().unwrap()));
        assert_eq!(events[0].location.as_deref(), Some("HIS 1010 Week 3"));
        assert_eq!(events[0].sequence, 2);
        assert_eq!(events[1].start, When::Day(Date::new(2027, 1, 20).unwrap()));
        assert_eq!(events[2].start, When::At("2027-02-01T09:00:00Z".parse().unwrap()));
    }

    #[test]
    fn floating_times_use_the_feed_timezone_and_folded_lines_join() {
        let text = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:x\nSUMMARY:Graded quiz:\n  unit 4\\, part 1\nDESCRIPTION:Line one\\nLine two\nDTSTART:20270105T235900\nBEGIN:VALARM\nDESCRIPTION:Alarm text\nEND:VALARM\nEND:VEVENT\nEND:VCALENDAR";
        let events = parse(text, &la()).unwrap();
        assert_eq!(events[0].summary, "Graded quiz: unit 4, part 1");
        assert_eq!(events[0].description.as_deref(), Some("Line one\nLine two"));
        assert_eq!(events[0].start, When::At("2027-01-06T07:59:00Z".parse().unwrap()));
    }

    #[test]
    fn events_without_a_uid_or_start_are_skipped() {
        let text = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nSUMMARY:No uid\nDTSTART:20270105T235900Z\nEND:VEVENT\nBEGIN:VEVENT\nUID:no-start\nEND:VEVENT\nEND:VCALENDAR";
        assert!(parse(text, &la()).unwrap().is_empty());
    }

    #[test]
    fn a_page_that_is_not_a_calendar_is_rejected() {
        assert_eq!(parse("<html>Sign in</html>", &la()), Err(ParseError::NotACalendar));
    }
}
