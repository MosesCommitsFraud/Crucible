//! What moves in a terminal glides there: the lines that come in, what the wheel turns to, and the caret.
//!
//! Every line keeps its place in a long page, counted from the first draw on. The page is moved so that the lines in
//! view are, and only this movement takes time. What is on the way still shows lines beyond the edges.

use std::time::Instant;

use crucible_term::{HISTORY, Screen};
use rune::{El, Live, Spring};

/// Short enough that nobody waits for it.
const LINES: Spring = Spring::new(0.16, 0.0);
const CARET: Spring = Spring::new(0.09, 0.0);
pub const MARKED: Spring = Spring::new(0.09, 0.0);

/// Lines of the page after which it starts over. Far more would no longer have an exact place.
const PAGE: i64 = 20_000;

pub struct Glide {
    before: Option<Before>,
    /// The line of the page that is the first in view.
    top: i64,
    /// About how many lines the page still has to go, and when that was right. Down if positive.
    way: (f32, Instant),
    page: Live<[f32; 2]>,
    caret: Live<[f32; 2]>,
    caret_known: bool,
}

/// What it was drawn with last.
#[derive(Clone, Copy, PartialEq)]
struct Before {
    /// Of the screen, and of one character.
    size: (u16, u16),
    cell: (f32, f32),
    full: bool,
    above: usize,
    scrolled: usize,
}

impl Default for Glide {
    fn default() -> Self {
        let still = || Live::new([0.0; 2]);
        Self {
            before: None,
            top: 0,
            way: (0.0, Instant::now()),
            page: still(),
            caret: still(),
            caret_known: false,
        }
    }
}

impl Glide {
    /// Follows the screen. `same` says whether what stood in a line of the page is now in this row of the view.
    /// Returns the first line in view, and how many more to draw above and below.
    pub fn follow(
        &mut self,
        screen: &Screen,
        cell: (f32, f32),
        same: impl Fn(i64, u16) -> bool,
    ) -> (i64, u16, u16) {
        let now = Before {
            size: (screen.columns(), screen.rows()),
            cell,
            full: screen.is_full(),
            above: screen.above(),
            scrolled: screen.scrolled(),
        };
        let rows = f32::from(now.size.1);
        let known = self.before.replace(now).filter(|it| {
            (it.size, it.cell, it.full) == (now.size, now.cell, now.full) && self.top.abs() < PAGE
        });
        let mut way = self.way.0 * (-self.way.1.elapsed().as_secs_f32() * LINES.omega() / 2.0).exp();
        if let Some(before) = known {
            let moved = moved(
                before,
                now,
                |by| same(self.top + by, 0),
                |by| {
                    (0..now.size.1.saturating_sub(by as u16 + 1))
                        .all(|row| same(self.top + by + i64::from(row), row))
                },
            );
            self.top += moved;
            // Much more than a page is not seen, but tells that lines rush in.
            way = (way + moved as f32).clamp(-2.0 * rows, 2.0 * rows);
        } else {
            (self.top, way, self.caret_known) = (0, 0.0, false);
        }
        let place = [0.0, -(self.top as f32) * cell.1];
        // Lines that rush in would only be a blur.
        if known.is_some() && way.abs() <= rows {
            self.page.set(place);
        } else {
            self.page.snap(place);
        }
        self.way = (way, Instant::now());
        let more = |way: f32| if way > 0.05 { ((way * 1.3).ceil() + 1.0).min(rows) as usize } else { 0 };
        let above = more(way).min(now.above - now.scrolled.min(now.above));
        (self.top, above as u16, more(-way).min(now.scrolled) as u16)
    }

    /// Moves what holds the lines.
    pub fn page(&self, it: El) -> El {
        it.live_offset(self.page.smooth(LINES))
    }

    /// Moves the caret to this place in the view.
    pub fn caret(&mut self, it: El, to: [f32; 2]) -> El {
        if std::mem::replace(&mut self.caret_known, true) {
            self.caret.set(to);
        } else {
            self.caret.snap(to);
        }
        it.live_offset(self.caret.smooth(CARET))
    }
}

/// How many lines the view went down. Once as many lines are kept as there may be, those that come in no longer count,
/// and what is seen has to tell: `begins` that the line this far down is now the first, `fits` that all of them are.
fn moved(before: Before, now: Before, begins: impl Fn(i64) -> bool, fits: impl Fn(i64) -> bool) -> i64 {
    let scrolled = now.scrolled as i64 - before.scrolled as i64;
    if before.above < HISTORY || now.above < HISTORY {
        return now.above as i64 - before.above as i64 - scrolled;
    }
    if scrolled != 0 {
        // What the user looks at stays while lines come in.
        return if begins(0) { 0 } else { -scrolled };
    }
    let most = i64::from(now.size.1) / 2;
    if fits(0) { 0 } else { (1..=most).find(|by| begins(*by) && fits(*by)).unwrap_or(0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: (f32, f32) = (8.0, 17.0);

    fn first(screen: &Screen) -> String {
        screen.row(0).runs.iter().map(|it| it.text.as_str()).collect()
    }

    #[test]
    fn every_line_keeps_its_place_while_others_come_in() {
        for full in [false, true] {
            let mut screen = Screen::new(20, 6);
            let mut count = if full { HISTORY + 20 } else { 20 };
            for at in 0..count {
                screen.feed(format!("line {at}\r\n").as_bytes());
            }
            let (mut glide, mut page) = (Glide::default(), std::collections::BTreeMap::new());
            let mut follow = |screen: &Screen| {
                let (top, above, below) =
                    glide.follow(screen, CELL, |line, row| page.get(&line) == Some(&screen.row(row)));
                for row in 0..screen.rows() {
                    page.insert(top + i64::from(row), screen.row(row));
                }
                (top, above, below)
            };
            assert_eq!(follow(&screen), (0, 0, 0));
            screen.feed(b"typed");
            assert_eq!(follow(&screen), (0, 0, 0), "nothing moved");
            screen.feed(b"\r\n");
            count += 1;
            let (top, above, below) = follow(&screen);
            assert!(top == 1 && above >= 1 && below == 0, "{top} {above} {below}");
            let was = first(&screen);
            screen.scroll(3);
            let (top, _, below) = follow(&screen);
            assert!(top == -2 && below >= 1, "{top} {below}");
            screen.feed(format!("line {count}\r\n").as_bytes());
            assert_eq!(follow(&screen).0, -2, "what is looked at stays");
            screen.scroll_to_end();
            assert_eq!(follow(&screen).0, 2);
            assert_ne!(first(&screen), was);
            screen.resize(30, 6);
            assert_eq!(follow(&screen), (0, 0, 0), "it is another page");
        }
    }

    #[test]
    fn lines_that_rush_in_are_not_waited_for() {
        let (mut glide, mut screen) = (Glide::default(), Screen::new(20, 6));
        glide.follow(&screen, CELL, |_, _| false);
        (0..100).for_each(|at| drop(screen.feed(format!("{at}\r\n").as_bytes())));
        let (top, above, _) = glide.follow(&screen, CELL, |_, _| false);
        assert!(above <= 6);
        assert_eq!(glide.page.get(), [0.0, -(top as f32) * CELL.1]);
    }
}
