//! The changes of a turn that open by themselves once it is done, if the user wants that.

use crucible_diff::{Review, Source};
use crucible_proto::{Changes, ThreadId, TurnId, TurnState};

use super::{Tab, place};
use crate::app::App;

/// From this many files or lines on, a turn is worth it.
const FILES: usize = 3;
const LINES: usize = 50;

/// What is known of the open thread.
#[derive(Debug, Default)]
pub struct Eager {
    /// The last turn that was seen.
    turn: Option<TurnId>,
    /// The user opened, chose or closed something since it began.
    acted: bool,
    /// Its changes were asked for.
    asked: bool,
}

impl App {
    /// What the user does with the panel counts more than what opens by itself.
    pub(super) fn act_beside(&mut self) {
        self.eager.acted = true;
    }

    /// Asks what the last turn changed, once it is done. Every turn is offered once.
    pub fn offer_changes(&mut self) {
        let Some(turn) = self.open.and_then(|it| self.state.turns.get(&it)) else { return };
        let (id, thread, done) = (turn.id, turn.thread, turn.state == TurnState::Finished);
        if self.eager.turn != Some(id) {
            self.eager = Eager { turn: Some(id), ..Eager::default() };
        }
        let wanted = self.settings.opens_changes && done && self.panel.offered != Some(id);
        if let Some(link) = self.link.as_ref().filter(|_| wanted && !self.eager.asked) {
            self.eager.asked = true;
            link.worth(thread, id);
        }
    }

    /// `changes` are those of the turn, if they are known.
    pub fn changes_offered(&mut self, thread: ThreadId, turn: TurnId, changes: Option<Changes>) {
        if self.open != Some(thread) || self.eager.turn != Some(turn) {
            return;
        }
        // It is not offered again to whoever comes back to the thread.
        self.panel.offered = Some(turn);
        let there = self.panel.open && self.panel.shown == Tab::Changes;
        let covers = self.wide.get() <= place::NARROW;
        if self.eager.acted || there || covers || !changes.is_some_and(is_worth_it) {
            return;
        }
        self.review.set_source(Source::Thread);
        self.show_beside(Tab::Changes);
        self.eager.acted = false;
    }

    /// Whoever switches it on wants it from the next turn on.
    pub fn open_changes_eagerly(&mut self, on: bool) {
        self.settings.opens_changes = on;
        self.panel.offered = self.open.and_then(|it| self.state.turns.get(&it)).map(|it| it.id);
    }
}

fn is_worth_it(changes: Changes) -> bool {
    let cut = changes.cut;
    let mut review = Review::new(false);
    review.show(Some(changes));
    let (added, removed) = review.totals().unwrap_or_default();
    // What does not fit into an answer is more than enough.
    cut || review.files().len() >= FILES || added + removed >= LINES
}

#[cfg(test)]
mod tests {
    use super::{Changes, is_worth_it};

    fn changes(files: usize, lines: usize) -> Changes {
        let file = |at| {
            let head = format!("diff --git a/{at} b/{at}\nnew file mode 100644\n--- /dev/null\n+++ b/{at}\n");
            format!("{head}@@ -0,0 +1,{lines} @@\n{}", "+line\n".repeat(lines))
        };
        Changes { patch: (0..files).map(file).collect(), cut: false, apart: Vec::new() }
    }

    #[test]
    fn many_files_or_many_lines_are_worth_it() {
        assert!(!is_worth_it(changes(0, 0)));
        assert!(!is_worth_it(changes(2, 24)));
        assert!(is_worth_it(changes(2, 25)));
        assert!(is_worth_it(changes(3, 1)));
        assert!(is_worth_it(Changes { cut: true, ..changes(1, 1) }));
    }
}
