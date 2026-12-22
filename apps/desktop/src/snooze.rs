//! Until when a thread is out of sight: the times that are offered, and how they are said.

use crucible_kit::{Texts, on_the_clock};
use crucible_proto::{Day, Later, ThreadId, Time};
use rune::LocalTime;
use rune_kit::{DateValue, Weekday};

use crate::app::{App, Notice};

mod dialog;

pub use dialog::{Custom, dialog, labels};

const MINUTE: Time = 60_000;
const HOUR: Time = 60 * MINUTE;
const DAY: Time = 24 * HOUR;
/// The end of the year 9999: until somebody brings it back.
const FOREVER: Time = 253_402_300_799_000;

/// What the clock says at a moment. Tests have one of their own.
type Zone = fn(i64) -> LocalTime;

/// A time that is offered.
pub struct Preset {
    pub key: String,
    pub name: String,
    /// When that is on the clock, where the name does not say it.
    pub when: Option<String>,
    pub until: Time,
}

/// Those the user set, the soonest first. What would be over already is left out, and two for the same minute are one.
pub fn presets(now: Time, laters: &[Later], texts: &Texts) -> Vec<Preset> {
    presets_in(now, laters, texts, LocalTime::at)
}

fn presets_in(now: Time, laters: &[Later], texts: &Texts, zone: Zone) -> Vec<Preset> {
    let mut all: Vec<_> = laters.iter().filter_map(|it| preset_in(*it, now, texts, zone)).collect();
    all.sort_by_key(|it| it.until / MINUTE);
    all.dedup_by_key(|it| it.until / MINUTE);
    let name = texts.indefinitely.to_owned();
    all.push(Preset { key: "forever".to_owned(), name, when: None, until: FOREVER });
    all
}

/// When a thread put off like that comes back. `None` if that is over for today.
pub fn wakes(later: Later, now: Time) -> Option<Time> {
    wakes_in(later, now, LocalTime::at).map(|it| it.0)
}

/// How it is offered, unless it is over for today.
pub fn preset(later: Later, now: Time, texts: &Texts) -> Option<Preset> {
    preset_in(later, now, texts, LocalTime::at)
}

/// And how many days from now that is, for a time of the day.
fn wakes_in(later: Later, now: Time, zone: Zone) -> Option<(Time, i32)> {
    let (day, minutes) = match later {
        Later::After(minutes) => return Some((now + Time::from(minutes) * MINUTE, 0)),
        Later::At(day, minutes) => (day, minutes),
    };
    let today = day_of(now, zone);
    let ahead = match weekday(day) {
        None if day == Day::Today => 0,
        None => 1,
        // The day of today is the one in a week.
        Some(wanted) => {
            let gone = i32::from(today.weekday().num_days_from_monday());
            match (i32::from(wanted.num_days_from_monday()) - gone).rem_euclid(7) {
                0 => 7,
                ahead => ahead,
            }
        }
    };
    let day = today.add_days(ahead)?;
    let (hour, minute) = ((minutes / 60) as u8, (minutes % 60) as u8);
    // An hour that the clock leaves out that day is the one after it.
    let at = moment(day, hour, minute, zone).or_else(|| moment(day, hour + 1, minute, zone))?;
    (at > now).then_some((at, ahead))
}

