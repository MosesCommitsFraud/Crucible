//! Subagents and side chats of the open thread that wait for the user. Nobody would look for them in their own threads.

use std::collections::BTreeSet;

use crucible_proto::{Request, RequestKind, ThreadId};

use crate::app::App;

impl App {
    /// All threads that began for the open one, also those of its subagents, and its side chats.
    fn beneath(&self) -> BTreeSet<ThreadId> {
        let Some(open) = self.open else { return BTreeSet::new() };
        let (mut all, mut parents) = (BTreeSet::new(), vec![open]);
        while let Some(parent) = parents.pop() {
            let tasks = self.tasks.iter().filter(|it| *it.1 == parent).map(|it| *it.0);
            let sides = self.state.threads.values().filter(|it| it.side == Some(parent)).map(|it| it.id);
            parents.extend(tasks.chain(sides).filter(|it| *it != open && all.insert(*it)));
        }
        all
    }

    /// All that they ask, in the order it came.
    pub fn asked_all_beneath(&self) -> Vec<&Request> {
        // Most of the time nobody asks anything.
        if self.state.requests.values().all(|it| Some(it.thread) == self.open) {
            return Vec::new();
        }
        let beneath = self.beneath();
        let mut asked: Vec<_> =
            self.state.requests.values().filter(|it| beneath.contains(&it.thread)).collect();
        // Their numbers count up with the time.
        asked.sort_by_key(|it| it.id);
        asked
    }

    /// The one of them that is on the pill, which of all it is and how many there are.
    pub fn beneath_shown(&self) -> Option<(&Request, usize, usize)> {
        let all = self.asked_all_beneath();
        let at = self.asks.picked.and_then(|id| all.iter().position(|it| it.id == id)).unwrap_or(0);
        Some((*all.get(at)?, at, all.len()))
    }

    /// The question of a thread beneath that the field answers. While it is folded the field is for messages.
    pub fn asked_beneath(&self) -> Option<&Request> {
        let shown = self.beneath_shown()?.0;
        let question = matches!(shown.kind, RequestKind::Question { .. });
        (question && !self.chat.is_question_folded(shown.id)).then_some(shown)
    }

    /// The one before or after that.
    pub fn step_beneath(&mut self, forward: bool) {
        let Some((_, at, count)) = self.beneath_shown() else { return };
        let next = if forward { (at + 1) % count } else { (at + count - 1) % count };
        let next = self.asked_all_beneath()[next].id;
        self.keep_writing(|app| app.asks.picked = Some(next));
    }

    /// What is asked while a message is being written does not take the field away: it comes folded.
    pub fn meet_beneath(&mut self) {
        let writes = self.writes_message();
        let new = self.asked_all_beneath().into_iter().map(|it| it.id);
        let new: Vec<_> = new.filter(|it| !self.asks.met.contains(it)).collect();
        for id in new {
            self.asks.met.insert(id);
            if writes && !self.chat.is_question_folded(id) {
                self.chat.fold_question(id);
            }
        }
    }

    fn writes_message(&self) -> bool {
        let words = self.drafts.get(&self.open).is_some_and(|it| !it.text.trim().is_empty());
        let files = self.attached.get(&self.open).is_some_and(|it| !it.files.is_empty() || it.pending > 0);
        words || files || self.dictates_here()
    }
}
