//! The pull request of a thread and the changes of a turn, which open by themselves if the user wants that.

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
    thread: Option<ThreadId>,
    /// The pull request that was seen since the thread was opened.
    pull: Option<u64>,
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
        if let Some(thread) = self.open {
            self.watch_for(thread);
        }
        self.eager.acted = true;
    }

    /// Asks what the last turn changed, once it is done. Every turn is offered once.
    pub fn offer_changes(&mut self) {
        let Some(turn) = self.open.and_then(|it| self.state.turns.get(&it)) else { return };
        let (id, thread, done) = (turn.id, turn.thread, turn.state == TurnState::Finished);
        self.watch_for(thread);
        if self.eager.turn != Some(id) {
            (self.eager.turn, self.eager.acted, self.eager.asked) = (Some(id), false, false);
        }
        let wanted = self.settings.opens_changes && done && self.panel.offered != Some(id);
        if let Some(link) = self.link.as_ref().filter(|_| wanted && !self.eager.asked) {
            self.eager.asked = true;
            link.worth(thread, id);
        }
    }

    /// What was done and seen in another thread does not count here.
    fn watch_for(&mut self, thread: ThreadId) {
        if self.eager.thread != Some(thread) {
            self.eager = Eager { thread: Some(thread), ..Eager::default() };
        }
    }

    /// Opens the pull request of the thread once it is known. If its branch got another one, that takes the place
    /// of the one in sight.
    pub fn offer_pull(&mut self) {
        let number = self.shown_pull().map(|it| it.number);
        let (Some(thread), Some(project), Some(number)) = (self.open, self.project(), number) else { return };
        self.watch_for(thread);
        let before = self.eager.pull.replace(number);
        if self.eager.acted || before == Some(number) {
            return;
        }
        let tab = Tab::Pull(project, number);
        let follows = before.is_some_and(|it| self.panel.open && self.panel.shown == Tab::Pull(project, it));
        let covers = self.wide.get() <= place::NARROW;
        // One that is there already stays where the user left it.
        let opens = self.settings.opens_changes && !covers && !self.panel.tabs.contains(&tab);
        if follows || opens {
            self.show_beside(tab);
            self.eager.acted = false;
        }
    }

    /// `changes` are those of the turn, if they are known.
    pub fn changes_offered(&mut self, thread: ThreadId, turn: TurnId, changes: Option<Changes>) {
        if self.open != Some(thread) || self.eager.turn != Some(turn) {
            return;
        }
        // It is not offered again to whoever comes back to the thread.
        self.panel.offered = Some(turn);
        let there = self.panel.open && matches!(self.panel.shown, Tab::Changes | Tab::Pull(..) | Tab::Pulls);
        // A pull request shows them, too, and opens by itself.
        let there = there || self.shown_pull().is_some();
        let covers = self.wide.get() <= place::NARROW;
        if self.eager.acted || there || covers || !changes.is_some_and(is_worth_it) {
            return;
        }
        self.leave_looked();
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
