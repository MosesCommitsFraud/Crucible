//! How what is left of the long windows of a kind of agent went, and how it goes on at the same pace. What was is
//! what the agents said in their turns; between two of these times nothing is known, so a straight line joins them.

use std::collections::BTreeMap;

use crucible_proto::{Limit, Time};

use super::limits::{self, left};
use super::{Computer, DAY, HOUR};
use crate::app::App;

/// How far it looks back and ahead.
pub const BEFORE: Time = 3 * DAY;
pub const AFTER: Time = 4 * DAY;
/// Earlier in a window its pace says nothing.
const EARLY: f64 = 0.1;
/// The end of the same window may be said a little differently each time.
const LOOSE: Time = HOUR;

/// What an account said of its window at a time.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Said {
    at: Time,
    /// In percent.
    left: f64,
    resets: Option<Time>,
}

/// A time and what was left then, in percent. Two at the same time are a step.
type Point = (Time, f64);

/// All accounts of one kind of agent together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Course {
    pub provider: String,
    pub was: Vec<Point>,
    /// Empty where no pace is known.
    pub will: Vec<Point>,
    pub left: f64,
    /// When something comes back, and how much of the whole.
    pub back: Vec<Point>,
    /// When nothing is left at this pace, if that is before anything comes back.
    pub out: Option<Time>,
}

/// What one account had left, and will have.
struct Account {
    was: Vec<Point>,
    will: Vec<Point>,
    back: Option<Point>,
    paced: bool,
}

fn account(said: &[Said], length: Time, now: Time) -> Option<Account> {
    let last = *said.last()?;
    let begin = |it: &Said| it.resets.map(|it| it.saturating_sub(length));
    let mut was = Vec::new();
    // A window begins whole.
    was.extend(begin(&said[0]).filter(|it| *it < said[0].at).map(|it| (it, 100.0)));
    for (at, it) in said.iter().enumerate() {
        if let Some(before) = at.checked_sub(1).map(|it| said[it])
            && let Some(begin) = begin(it).filter(|it| *it + LOOSE > before.at && *it < now)
            && before.resets.zip(it.resets).is_some_and(|(one, other)| other > one + LOOSE)
        {
            let over = before.resets.unwrap_or(begin).min(begin).clamp(before.at, it.at);
            was.extend([(over, before.left), (over, 100.0), (begin.clamp(over, it.at), 100.0)]);
        }
        was.push((it.at, it.left));
    }
    let over = last.resets.filter(|it| *it <= now);
    if let Some(over) = over {
        was.extend([(over.max(last.at), last.left), (over.max(last.at), 100.0)]);
    }
    let left = if over.is_some() { 100.0 } else { last.left };
    was.push((now, left));

    let resets = last.resets.filter(|it| *it > now);
    let gone = begin(&last).filter(|_| resets.is_some()).map_or(0, |it| now.saturating_sub(it));
    let paced = gone as f64 >= EARLY * length as f64;
    let pace = if paced { (100.0 - left) / gone as f64 } else { 0.0 };
    let end = now + AFTER;
    let falls = |will: &mut Vec<Point>, from: Time, left: f64, to: Time| {
        will.push((from, left));
        let empty = (left / pace).ceil();
        if pace > 0.0 && empty < (to - from) as f64 {
            will.extend([(from + empty as Time, 0.0), (to, 0.0)]);
        } else {
            will.push((to, left - pace * (to - from) as f64));
        }
    };
    let mut will = Vec::new();
    match resets.filter(|it| *it < end) {
        Some(resets) => {
            falls(&mut will, now, left, resets);
            falls(&mut will, resets, 100.0, end);
        }
        None => falls(&mut will, now, left, end),
    }
    let back = resets.zip(at(&will, resets.unwrap_or(end), false)).map(|(it, left)| (it, 100.0 - left));
    Some(Account { was, will, back, paced })
}

