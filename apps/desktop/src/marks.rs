//! Several threads picked in the list, to do the same with all of them.

use std::collections::HashSet;

use crucible_proto::{ThreadId, ThreadState};
use rune::{Mods, Tx};

use crate::app::App;
use crate::overview;

#[derive(Default)]
pub struct Marks {
    threads: HashSet<ThreadId>,
    /// Where a range starts.
    from: Option<ThreadId>,
}

impl Marks {
    pub fn any(&self) -> bool {
        !self.threads.is_empty()
    }

    pub fn has(&self, thread: ThreadId) -> bool {
        self.threads.contains(&thread)
    }

    pub fn forget(&mut self, thread: ThreadId) {
        self.threads.remove(&thread);
        self.from.take_if(|it| *it == thread);
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

impl App {
    /// Opens a thread, or marks it while the keys for that are held.
    pub fn press_thread(&mut self, thread: ThreadId, mods: Mods) {
        if mods.shift {
            self.mark_up_to(thread);
        } else if mods.primary() {
            let marks = &mut self.list.marks;
            if !marks.threads.remove(&thread) {
                marks.threads.insert(thread);
            }
            marks.from = Some(thread);
        } else {
            self.list.marks.clear();
            self.open(thread);
        }
    }

    /// Says which numbers open which threads, for as long as the key for that is held.
    pub fn number_threads(&mut self, held: bool) {
        self.list.numbered = if held { self.first_nine() } else { Vec::new() };
    }

    fn first_nine(&self) -> Vec<ThreadId> {
        overview::listed(self).iter().take(9).map(|it| it.id).collect()
    }

    /// Opens one of the first nine with its number, to write in it.
    pub fn open_numbered(&mut self, index: usize, tx: &mut Tx) {
        // What was shown counts, also if the list has changed since.
        let shown =
            if self.list.numbered.is_empty() { self.first_nine() } else { self.list.numbered.clone() };
        if let Some(thread) = shown.get(index) {
            self.open(*thread);
            self.write(tx);
        }
    }

    /// The next thread of the list, or the one before.
    pub fn step_thread(&mut self, down: bool, tx: &mut Tx) {
        let listed: Vec<_> = overview::listed(self).iter().map(|it| it.id).collect();
        let at = self.open.and_then(|open| listed.iter().position(|it| *it == open));
        let next = match at {
            Some(at) if down => at + 1,
            Some(at) => at.wrapping_sub(1),
            None if down => 0,
            None => listed.len().wrapping_sub(1),
        };
        if let Some(thread) = listed.get(next) {
            self.open(*thread);
            self.write(tx);
        }
    }

    fn mark_up_to(&mut self, thread: ThreadId) {
        let listed: Vec<_> = overview::listed(self).iter().map(|it| it.id).collect();
        let place = |id| listed.iter().position(|it| *it == id);
        let Some(to) = place(thread) else { return };
        let from = self.list.marks.from.or(self.open).and_then(place).unwrap_or(to);
        self.list.marks.from = Some(listed[from]);
        self.list.marks.threads.extend(&listed[from.min(to)..=from.max(to)]);
    }

    /// Those that can be seen. What is out of sight is not touched.
    pub fn marked(&self) -> Vec<ThreadId> {
        let listed = overview::listed(self).into_iter().map(|it| it.id);
        listed.filter(|it| self.list.marks.has(*it)).collect()
    }

    /// The marked ones that can be put there: they are not yet, and neither work nor wait.
    pub fn movable(&self, to: ThreadState) -> Vec<ThreadId> {
        let state = |it: &ThreadId| self.state.threads.get(it).map(|it| it.state);
        let mut threads = self.marked();
        threads.retain(|it| self.state.active_turn(*it).is_none() && state(it) != Some(to));
        threads
    }
}
