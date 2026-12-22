//! Who works for a thread, its pull request and the changes of a turn, which open by themselves if the user wants
//! that.

use std::collections::BTreeSet;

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
    /// Those who were seen working for it since then, or who did before.
    helpers: BTreeSet<String>,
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
        self.watch();
        self.eager.acted = true;
    }

    /// Shows what is new of the open thread. While someone works for it, they come before the rest.
    pub fn offer_beside(&mut self) {
        self.watch();
        let helpers = self.helpers();
        let busy = helpers.iter().any(|it| it.1);
        // Not all of them are known before the conversation is.
        if !self.is_loading() {
            self.offer_helpers(helpers, busy);
        }
        self.offer_pull(busy);
        if !busy {
            self.offer_changes();
        }
    }

    /// Shows who works for the thread once there is someone new.
    fn offer_helpers(&mut self, helpers: Vec<(String, bool)>, busy: bool) {
        // Of those who are done already, a pull request says more. It may not be known yet.
        let settled = self.side(None).pull.is_none() && self.side(None).no_pull;
        if !(busy || settled) {
            return;
        }
        let before = !self.eager.helpers.is_empty();
        let starts = helpers.iter().any(|it| it.1 && !self.eager.helpers.contains(&it.0));
        self.eager.helpers.extend(helpers.iter().map(|it| it.0.clone()));
        if helpers.iter().all(|it| self.panel.offered_helpers.contains(&it.0)) {
            return;
        }
        self.panel.offered_helpers.extend(helpers.into_iter().map(|it| it.0));
        // Whoever closed the panel sees the next one that starts all the same.
        let wanted = !self.eager.acted || before && starts && !self.panel.open;
        let there = self.panel.open && self.panel.tabs.contains(&Tab::Subagents);
        if !self.settings.opens_changes || !wanted || there || self.wide.get() <= place::NARROW {
            return;
        }
        if self.panel.open && matches!(self.panel.shown, Tab::Thread(_)) {
            // The user may be writing there.
            self.panel.tabs.push(Tab::Subagents);
            return;
        }
        let acted = self.eager.acted;
        self.show_beside(Tab::Subagents);
        self.eager.acted = acted;
    }

    /// Asks what the last turn changed, once it is done. Every turn is offered once.
    fn offer_changes(&mut self) {
        let Some(turn) = self.open.and_then(|it| self.state.turns.get(&it)) else { return };
        let (id, thread, done) = (turn.id, turn.thread, turn.state == TurnState::Finished);
        let wanted = self.settings.opens_changes && done && self.panel.offered != Some(id);
        if let Some(link) = self.link.as_ref().filter(|_| wanted && !self.eager.asked) {
            self.eager.asked = true;
            link.worth(thread, id);
        }
    }

    /// What was done and seen in another thread does not count here, nor what was done before the last turn.
    fn watch(&mut self) {
        let Some(thread) = self.open else { return };
        if self.eager.thread != Some(thread) {
            self.eager = Eager { thread: Some(thread), ..Eager::default() };
        }
        let turn = self.state.turns.get(&thread).map(|it| it.id);
        if turn.is_some() && self.eager.turn != turn {
            (self.eager.turn, self.eager.acted, self.eager.asked) = (turn, false, false);
        }
    }

    /// Opens the pull request of the thread once it is known. If its branch got another one, that takes the place
    /// of the one in sight.
    fn offer_pull(&mut self, busy: bool) {
        let number = self.side(None).pull.map(|it| it.number);
        let (Some(project), Some(number)) = (self.project(), number) else { return };
        let (before, tab) = (self.eager.pull, Tab::Pull(project, number));
        let follows = before.is_some_and(|it| self.panel.open && self.panel.shown == Tab::Pull(project, it));
        if before == Some(number) || busy && !follows {
            return;
        }
        self.eager.pull = Some(number);
        // It is not offered again to whoever comes back to the thread.
        let new = self.panel.offered_pull.replace(number) != Some(number);
        if self.eager.acted {
            return;
        }
        let covers = self.wide.get() <= place::NARROW;
        // One that is there already stays where the user left it.
        let opens = self.settings.opens_changes && new && !covers && !self.panel.tabs.contains(&tab);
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
        let there = there || self.side(None).pull.is_some();
        let covers = self.wide.get() <= place::NARROW;
        if self.eager.acted || there || covers || !changes.is_some_and(is_worth_it) {
            return;
        }
        self.leave_looked();
        self.show_beside(Tab::Changes);
        if self.review.source() != &Source::Thread {
            self.choose_changes(Source::Thread);
        }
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