/// What was left at a time, before or after a step there.
fn at(points: &[Point], time: Time, after: bool) -> Option<f64> {
    let (first, last) = (points.first()?, points.last()?);
    if time < first.0 {
        return None;
    }
    if time >= last.0 {
        return Some(if after { last.1 } else { points.iter().find(|it| it.0 >= time).unwrap_or(last).1 });
    }
    if after {
        let next = points.iter().position(|it| it.0 > time)?;
        return Some(between(points[next - 1], points[next], time));
    }
    let next = points.iter().position(|it| it.0 >= time)?;
    Some(if next == 0 { points[0].1 } else { between(points[next - 1], points[next], time) })
}

fn between(one: Point, other: Point, time: Time) -> f64 {
    let whole = other.0.saturating_sub(one.0);
    if whole == 0 { other.1 } else { one.1 + (other.1 - one.1) * (time - one.0) as f64 / whole as f64 }
}

/// What all of them have left on average, as far as that is known.
fn together(all: &[&[Point]], from: Time, to: Time) -> Vec<Point> {
    let mut times: Vec<Time> = all.iter().flat_map(|it| it.iter().map(|it| it.0)).collect();
    times.extend([from, to]);
    times.retain(|it| (from..=to).contains(it));
    times.sort_unstable();
    times.dedup();
    let mut points: Vec<Point> = Vec::new();
    for time in times {
        let mean = |after: bool| {
            let known: Vec<f64> = all.iter().filter_map(|it| at(it, time, after)).collect();
            (!known.is_empty()).then(|| known.iter().sum::<f64>() / known.len() as f64)
        };
        let (Some(before), Some(after)) = (mean(false), mean(true)) else { continue };
        points.push((time, before));
        if (before - after).abs() > 0.01 {
            points.push((time, after));
        }
    }
    points
}

fn course(provider: &str, accounts: &[(Vec<Said>, Time)], now: Time) -> Option<Course> {
    let all: Vec<_> = accounts.iter().filter_map(|(said, length)| account(said, *length, now)).collect();
    if all.is_empty() {
        return None;
    }
    let count = all.len() as f64;
    let was: Vec<&[Point]> = all.iter().map(|it| it.was.as_slice()).collect();
    let was = together(&was, now.saturating_sub(BEFORE), now);
    let left = was.last()?.1;
    let paced = all.iter().any(|it| it.paced);
    let will: Vec<&[Point]> = all.iter().map(|it| it.will.as_slice()).collect();
    let will = if paced { together(&will, now, now + AFTER) } else { Vec::new() };
    let mut back: Vec<Point> =
        all.iter().filter_map(|it| it.back).map(|(it, much)| (it, much / count)).collect();
    back.sort_by_key(|it| it.0);
    back.retain(|it| it.1 >= 0.5);
    let empty = will.iter().find(|it| it.1 <= 0.01).map(|it| it.0);
    let out = empty.filter(|it| back.first().is_none_or(|back| *it < back.0));
    Some(Course { provider: provider.to_owned(), was, will, left, back, out })
}

/// The longest window of an account that stops every model.
fn longest(limits: &[Limit]) -> Option<(&Limit, Time)> {
    let long = limits.iter().filter(|it| !limits::is_for_some(it));
    let long = long.filter_map(|it| Some((it, limits::length(it)?))).filter(|it| it.1 >= DAY);
    long.max_by_key(|it| it.1)
}

impl App {
    /// The course of every kind of agent that has a long window, on the computers that the usage shows.
    pub(super) fn courses(&self, now: Time) -> Vec<Course> {
        let mut kinds: BTreeMap<&str, Vec<(Vec<Said>, Time)>> = BTreeMap::new();
        for reported in self.reported() {
            if self.spending.shown.hidden.contains(reported.provider) {
                continue;
            }
            let Some((limit, length)) = longest(&reported.limits) else { continue };
            let Some(place) = self.shown_places().find(|it| it.address == reported.home) else { continue };
            let said = self.said_by(&place, reported.account, limit, length, now);
            kinds.entry(reported.provider).or_default().push((said, length));
        }
        let courses = super::overview::providers(self).into_iter();
        courses.filter_map(|it| course(it, kinds.get(it)?, now)).collect()
    }

