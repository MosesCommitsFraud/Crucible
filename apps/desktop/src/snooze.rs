//! Until when a thread is out of sight: the times that are offered, and how they are said.

use crucible_kit::{Texts, on_the_clock};
use crucible_proto::{ThreadId, Time};
use rune::LocalTime;
use rune_kit::{DateValue, Weekday};

use crate::app::{App, Notice};

mod dialog;

pub use dialog::{Custom, dialog};

const MINUTE: Time = 60_000;
const HOUR: Time = 60 * MINUTE;
const DAY: Time = 24 * HOUR;
/// The end of the year 9999: until somebody brings it back.
const FOREVER: Time = 253_402_300_799_000;

/// What the clock says at a moment. Tests have one of their own.
type Zone = fn(i64) -> LocalTime;

/// A time that is offered.
pub struct Preset {
    pub key: &'static str,
    pub name: String,
    /// When that is on the clock, where the name does not say it.
    pub when: Option<String>,
    pub until: Time,
}

/// The soonest first. What would be over already is left out, and two for the same minute are one.
pub fn presets(now: Time, texts: &Texts) -> Vec<Preset> {
    presets_in(now, texts, LocalTime::at)
}

fn presets_in(now: Time, texts: &Texts, zone: Zone) -> Vec<Preset> {
    let today = day_of(now, zone);
    let gone = i32::from(today.weekday().num_days_from_monday());
    let after = |days| today.add_days(days).unwrap_or(today);
    let (tomorrow, monday) = (after(1), after(7 - gone));
    let lasting = |key, hours: Time| {
        let until = now + hours * HOUR;
        let name = (texts.in_whole_hours)(hours as usize);
        let when = if day_of(until, zone) == today {
            time(until, texts, zone)
        } else {
            day_time(until, texts, zone)
        };
        Preset { key, name, when: Some(when), until }
    };
    let at = |key, name: &str, until: Option<Time>, when: fn(Time, &Texts, Zone) -> String| {
        let until = until.filter(|it| *it > now)?;
        Some(Preset { key, name: name.to_owned(), when: Some(when(until, texts, zone)), until })
    };
    let monday_is_tomorrow = tomorrow.weekday() == Weekday::Monday;
    let mut all: Vec<_> = [lasting("hour", 1), lasting("hours", 3)]
        .into_iter()
        .chain(at("evening", texts.this_evening, moment(today, 18, 0, zone), time))
        .chain(at("tomorrow", texts.tomorrow, moment(tomorrow, 9, 0, zone), time))
        .chain(
            at("week", texts.next_week, moment(monday, 9, 0, zone), day_time).filter(|_| !monday_is_tomorrow),
        )
        .collect();
    all.sort_by_key(|it| it.until);
    all.dedup_by_key(|it| it.until / MINUTE);
    all.push(Preset { key: "forever", name: texts.indefinitely.to_owned(), when: None, until: FOREVER });
    all
}

fn local(at: Time, zone: Zone) -> LocalTime {
    zone(i64::try_from(at).unwrap_or(i64::MAX))
}

fn day_of(at: Time, zone: Zone) -> DateValue {
    let at = local(at, zone);
    let (month, day) = (u8::try_from(at.month).unwrap_or(1), u8::try_from(at.day).unwrap_or(1));
    DateValue::new(at.year, month, day).unwrap_or(EPOCH)
}

const EPOCH: DateValue = DateValue::new(1970, 1, 1).expect("this day is in the calendar");

fn time(at: Time, texts: &Texts, zone: Zone) -> String {
    let at = local(at, zone);
    on_the_clock(texts, at.hour, at.minute)
}

fn day_time(at: Time, texts: &Texts, zone: Zone) -> String {
    let day = usize::from(day_of(at, zone).weekday().num_days_from_sunday());
    let name = texts.weekdays_short.split(' ').nth(day).unwrap_or_default();
    format!("{name} {}", time(at, texts, zone))
}

/// When the clock of the user shows that. `None` for an hour that the change to summer time leaves out.
fn moment(day: DateValue, hour: u8, minute: u8, zone: Zone) -> Option<Time> {
    let minutes = i64::from(EPOCH.days_until(day)) * 24 * 60 + i64::from(hour) * 60 + i64::from(minute);
    let plain = minutes * 60_000;
    // The clock may be another one there than at the first guess.
    let moved = |at: i64| plain - i64::from(zone(at).offset) * 1000;
    let at = Time::try_from(moved(moved(plain))).ok()?;
    let shown = local(at, zone);
    let same = (shown.hour, shown.minute) == (u32::from(hour), u32::from(minute));
    (same && day_of(at, zone) == day).then_some(at)
}

