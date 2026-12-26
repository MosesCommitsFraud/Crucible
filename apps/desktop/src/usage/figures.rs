//! How the page writes money, tokens, shares and times.

use crucible_kit::Texts;
use crucible_proto::Time;
use rune::LocalTime;

use super::range::Days;
use super::{DAY, HOUR, MINUTE, Period, Shown};

/// Dollars, as the language writes them.
pub fn money(value: f64, texts: &Texts) -> String {
    let cents = (value * 100.0).round() as u64;
    let said = format!("{}{}{:02}", grouped(cents / 100, texts), texts.decimal_point, cents % 100);
    texts.money.replacen("{}", &said, 1)
}

/// With a sign between the thousands.
pub fn grouped(number: u64, texts: &Texts) -> String {
    texts.grouped(number)
}

/// A number of tokens in its largest unit, with three digits at most: 1.25M, 13.3M, 640K.
pub fn count(number: u64, texts: &Texts) -> String {
    if number < 1000 {
        return number.to_string();
    }
    let units = [texts.thousands, texts.millions, texts.billions];
    let (mut scaled, mut unit) = (number as f64 / 1000.0, 0);
    let mut said = three_digits(scaled);
    // The unit is chosen after rounding, so that nothing reads 1000K.
    while said.len() > 3 && !said.contains('.') && unit + 1 < units.len() {
        (scaled, unit) = (scaled / 1000.0, unit + 1);
        said = three_digits(scaled);
    }
    format!("{}{}", said.replace('.', texts.decimal_point), units[unit])
}

fn three_digits(value: f64) -> String {
    let digits = if value >= 100.0 {
        0
    } else if value >= 10.0 {
        1
    } else {
        2
    };
    let said = format!("{value:.digits$}");
    match said.split_once('.') {
        Some((whole, rest)) if rest.bytes().all(|it| it == b'0') => whole.to_owned(),
        _ => said,
    }
}

/// A share of a whole. What is there is never nothing, and what is not all of it never all.
pub fn share(part: f64, texts: &Texts) -> String {
    let percent = part * 100.0;
    let (sign, value) = match percent {
        it if it > 0.0 && it < 0.1 => ("<", 0.1),
        it if it < 100.0 && it > 99.9 => (">", 99.9),
        it => ("", it),
    };
    let said = format!("{value:.1}").replace('.', texts.decimal_point);
    format!("{sign}{said}{}", texts.percent)
}

/// A share in whole percent.
pub fn whole_percent(percent: f64, texts: &Texts) -> String {
    format!("{}{}", percent.round(), texts.percent)
}

/// How long from now: "3d 17h", "2h 59m", "5m".
pub fn span(time: Time, texts: &Texts) -> String {
    let (days, hours, minutes) = (time / DAY, time % DAY / HOUR, time % HOUR / MINUTE);
    let (d, h, m) = (texts.days_short, texts.hours_short, texts.minutes_short);
    match (days, hours, minutes) {
        (0, 0, minutes) => format!("{}{m}", minutes.max(1)),
        (0, hours, 0) => format!("{hours}{h}"),
        (0, hours, minutes) => format!("{hours}{h} {minutes}{m}"),
        (days, 0, _) => format!("{days}{d}"),
        (days, hours, _) => format!("{days}{d} {hours}{h}"),
    }
}

/// The hours or days the chart and the breakdown go through, on the clock of the user.
#[derive(Clone, Copy, Debug)]
pub struct Slots {
    /// Hours that end now, else days of the calendar.
    pub hours: bool,
    pub count: usize,
    /// When the first hour begins, or the number of the first day.
    first: i64,
    /// The hours are those of one day, and not the last ones.
    one_day: bool,
    now: Time,
    zone: fn(i64) -> LocalTime,
}

impl Slots {
    pub fn of(period: Period, now: Time) -> Self {
        Self::in_zone(period, now, LocalTime::at)
    }

    /// The days of the user's own, or else the period.
    pub fn shown(shown: &Shown, now: Time) -> Self {
        shown.days.map_or_else(|| Self::of(shown.period, now), |it| Self::between(it, now, LocalTime::at))
    }

    /// One day alone goes through its hours.
    pub fn between([from, to]: Days, now: Time, zone: fn(i64) -> LocalTime) -> Self {
        if from < to {
            return Self {
                hours: false,
                count: (to + 1 - from) as usize,
                first: from,
                one_day: false,
                now,
                zone,
            };
        }
        let midnight = from * DAY as i64;
        // The clock may be another one there than at the first guess.
        let moved = |at: i64| midnight - i64::from(zone(at).offset) * 1000;
        Self { hours: true, count: 24, first: moved(moved(midnight)), one_day: true, now, zone }
    }

