//! A thread that comes, goes or changes its place moves the rows around it. If that happens just before a press, the
//! press was meant for the row that was there before, so it does nothing. The rows slide to where they go.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

use crucible_proto::{Event, Thread, ThreadId, Time};
use rune::{El, Tx, el};

use crate::app::App;

/// How long a row that moved ignores the pointer.
const IGNORES: Time = 500;
/// What moves this soon after the user did something is their doing.
const OWN: Time = 500;
/// If more come and go at once, it is another list.
const SLIDE: usize = 40;

#[derive(Default)]
pub struct Shifts {
    moved: HashMap<ThreadId, Time>,
    /// When the user did something last that can move rows.
    acted: Cell<Time>,
    /// The next frame shows them on their way.
    slide: bool,
    /// The window was drawn before. Nothing could be pressed until then.
    drawn: bool,
}

impl App {
    pub fn note_act(&self) {
        self.list.shifts.acted.set((self.clock)());
    }

    /// The order before something happens that may change it.
    pub fn order_before(&self, event: &Event) -> Option<Vec<ThreadId>> {
        let changes = matches!(
            event,
            Event::Thread(_) | Event::ThreadRemoved(_) | Event::Turn(_) | Event::RequestOpened(_)
        );
        changes.then(|| self.listed_rows())
    }

    /// Notes which rows are elsewhere than before.
    pub fn note_shifts(&mut self, before: &[ThreadId]) {
        let (now, after) = ((self.clock)(), self.listed_rows());
        // Nothing was below the pointer in an empty list.
        let first = before.is_empty() || !self.list.shifts.drawn;
        let own = first || now < self.list.shifts.acted.get() + OWN;
        let [were, are]: [HashSet<_>; 2] = [before, &after].map(|it| it.iter().collect());
        let few = were.symmetric_difference(&are).count() <= SLIDE;
        self.list.shifts.slide |= few && !first && *before != *after;
        for (_, row) in after.iter().enumerate().filter(|(at, row)| before.get(*at) != Some(row)) {
            if own {
                self.list.shifts.moved.remove(row);
            } else {
                self.list.shifts.moved.insert(*row, now);
            }
        }
    }

    /// Time goes on, and with it a thread that was put off may be back.
    pub fn pass_to(&mut self, now: Time) {
        let back = |it: &Thread| it.snoozed_until.is_some_and(|it| self.now < it && it <= now);
        let rows = self.state.threads.values().any(back).then(|| self.listed_rows());
        self.now = now;
        if let Some(rows) = rows {
            self.note_shifts(&rows);
        }
    }

    /// The framework draws at once what no input of the user has caused, unless it is told otherwise.
    pub fn slide_rows(&mut self, tx: &mut Tx) {
        if std::mem::take(&mut self.list.shifts.slide) {
            tx.animated();
        }
    }

    /// Says whether a row can be pressed again.
    pub fn keep_shifts(&mut self, now: Time, tx: &mut Tx) -> bool {
        self.list.shifts.drawn = true;
        let moved = &mut self.list.shifts.moved;
        let before = moved.len();
        moved.retain(|_, at| now < *at + IGNORES);
        if let Some(first) = moved.values().min() {
            tx.wake_after(Duration::from_millis(first + IGNORES - now));
        }
        moved.len() != before
    }
}

/// Lies over a row that just moved and takes what is pressed there.
pub fn guard(app: &App, thread: ThreadId) -> Option<El> {
    app.list.shifts.moved.contains_key(&thread).then(|| {
        let cover = el().key("moved").absolute(0.0, 0.0).w_full().h_full().a11y_hidden();
        cover.on_press(|_: &mut App| {}).on_secondary_press(|_: &mut App, _, _| {})
    })
}