fn preset_in(later: Later, now: Time, texts: &Texts, zone: Zone) -> Option<Preset> {
    let (until, ahead) = wakes_in(later, now, zone)?;
    let whole = |unit: Time, minutes: u32| {
        let unit = (unit / MINUTE) as u32;
        minutes.is_multiple_of(unit).then(|| (minutes / unit) as usize)
    };
    let (key, name, names_day) = match later {
        Later::After(minutes) => {
            let name = whole(DAY, minutes)
                .map(texts.in_whole_days)
                .or_else(|| whole(HOUR, minutes).map(texts.in_whole_hours))
                .unwrap_or_else(|| (texts.in_whole_minutes)(minutes as usize));
            (format!("after-{minutes}"), name, false)
        }
        Later::At(day, minutes) => {
            let next_week = day == Day::Monday && ahead > 1;
            let name = match (ahead, minutes / 60) {
                (0, ..12) => texts.this_morning.to_owned(),
                (0, ..17) => texts.this_afternoon.to_owned(),
                (0, _) => texts.this_evening.to_owned(),
                (1, _) => texts.tomorrow.to_owned(),
                _ if next_week => texts.next_week.to_owned(),
                (7, _) => texts.next_day.replace("{}", day_name(day, texts)),
                _ => day_name(day, texts).to_owned(),
            };
            (format!("at-{day:?}-{minutes}").to_lowercase(), name, !next_week)
        }
    };
    let when = if names_day || day_of(until, zone) == day_of(now, zone) {
        time(until, texts, zone)
    } else {
        day_time(until, texts, zone)
    };
    Some(Preset { key, name, when: Some(when), until })
}

fn weekday(day: Day) -> Option<Weekday> {
    Some(match day {
        Day::Today | Day::Tomorrow => return None,
        Day::Monday => Weekday::Monday,
        Day::Tuesday => Weekday::Tuesday,
        Day::Wednesday => Weekday::Wednesday,
        Day::Thursday => Weekday::Thursday,
        Day::Friday => Weekday::Friday,
        Day::Saturday => Weekday::Saturday,
        Day::Sunday => Weekday::Sunday,
    })
}

pub fn day_name(day: Day, texts: &Texts) -> &'static str {
    match weekday(day) {
        None if day == Day::Today => texts.today,
        None => texts.tomorrow,
        Some(it) => {
            texts.weekdays_long.split(' ').nth(usize::from(it.num_days_from_sunday())).unwrap_or_default()
        }
    }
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
    let minutes = EPOCH.days_until(day) * 24 * 60 + i64::from(hour) * 60 + i64::from(minute);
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
    use crucible_proto::Defaults;

    use super::*;

    /// Two hours ahead in summer, and one after 1:00 UTC on 25 October 2026.
    fn berlin(at: i64) -> LocalTime {
        LocalTime::at_offset(at, if at < 1_792_890_000_000 { 7200 } else { 3600 })
    }

    fn on(day: u8, hour: u8, minute: u8) -> Time {
        moment(DateValue::new(2026, 10, day).unwrap(), hour, minute, berlin).unwrap()
    }

    fn said(now: Time, texts: &Texts) -> Vec<String> {
        let all = presets_in(now, &Defaults::default().later, texts, berlin);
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
    fn the_user_says_which_times_are_offered() {
        // A Wednesday.
        let now = on(21, 10, 30);
        let said = |later| {
            let it = preset_in(later, now, &ENGLISH, berlin)?;
            Some(format!("{}, {}", it.name, it.when.unwrap_or_default()))
        };
        let said = |later| said(later).unwrap_or_else(|| "over".to_owned());
        assert_eq!(said(Later::After(90)), "In 90 minutes, 12:00 PM");
        assert_eq!(said(Later::After(2 * 24 * 60)), "In 2 days, Fri 10:30 AM");
        assert_eq!(said(Later::At(Day::Today, 9 * 60)), "over");
        assert_eq!(said(Later::At(Day::Today, 11 * 60)), "This morning, 11:00 AM");
        assert_eq!(said(Later::At(Day::Today, 13 * 60)), "This afternoon, 1:00 PM");
        assert_eq!(said(Later::At(Day::Thursday, 9 * 60)), "Tomorrow, 9:00 AM");
        assert_eq!(said(Later::At(Day::Saturday, 9 * 60)), "Saturday, 9:00 AM");
        assert_eq!(said(Later::At(Day::Wednesday, 9 * 60)), "Next Wednesday, 9:00 AM");
        assert_eq!(said(Later::At(Day::Monday, 9 * 60)), "Next week, Mon 9:00 AM");
        assert_eq!(presets_in(now, &[], &ENGLISH, berlin).len(), 1);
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
