//! What the answers of all servers are read with.

use crucible_proto::{Failure, FailureKind, Label, LineRemark, Time};
use serde_json::Value;

/// Nobody reads more than this of one text here, and it is sent to a window.
pub const LONGEST: usize = 60_000;

pub fn list(said: &Value) -> &[Value] {
    said.as_array().map_or(&[], Vec::as_slice)
}

pub fn text(said: &Value) -> String {
    said.as_str().unwrap_or_default().to_owned()
}

/// A text somebody wrote, which may be of any length.
pub fn long(said: &Value) -> String {
    said.as_str().unwrap_or_default().chars().take(LONGEST).collect()
}

/// This field of each entry, such as the names of people.
pub fn each(said: &Value, field: &str) -> Vec<String> {
    list(said).iter().filter_map(|it| it[field].as_str()).map(str::to_owned).collect()
}

/// A label, whose name is in the field `name`. Not every server puts a `#` before the colour.
pub fn label(said: &Value, name: &str) -> Option<Label> {
    let color = said["color"].as_str().map(|it| it.trim_start_matches('#'));
    Some(Label {
        name: said[name].as_str()?.to_owned(),
        color: color.and_then(|it| u32::from_str_radix(it, 16).ok()),
        about: text(&said["description"]),
    })
}

pub fn failed(said: impl Into<String>) -> Failure {
    Failure::new(FailureKind::Internal, said)
}

/// A moment as servers write it, such as `2026-12-20T09:03:12.250+01:00`, in milliseconds since 1970.
pub fn instant(said: &Value) -> Option<Time> {
    let (day, time) = said.as_str()?.split_once('T')?;
    let mut day = day.split('-').map(str::parse::<i64>);
    let (year, month, date) = (day.next()?.ok()?, day.next()?.ok()?, day.next()?.ok()?);
    let ends = time.find(['Z', '+', '-'])?;
    let (time, zone) = time.split_at(ends);
    let mut time = time.split(':');
    let (hour, minute) = (time.next()?.parse::<i64>().ok()?, time.next()?.parse::<i64>().ok()?);
    let second = time.next().unwrap_or("0").split('.').next()?.parse::<i64>().ok()?;
    let ahead = match zone {
        "Z" => 0,
        zone => {
            let digits: String = zone[1..].chars().filter(char::is_ascii_digit).collect();
            let digits = digits.parse::<i64>().ok()?;
            let minutes = digits / 100 * 60 + digits % 100;
            if zone.starts_with('-') { -minutes } else { minutes }
        }
    };
    if !(1..=12).contains(&month) || !(1..=31).contains(&date) {
        return None;
    }
    // Days since 1970 of a date in the Gregorian calendar, after Howard Hinnant's `days_from_civil`.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + date - 1;
    let of_era = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    let days = era * 146_097 + of_era - 719_468;
    let seconds = days * 86_400 + hour * 3600 + (minute - ahead) * 60 + second;
    Time::try_from(seconds * 1000).ok()
}

/// A name as one part of an address, its slashes included.
pub fn part(name: &str) -> String {
    let safe = |it: u8| it.is_ascii_alphanumeric() || b"-._~".contains(&it);
    name.bytes().map(|it| if safe(it) { (it as char).to_string() } else { format!("%{it:02X}") }).collect()
}

/// The end of an address that says what is wanted.
pub fn query(wanted: &[(&str, &str)]) -> String {
    let wanted = wanted.iter().filter(|it| !it.1.is_empty());
    wanted.map(|(name, value)| format!("{name}={}", part(value))).collect::<Vec<_>>().join("&")
}

/// The title without the words that make a draft of it.
pub fn finished<'a>(title: &'a str, drafts: &[&str]) -> &'a str {
    let mut title = title.trim();
    loop {
        let starts = |it: &&&str| title.get(..it.len()).is_some_and(|start| start.eq_ignore_ascii_case(it));
        match drafts.iter().find(starts) {
            Some(it) => title = title[it.len()..].trim_start(),
            None => return title,
        }
    }
}

/// A remark on several lines, where the server hangs it on the last of them: it says itself where they begin.
pub fn spoken(remark: &LineRemark) -> String {
    if remark.from < remark.to {
        format!("L{}-L{}: {}", remark.from, remark.to, remark.text)
    } else {
        remark.text.clone()
    }
}

/// How many lines of a log go to the window, the last ones.
const LOG_LINES: usize = 400;

/// A log as it is read, without the signs that colour a terminal or write over a line.
pub fn log(said: &str) -> String {
    let lines: Vec<String> = said.lines().map(line).collect();
    lines[lines.len().saturating_sub(LOG_LINES)..].join("\n")
}

fn line(said: &str) -> String {
    let mut line = String::with_capacity(said.len());
    let mut chars = said.trim_end_matches('\r').chars();
    while let Some(it) = chars.next() {
        match it {
            // Up to and with the letter that ends it.
            '\u{1b}' => drop(chars.by_ref().find(char::is_ascii_alphabetic)),
            '\r' => line.clear(),
            _ => line.push(it),
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_moment_counts_from_1970_wherever_it_was_written() {
        let read = |it: &str| instant(&json!(it));
        assert_eq!(read("1970-01-02T00:00:07Z"), Some(86_407_000));
        assert_eq!(read("2026-12-20T09:03:12.250Z"), Some(1_797_757_392_000));
        assert_eq!(read("2026-12-20T10:03:12+01:00"), read("2026-12-20T09:03:12Z"));
        assert_eq!(read("2026-12-20T03:33:12.1-0530"), read("2026-12-20T09:03:12Z"));
        for none in ["", "yesterday", "2026-13-20T09:03:12Z", "2026-12-20"] {
            assert_eq!(read(none), None, "{none}");
        }
        assert_eq!(instant(&Value::Null), None);
    }

    #[test]
    fn names_are_safe_in_an_address() {
        assert_eq!(part("team/über b"), "team%2F%C3%BCber%20b");
        assert_eq!(query(&[("state", "open"), ("search", ""), ("q", "a&b")]), "state=open&q=a%26b");
    }

    #[test]
    fn a_title_loses_all_that_makes_a_draft() {
        assert_eq!(finished(" wip: [WIP] Fix it", &["WIP:", "[WIP]"]), "Fix it");
        assert_eq!(finished("Wipe the disk", &["WIP:"]), "Wipe the disk");
    }

    #[test]
    fn a_log_has_no_signs_for_a_terminal() {
        assert_eq!(log("\u{1b}[32;1mok\u{1b}[0m\r\n10%\r100%\nend"), "ok\n100%\nend");
        let many: Vec<String> = (0..1000).map(|it| it.to_string()).collect();
        assert!(log(&many.join("\n")).starts_with("600\n"));
    }
}
