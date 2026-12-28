//! What the user did on GitHub during the last year, a square for each day.

use crucible_kit::{Button, Kind, Look, Size, Texts, speckled};
use crucible_proto::{Failure, GithubYear, Reason, Time};
use crucible_theme::{font, size};
use rune::{El, LocalTime, Shape, Tx, canvas_with, col, el, row, spacer, text};
use rune_kit::DateValue;

use super::figures::grouped;
use super::overview::heading;
use super::{DAY, MINUTE};
use crate::app::App;

/// A week has seven rows, from Sunday on as at GitHub.
const ROWS: usize = 7;
/// From one square to the next, and the room between them. With enough room the whole year fills the width.
const PITCH: [f32; 2] = [12.0, 14.0];
const GAP: f32 = 3.0;
const CORNER: f32 = 2.0;
const MONTHS: f32 = 18.0;
/// The first days of a month stand so many weeks apart at least, or their names would touch.
const APART: usize = 3;
/// How full a square is, by how much was done.
const STRENGTH: [f32; 4] = super::glance::FULL;
/// A year changes slowly.
const FRESH: Time = 10 * MINUTE;

#[derive(Default)]
pub struct Year {
    known: Option<Known>,
    asked: Option<Time>,
    /// The day the pointer is on.
    pointed: Option<usize>,
}

struct Known {
    year: GithubYear,
    /// The first day since 1970.
    first: i64,
    /// Where the second, third and fourth strength begin.
    steps: [u64; 3],
}

impl Known {
    fn of(year: GithubYear) -> Option<Self> {
        let mut parts = year.first.splitn(3, '-');
        let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
        let date = DateValue::new(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?)?;
        let first = DateValue::new(1970, 1, 1)?.days_until(date);
        // By rank, so that a single wild day does not make all others pale.
        let mut busy: Vec<_> = year.days.iter().copied().filter(|it| *it > 0).collect();
        busy.sort_unstable();
        let steps = [1, 2, 3].map(|it| busy.get(busy.len() * it / 4).copied().unwrap_or(u64::MAX));
        Some(Self { year, first, steps })
    }

    /// `None` for a day without anything.
    fn strength(&self, count: u64) -> Option<f32> {
        (count > 0).then(|| STRENGTH[self.steps.iter().filter(|it| count > **it).count()])
    }

    /// In which row the first day stands.
    fn before(&self) -> usize {
        weekday(self.first)
    }

    fn weeks(&self) -> usize {
        (self.before() + self.year.days.len()).div_ceil(ROWS)
    }

    fn total(&self, texts: &Texts) -> String {
        contributions(self.year.total, texts)
    }

    fn said(&self, at: usize, texts: &Texts) -> String {
        let date = date(self.first + at as i64);
        let month = texts.months_long.split(' ').nth(date.month as usize - 1).unwrap_or_default();
        let weekday = texts.weekdays_long.split(' ').nth(weekday(self.first + at as i64)).unwrap_or_default();
        let day = texts.date_with_month.replace("{d}", &date.day.to_string()).replace("{m}", month);
        let day = day.replace("{y}", &date.year.to_string());
        format!("{weekday}, {day} · {}", contributions(self.year.days[at], texts))
    }
}

fn contributions(count: u64, texts: &Texts) -> String {
    if count == 1 {
        texts.one_contribution.into()
    } else {
        texts.contributions.replace("{n}", &grouped(count, texts))
    }
}

fn date(day: i64) -> LocalTime {
    LocalTime::at_offset(day * DAY as i64, 0)
}

/// Counted from Sunday. The first day of 1970 was a Thursday.
fn weekday(day: i64) -> usize {
    (day + 4).rem_euclid(ROWS as i64) as usize
}

impl App {
    /// Asks unless that was a short while ago, or the user asked for it.
    pub fn ask_year(&mut self, anew: bool) {
        let now = (self.clock)();
        let fresh = self.spending.year.asked.is_some_and(|it| now.saturating_sub(it) < FRESH);
        if self.spending.shown.without_year || (fresh && !anew) {
            return;
        }
        if let Some(link) = &self.link {
            link.github_year();
            self.spending.year.asked = Some(now);
        }
    }

    pub fn year_known(&mut self, result: Result<GithubYear, Failure>) {
        let year = &mut self.spending.year;
        match result {
            Ok(found) => (year.known, year.pointed) = (Known::of(found), None),
            Err(failure) => {
                year.asked = None;
                // Nobody is signed in any more. Otherwise what is known is still true.
                if matches!(failure.reason, Some(Reason::NoForgeLogin | Reason::NoForgeProgram)) {
                    year.known = None;
                }
            }
        }
    }

    /// Whether there is one that could be shown or hidden.
    pub fn has_year(&self) -> bool {
        self.spending.shown.without_year || self.spending.year.known.is_some()
    }

    pub fn toggle_year(&mut self) {
        let shown = &mut self.spending.shown;
        shown.without_year = !shown.without_year;
        self.ask_year(false);
    }
}

