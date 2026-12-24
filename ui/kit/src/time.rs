//! How long something took and when it was.

use rune::LocalTime;

use crate::Texts;

const SECOND: u64 = 1000;

/// How long something took: "840ms", "3.2s", "2m 14s", "1h 2m 5s".
pub fn duration(texts: &Texts, took: u64) -> String {
    let (h, m, s) = (texts.hours_short, texts.minutes_short, texts.seconds_short);
    if took < SECOND {
        return format!("{}{}", took.max(1), texts.milliseconds_short);
    }
    if took < 10 * SECOND {
        let tenths = (took + 50) / 100;
        let rest = match tenths % 10 {
            0 => String::new(),
            rest => format!("{}{rest}", texts.decimal_point),
        };
        return format!("{}{rest}{s}", tenths / 10);
    }
    // Rounded before the unit is chosen, so that 59.5 seconds are no "60s".
    let seconds = (took + SECOND / 2) / SECOND;
    let (hours, minutes, seconds) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    let parts = [(hours, h, hours > 0), (minutes, m, minutes > 0), (seconds, s, seconds > 0 || minutes > 0)];
    let parts = parts.into_iter().filter(|it| it.2).map(|(count, unit, _)| format!("{count}{unit}"));
    parts.collect::<Vec<_>>().join(" ")
}

/// How long something under way has lasted: "1s", "8s", "2m 14s". Only whole seconds, since it is drawn anew once a
/// second, and tenths would stand still in between.
pub fn so_far(texts: &Texts, took: u64) -> String {
    duration(texts, (took / SECOND).max(1) * SECOND)
}

/// When something was or will be, on the clock of the user: the time for today, else with the day before it.
pub fn clock(texts: &Texts, at: u64, now: u64) -> String {
    clock_in(texts, at, now, LocalTime::at)
}

fn clock_in(texts: &Texts, at: u64, now: u64, zone: fn(i64) -> LocalTime) -> String {
    let read = |time: u64| zone(i64::try_from(time).unwrap_or(i64::MAX));
    // Days since 1970 on this clock.
    let day = |time: u64, read: LocalTime| {
        (i64::try_from(time / SECOND).unwrap_or(i64::MAX) + i64::from(read.offset)).div_euclid(24 * 3600)
    };
    let (then, today) = (read(at), read(now));
    let time = on_the_clock(texts, then.hour, then.minute);
    match day(now, today) - day(at, then) {
        0 => time,
        -1 => texts.tomorrow_at.replace("{}", &time),
        1 => texts.yesterday_at.replace("{}", &time),
        _ => {
            let form = if then.year == today.year { texts.short_date } else { texts.whole_date };
            let date = form.replace("{d}", &then.day.to_string()).replace("{m}", &then.month.to_string());
            format!("{} {time}", date.replace("{y}", &then.year.to_string()))
        }
    }
}

/// A time of day alone: "9:05 AM", or "09:05" where a day has 24 hours.
pub fn on_the_clock(texts: &Texts, hour: u32, minute: u32) -> String {
    match texts.half_days.split_once(' ') {
        Some((am, pm)) => {
            let shown = if hour.is_multiple_of(12) { 12 } else { hour % 12 };
            format!("{shown}:{minute:02} {}", if hour < 12 { am } else { pm })
        }
        None => format!("{hour:02}:{minute:02}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ENGLISH, GERMAN};

    #[test]
    fn times_are_short_to_read() {
        let of = |took| (duration(&ENGLISH, took), duration(&GERMAN, took));
        assert_eq!(of(840), ("840ms".into(), "840 ms".into()));
        assert_eq!(of(3_240), ("3.2s".into(), "3,2 s".into()));
        assert_eq!(of(3_000).0, "3s");
        assert_eq!(of(59_600).0, "1m 0s");
        assert_eq!(of(134_000), ("2m 14s".into(), "2 Min. 14 s".into()));
        assert_eq!(of(3_600_000).0, "1h");
        assert_eq!(of(3_725_000), ("1h 2m 5s".into(), "1 Std. 2 Min. 5 s".into()));
    }

    #[test]
    fn what_goes_on_counts_whole_seconds() {
        let of = |took| so_far(&ENGLISH, took);
        assert_eq!([0, 840, 1_900, 7_900, 8_900, 9_990].map(of), ["1s", "1s", "1s", "7s", "8s", "9s"]);
        assert_eq!([10_900, 59_900, 134_600].map(of), ["10s", "59s", "2m 14s"]);
        assert_eq!(so_far(&GERMAN, 7_900), "7 s");
    }

    #[test]
    fn a_time_says_its_day_unless_it_is_today() {
        const HOUR: u64 = 3_600_000;
        // The first of March 2026, nine o'clock.
        let now = 1_772_355_600_000;
        let of = |ago: u64| {
            let at = now - ago * HOUR + 4 * 60_000;
            [&ENGLISH, &GERMAN].map(|it| clock_in(it, at, now, |it| LocalTime::at_offset(it, 0)))
        };
        assert_eq!(of(9), ["12:04 AM", "00:04"]);
        assert_eq!(of(11), ["yesterday at 10:04 PM", "gestern um 22:04"]);
        assert_eq!(of(45), ["2/27 12:04 PM", "27.2. 12:04"]);
        assert_eq!(of(60 * 24), ["12/31/2025 9:04 AM", "31.12.2025 09:04"]);
        let ahead =
            |hours: u64| clock_in(&ENGLISH, now + hours * HOUR, now, |it| LocalTime::at_offset(it, 0));
        assert_eq!([ahead(3), ahead(20), ahead(50)], ["12:00 PM", "tomorrow at 5:00 AM", "3/3 11:00 AM"]);
    }
}