    /// The first and the last day.
    pub fn days(&self) -> Days {
        if self.hours {
            let last = if self.one_day { self.begin(0) } else { self.now };
            [day(self.begin(0), self.zone), day(last, self.zone)]
        } else {
            [self.first, self.first + self.count as i64 - 1]
        }
    }

    pub fn in_zone(period: Period, now: Time, zone: fn(i64) -> LocalTime) -> Self {
        let (hours, count) = match period {
            Period::Day => (true, 24),
            Period::Week => (false, 7),
            Period::Month => (false, 30),
            Period::Quarter => (false, 90),
        };
        let first = if hours { (now - now % MINUTE) as i64 - DAY as i64 } else { day(now, zone) + 1 - count };
        Self { hours, count: count as usize, first, one_day: false, now, zone }
    }

    /// Which of them something was in.
    pub fn place(&self, at: Time) -> Option<usize> {
        if at > self.now || self.one_day && day(at, self.zone) != self.days()[0] {
            return None;
        }
        let slot = if self.hours {
            let since = at as i64 - self.first;
            // The minute that runs belongs to the last hour.
            since.div_euclid(HOUR as i64).min(self.count as i64 - 1)
        } else {
            day(at, self.zone) - self.first
        };
        usize::try_from(slot).ok().filter(|it| *it < self.count)
    }

    pub fn name(&self, slot: usize, texts: &Texts) -> String {
        if self.hours { self.hour(self.begin(slot), texts) } else { date(self.first + slot as i64, texts) }
    }

    /// The same where it stands alone, so an hour says whether it was today.
    pub fn whole_name(&self, slot: usize, texts: &Texts) -> String {
        if !self.hours {
            return self.name(slot, texts);
        }
        let begin = self.begin(slot);
        if self.one_day {
            return format!("{}, {}", date(self.days()[0], texts), self.hour(begin, texts));
        }
        let words = if day(begin, self.zone) == day(self.now, self.zone) {
            texts.hour_today
        } else {
            texts.hour_yesterday
        };
        words.replacen("{}", &self.hour(begin, texts), 1)
    }

    /// From when to when all of them are.
    pub fn whole(&self, texts: &Texts) -> String {
        if !self.hours || self.one_day {
            return named_days(self.days(), texts);
        }
        let end = |time: Time| format!("{}, {}", date(day(time, self.zone), texts), self.hour(time, texts));
        let (from, to) = (end(self.begin(0)), end(self.now));
        texts.from_to.replacen("{}", &from, 1).replacen("{}", &to, 1)
    }

    fn begin(&self, slot: usize) -> Time {
        (self.first + slot as i64 * HOUR as i64) as Time
    }

    fn hour(&self, at: Time, texts: &Texts) -> String {
        clock((self.zone)(at as i64).hour, texts)
    }
}

fn date(day: i64, texts: &Texts) -> String {
    let date = LocalTime::at_offset(day * DAY as i64, 0);
    let month = texts.months_short.split(' ').nth(date.month as usize - 1).unwrap_or_default();
    texts.day_and_month.replace("{d}", &date.day.to_string()).replace("{m}", month)
}

/// From the first to the last day.
pub fn named_days([from, to]: Days, texts: &Texts) -> String {
    if from == to {
        return date(from, texts);
    }
    texts.from_to.replacen("{}", &date(from, texts), 1).replacen("{}", &date(to, texts), 1)
}

/// An hour, as the language names it.
fn clock(hour: u32, texts: &Texts) -> String {
    match texts.half_days.split_once(' ') {
        Some((am, pm)) => {
            let twelve = if hour.is_multiple_of(12) { 12 } else { hour % 12 };
            format!("{twelve} {}", if hour < 12 { am } else { pm })
        }
        None => format!("{hour:02}:00"),
    }
}

/// Days since 1970 on this clock.
pub fn day(at: Time, zone: fn(i64) -> LocalTime) -> i64 {
    (at as i64 / 1000 + i64::from(zone(at as i64).offset)).div_euclid(24 * 3600)
}

#[cfg(test)]
mod tests {
    use crucible_kit::{ENGLISH, GERMAN};

    use super::*;

