//! What probably comes next, for the empty field after a turn. It follows from the state of the thread, no model
//! is asked.

use crucible_chat::Mark;
use crucible_kit::Texts;
use crucible_proto::TurnState;

use crate::app::App;

impl App {
    /// `None` while something is written, the agent works or waits, and if nothing obvious is left to do.
    pub fn next_step(&self, texts: &Texts) -> Option<&'static str> {
        if !self.settings.suggests
            || self.written()
            || self.asked().is_some()
            || self.open.is_some_and(|it| self.changing(it).is_some() || self.cleared.contains(&it))
        {
            return None;
        }
        match self.state.turns.get(&self.open?)?.state {
            TurnState::Stopped | TurnState::Interrupted | TurnState::Failed => return Some(texts.next_go_on),
            TurnState::Finished => {}
            _ => return None,
        }
        if self.chat.todos().iter().any(|it| it.mark != Mark::Done) {
            return Some(texts.next_tasks);
        }
        let found = &self.side(None).leaving.filter(|_| self.chat.has_edited())?.found;
        // On a branch of its own, the work is meant to be merged.
        let apart = self.thread()?.branch.is_some() && found.remote.is_some();
        match (found.uncommitted, found.commits.is_empty()) {
            (true, _) if apart => Some(texts.next_commit_and_open),
            (true, _) => Some(texts.next_commit),
            (false, false) if apart => Some(texts.next_push_and_open),
            (false, false) if found.remote.is_some() => Some(texts.next_push),
            _ => None,
        }
    }

    /// Puts it into the field, where it can still be changed.
    pub fn take_next_step(&mut self, texts: &Texts) -> bool {
        let Some(step) = self.next_step(texts) else { return false };
        self.draft_mut().replace_text(step);
        true
    }
}