/// How long a thread stays away yet, as short as a row needs it.
pub fn left(until: Time, now: Time) -> String {
    let rest = until.saturating_sub(now);
    match rest {
        _ if until >= FOREVER => "∞".to_owned(),
        0..HOUR => format!("{}m", rest.div_ceil(MINUTE).max(1)),
        HOUR..DAY => format!("{}h", rest.div_ceil(HOUR)),
        _ => format!("{}d", rest.div_ceil(DAY)),
    }
}

impl App {
    /// Out of sight until then.
    pub fn snooze(&mut self, threads: Vec<ThreadId>, until: Time) {
        let threads: Vec<_> = threads.into_iter().filter(|it| self.can_snooze(*it)).collect();
        if threads.is_empty() {
            return;
        }
        let open = self.move_on(&threads);
        for thread in &threads {
            self.run(crucible_proto::Command::Snooze { thread: *thread, until: Some(until) });
        }
        self.put_away(Notice::Snoozed(threads, open));
    }

    /// Back among the others.
    pub fn wake_thread(&self, thread: ThreadId) {
        self.run(crucible_proto::Command::Snooze { thread, until: None });
    }

    /// What works, waits or is done with is not put off.
    pub fn can_snooze(&self, thread: ThreadId) -> bool {
        let Some(it) = self.state.threads.get(&thread) else { return false };
        it.state == crucible_proto::ThreadState::Active
            && self.state.active_turn(thread).is_none()
            && self.state.requests_of(thread).next().is_none()
    }
}

#[cfg(test)]
mod tests {
    use crucible_kit::{ENGLISH, GERMAN};

    use super::*;

    /// Two hours ahead in summer, and one after 1:00 UTC on 25 October 2026.
    fn berlin(at: i64) -> LocalTime {
        LocalTime::at_offset(at, if at < 1_792_890_000_000 { 7200 } else { 3600 })
    }

    fn on(day: u8, hour: u8, minute: u8) -> Time {
        moment(DateValue::new(2026, 10, day).unwrap(), hour, minute, berlin).unwrap()
    }

    fn said(now: Time, texts: &Texts) -> Vec<String> {
        let all = presets_in(now, texts, berlin);
        all.into_iter()
            .map(|it| [Some(it.name), it.when].into_iter().flatten().collect::<Vec<_>>().join(", "))
            .collect()
    }

    #[test]
    fn times_are_offered_that_are_still_to_come() {
        // A Wednesday.
        assert_eq!(
            said(on(21, 10, 30), &ENGLISH),
            [
                "In 1 hour, 11:30 AM",
                "In 3 hours, 1:30 PM",
                "This evening, 6:00 PM",
                "Tomorrow, 9:00 AM",
                "Next week, Mon 9:00 AM",
                "Indefinitely"
            ]
        );
        assert_eq!(
            said(on(21, 22, 0), &GERMAN),
            [
                "In 1 Stunde, 23:00",
                "In 3 Stunden, Do 01:00",
                "Morgen, 09:00",
                "Nächste Woche, Mo 09:00",
                "Unbegrenzt"
            ]
        );
        // On a Sunday, Monday is tomorrow. Three hours after 15:00 is the evening.
        let sunday = said(on(18, 15, 0), &ENGLISH);
        assert_eq!(
            sunday,
            ["In 1 hour, 4:00 PM", "In 3 hours, 6:00 PM", "Tomorrow, 9:00 AM", "Indefinitely"]
        );
    }

    #[test]
    fn the_clock_may_change_until_then() {
        let night = on(25, 9, 0) - on(24, 9, 0);
        assert_eq!(night, 25 * HOUR);
        // In a night that skips an hour, that hour is no time.
        let spring = |at: i64| LocalTime::at_offset(at, if at < 1_774_746_000_000 { 3600 } else { 7200 });
        let day = DateValue::new(2026, 3, 29).unwrap();
        assert!(moment(day, 2, 30, spring).is_none());
        assert!(moment(day, 3, 30, spring).is_some());
    }

    #[test]
    fn what_is_left_is_rounded_up() {
        let of = |rest| left(1000 + rest, 1000);
        assert_eq!(
            [of(0), of(61_000), of(HOUR), of(HOUR + 1), of(DAY), of(DAY + 1)],
            ["1m", "2m", "1h", "2h", "1d", "2d"]
        );
        assert_eq!(left(FOREVER, 1000), "∞");
    }
}