    #[test]
    fn money_tokens_and_shares_are_written_as_the_language_does() {
        assert_eq!(money(39.214, &ENGLISH), "$39.21");
        assert_eq!(money(39.216, &GERMAN), "39,22 $");
        assert_eq!(money(1234.5, &ENGLISH), "$1,234.50");
        assert_eq!(money(1234.5, &GERMAN), "1.234,50 $");
        assert_eq!(money(0.0, &ENGLISH), "$0.00");
        assert_eq!(count(950, &ENGLISH), "950");
        assert_eq!(count(12_440, &ENGLISH), "12.4K");
        assert_eq!(count(1_240, &GERMAN), "1,24 Tsd.");
        assert_eq!(count(48_900_000, &ENGLISH), "48.9M");
        assert_eq!(count(24_000_000, &ENGLISH), "24M");
        assert_eq!(count(640_400, &ENGLISH), "640K");
        assert_eq!(count(999_900, &ENGLISH), "1M");
        assert_eq!(count(2_300_000_000, &GERMAN), "2,30 Mrd.");
        assert_eq!(share(0.675, &ENGLISH), "67.5%");
        assert_eq!(share(0.675, &GERMAN), "67,5 %");
        assert_eq!(share(0.00001, &ENGLISH), "<0.1%");
        assert_eq!(share(0.99999, &ENGLISH), ">99.9%");
        assert_eq!((share(0.0, &ENGLISH), share(1.0, &ENGLISH)), ("0.0%".into(), "100.0%".into()));
    }

    #[test]
    fn a_time_to_come_is_said_with_its_two_largest_units() {
        assert_eq!(span(3 * DAY + 17 * HOUR + 5 * MINUTE, &ENGLISH), "3d 17h");
        assert_eq!(span(2 * HOUR + 59 * MINUTE, &ENGLISH), "2h 59m");
        assert_eq!(span(5 * MINUTE, &ENGLISH), "5m");
        assert_eq!(span(2 * HOUR, &GERMAN), "2 Std.");
        assert_eq!(span(4 * DAY, &GERMAN), "4 T.");
    }

    #[test]
    fn days_of_ones_own_are_all_there_and_one_goes_by_its_hours() {
        // The first of March 2026, nine o'clock in the morning.
        let now = 1_772_355_600_000;
        let zone = |it| LocalTime::at_offset(it, 3600);
        let today = day(now, zone);
        let some = Slots::between([today - 20, today - 18], now, zone);
        assert_eq!((some.count, some.hours, some.days()), (3, false, [today - 20, today - 18]));
        assert_eq!(some.whole(&ENGLISH), "Feb 9 to Feb 11");
        assert_eq!((some.place(now - 18 * DAY), some.place(now - 17 * DAY)), (Some(2), None));
        let one = Slots::between([today - 1, today - 1], now, zone);
        assert_eq!((one.count, one.hours, one.days()), (24, true, [today - 1, today - 1]));
        assert_eq!((one.whole(&GERMAN), one.name(0, &GERMAN)), ("28. Feb.".into(), "00:00".into()));
        assert_eq!(one.whole_name(10, &ENGLISH), "Feb 28, 10 AM");
        // Ten o'clock on this clock.
        assert_eq!((one.place(now - DAY), one.place(now)), (Some(10), None));
    }

    #[test]
    fn days_are_those_of_the_calendar_and_hours_end_now() {
        // The first of March 2026, nine o'clock in the morning.
        let now = 1_772_355_600_000;
        let zone = |it| LocalTime::at_offset(it, 0);
        let week = Slots::in_zone(Period::Week, now, zone);
        assert_eq!((week.name(0, &ENGLISH), week.name(6, &GERMAN)), ("Feb 23".into(), "1. März".into()));
        assert_eq!(week.whole(&ENGLISH), "Feb 23 to Mar 1");
        assert_eq!(week.place(now), Some(6));
        assert_eq!(week.place(now - 10 * HOUR), Some(5), "ten hours ago was yesterday");
        assert_eq!((week.place(now - 7 * DAY), week.place(now + 1)), (None, None));
        let day = Slots::in_zone(Period::Day, now, zone);
        assert_eq!((day.name(0, &ENGLISH), day.name(23, &GERMAN)), ("9 AM".into(), "08:00".into()));
        assert_eq!(day.whole_name(23, &ENGLISH), "8 AM today");
        assert_eq!(day.whole_name(0, &GERMAN), "gestern 09:00");
        assert_eq!((day.place(now), day.place(now - HOUR - 1)), (Some(23), Some(22)));
    }
}