/// `room` is how wide it is. Where the year does not fit, its last weeks are shown.
pub fn section(app: &App, look: &Look, room: f32) -> Option<El> {
    let state = &app.spending.year;
    let known = state.known.as_ref().filter(|_| !app.spending.shown.without_year)?;
    let (t, texts) = (&look.theme.t, look.texts);
    let all = known.weeks();
    let pitch = ((room + GAP) / all as f32).floor().clamp(PITCH[0], PITCH[1]);
    let weeks = all.min(((room + GAP) / pitch) as usize).max(1);
    // The square at the top left is this one. Before the first day there may be some without any.
    let (skipped, before) = ((all - weeks) * ROWS, known.before());
    let day = move |column: usize, row: usize| (skipped + column * ROWS + row).checked_sub(before);
    let days = known.year.days.len();
    let pointed = state.pointed.filter(|it| *it < days);

    let empty = t.foreground.alpha(0.07);
    let squares: Vec<_> = (0..weeks * ROWS)
        .filter_map(|it| {
            let (column, row) = (it / ROWS, it % ROWS);
            let at = day(column, row).filter(|it| *it < days)?;
            let strength = known.strength(known.year.days[at]);
            Some(([column as f32 * pitch, row as f32 * pitch], strength, pointed == Some(at)))
        })
        .collect();
    let (side, ring, ink) = (pitch - GAP, t.foreground, t.success);
    let drawn = canvas_with(move |_, scale| {
        squares.iter().fold(Shape::new(), |shape, (at, strength, pointed)| {
            let shape = if *pointed {
                shape.rounded_rect([at[0] - 1.0, at[1] - 1.0, side + 2.0, side + 2.0], CORNER + 1.0, ring)
            } else {
                shape
            };
            let shape = shape.rounded_rect([at[0], at[1], side, side], 0.0, empty);
            match strength {
                Some(full) => speckled(shape, [at[0], at[1], side, side], *full, ink, scale),
                None => shape,
            }
        })
    });
    let (wide, high) = (weeks as f32 * pitch - GAP, ROWS as f32 * pitch - GAP);
    let grid = el()
        .key("days")
        .size(wide, high)
        .role("img")
        .label(known.total(texts))
        .child(drawn.w_full().h_full().a11y_hidden())
        .on_pointer_move_local(move |app: &mut App, it, _| {
            let (column, row) = ((it.x / pitch).max(0.0) as usize, (it.y / pitch).max(0.0) as usize);
            app.spending.year.pointed = day(column.min(weeks - 1), row.min(ROWS - 1)).filter(|it| *it < days);
        })
        .on_hover_change(|app: &mut App, inside, _| {
            if !inside {
                app.spending.year.pointed = None;
            }
        });

    // A month is named above the week in which it begins.
    let mut last = None;
    let months = (0..weeks).filter_map(|column| {
        let begins = (0..ROWS).find_map(|row| {
            let date = date(known.first + day(column, row).filter(|it| *it < days)? as i64);
            (date.day == 1).then_some(date.month)
        })?;
        let near = last.is_some_and(|it| column - it < APART) || column + APART > weeks;
        if near {
            return None;
        }
        last = Some(column);
        let name = texts.months_short.split(' ').nth(begins as usize - 1)?;
        let name = text(name.to_owned()).font(font::SMALL).color(t.muted_foreground);
        Some(name.key(format!("month-{column}")).absolute(column as f32 * pitch, 0.0))
    });
    let months = el().key("months").w(wide).h(MONTHS).children(months.collect::<Vec<_>>()).a11y_hidden();

    let words = pointed.map_or_else(|| known.total(texts), |it| known.said(it, texts));
    let words = text(words).key("said").font(font::even(font::SMALL)).color(t.muted_foreground);
    let address = format!("https://github.com/{}", known.year.login);
    let who = Button::new(&known.year.login).kind(Kind::Ghost).size(Size::Compact).help(texts.open_profile);
    let who =
        who.build(look, move |app: &mut App, tx: &mut Tx| app.open_outside(&address, tx)).key("who").mr(-8.0);
    let head = row().key("head").w_full().min_h(size::TARGET).gap(12.0).center_y();
    let head = head.child(heading(look, texts.github_year)).child(words.truncate().min_w(0.0).shrink());
    let head = head.child(spacer()).child(who);
    Some(col().key("year").w_full().gap(8.0).child(head).child(col().child(months).child(grid)))
}

#[cfg(test)]
mod tests {
    use crucible_kit::{ENGLISH, GERMAN};

    use super::*;

    fn known(days: Vec<u64>) -> Known {
        let total = days.iter().sum();
        Known::of(GithubYear { login: "ana".into(), total, first: "2025-12-22".into(), days }).unwrap()
    }

    #[test]
    fn a_day_is_as_strong_as_its_rank() {
        let year = known(vec![0, 1, 2, 3, 400]);
        let strength = |it| year.strength(it);
        assert_eq!(strength(0), None);
        assert_eq!([1, 2, 3, 400].map(|it| strength(it).unwrap()), [0.3, 0.3, 0.52, 0.76]);
    }

    #[test]
    fn a_day_stands_in_the_row_of_its_weekday_and_says_what_it_is() {
        // A Monday.
        let year = known(vec![1, 1200, 0, 0, 0, 0]);
        assert_eq!((year.before(), year.weeks()), (1, 1));
        assert_eq!(known(vec![0; 7]).weeks(), 2);
        assert_eq!(year.said(0, &ENGLISH), "Monday, December 22, 2025 · 1 contribution");
        assert_eq!(year.said(1, &GERMAN), "Dienstag, 23. Dezember 2025 · 1.200 Beiträge");
        let strange = GithubYear { first: "soon".into(), ..GithubYear::default() };
        assert!(Known::of(strange).is_none());
    }
}