    /// Everything it said of this window, the oldest first, as far back as the first window that is shown.
    fn said_by(&self, place: &Computer, account: &str, limit: &Limit, length: Time, now: Time) -> Vec<Said> {
        let first = now.saturating_sub(BEFORE + length);
        let turns = place.counted.and_then(|it| it.known.as_ref()).into_iter().flat_map(|it| &it.1);
        let turns = turns.filter(|it| (first..=now).contains(&it.at) && !it.limits.is_empty());
        let turns =
            turns.filter(|it| self.state.threads.get(&it.thread).is_some_and(|it| it.account == account));
        let of = |at: Time, limits: &[Limit]| {
            let it = limits.iter().find(|it| it.window == limit.window)?;
            Some(Said { at, left: left(it, at), resets: it.resets })
        };
        let mut said: Vec<_> = turns.filter_map(|it| of(it.at, &it.limits)).collect();
        let asked = place.account(account).and_then(|it| of(it.limits_at?.min(now), &it.limits));
        said.extend(asked);
        said.sort_by_key(|it| it.at);
        // Many turns say the same.
        said.dedup_by(|next, it| next.left == it.left && next.resets == it.resets);
        said
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Time = 100 * DAY;
    const WEEK: Time = 7 * DAY;

    fn said(at: Time, left: f64, resets: Time) -> Said {
        Said { at, left, resets: Some(resets) }
    }

    fn of(accounts: &[Vec<Said>]) -> Course {
        let accounts: Vec<_> = accounts.iter().map(|it| (it.clone(), WEEK)).collect();
        course("claude", &accounts, NOW).unwrap()
    }

    #[test]
    fn it_goes_on_as_it_went_and_comes_back() {
        // Half of the week is over and 30 % of it is used, so another 30 % will be.
        let resets = NOW + WEEK / 2;
        let it = of(&[vec![said(NOW - DAY, 80.0, resets), said(NOW, 70.0, resets)]]);
        assert_eq!((it.left, it.out), (70.0, None));
        assert_eq!(at(&it.was, NOW - DAY, true), Some(80.0));
        assert_eq!(at(&it.was, NOW - DAY / 2, true), Some(75.0));
        let before = at(&it.will, resets, false).unwrap();
        assert!((before - 40.0).abs() < 0.1, "{before}");
        assert_eq!(at(&it.will, resets, true), Some(100.0));
        assert_eq!(it.back.len(), 1);
        assert!((it.back[0].1 - 60.0).abs() < 0.1);
    }

    #[test]
    fn it_says_when_nothing_is_left() {
        let it = of(&[vec![said(NOW, 20.0, NOW + WEEK / 2)]]);
        // 80 % in three and a half days leaves 21 hours.
        let out = it.out.unwrap();
        assert!(out.abs_diff(NOW + 21 * HOUR) < 1_000, "{out}");
        assert_eq!(at(&it.will, NOW + 2 * DAY, true), Some(0.0));
    }

    #[test]
    fn a_window_that_started_over_is_a_step() {
        let over = NOW - DAY;
        let it = of(&[vec![said(NOW - 2 * DAY, 10.0, over), said(NOW, 90.0, over + WEEK)]]);
        assert_eq!((at(&it.was, over, false), at(&it.was, over, true)), (Some(10.0), Some(100.0)));
        assert_eq!(at(&it.was, NOW - DAY / 2, true), Some(95.0));
        // Also while nothing was said since.
        let it = of(&[vec![said(NOW - 2 * DAY, 10.0, over)]]);
        assert_eq!((it.left, it.will.len()), (100.0, 0), "no pace is known yet");
    }

    #[test]
    fn several_accounts_count_together() {
        let resets = NOW + WEEK / 2;
        let it = of(&[vec![said(NOW, 40.0, resets)], vec![said(NOW, 80.0, resets + DAY)]]);
        assert_eq!(it.left, 60.0);
        assert_eq!(it.back.len(), 2);
        // Early in a week there is no pace that would say anything.
        let early = of(&[vec![said(NOW, 99.0, NOW + WEEK - HOUR)]]);
        assert!(early.will.is_empty() && early.out.is_none());
        assert!(course("claude", &[], NOW).is_none());
    }
}
