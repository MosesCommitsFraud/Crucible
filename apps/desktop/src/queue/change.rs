//! Changes messages that wait. While one is in the field, the draft that was there is kept aside.

use crucible_proto::{Attachment, Command, Delivery, Queued, RequestKind, Thread, ThreadId, TurnId};
use rune::{TextEdit, Tx};

use crate::app::{App, Notice};
use crate::attach::Attached;
use crate::field::chips;

/// A waiting message that is in the field.
pub struct Change {
    turn: TurnId,
    /// How it was when it got there.
    was: (String, Vec<Attachment>),
    /// What the field held before.
    draft: Option<TextEdit>,
    attached: Option<Attached>,
}

impl App {
    /// The first message that waits, if it can go to the agent while that works.
    pub fn first_waiting(&self) -> Option<TurnId> {
        let thread = self.thread().filter(|it| self.steers() && self.changing(it.id).is_none())?;
        thread.queue.first().filter(|it| !it.fresh).map(|it| it.turn)
    }

    /// The message that was written last of those that wait, if it can go back to the field.
    pub fn last_waiting(&self) -> Option<TurnId> {
        let thread = self.thread().filter(|it| self.can_change(it.id))?;
        let last = thread.queue.last().map(|it| it.turn);
        last.filter(|it| self.changing(thread.id) != Some(*it))
    }

    /// Which waiting message of the thread is in the field.
    pub fn changing(&self, thread: ThreadId) -> Option<TurnId> {
        self.changes.get(&thread).map(|it| it.turn)
    }

    /// The answer to a question takes the field for itself.
    pub fn can_change(&self, thread: ThreadId) -> bool {
        !self.state.requests_of(thread).any(|it| matches!(it.kind, RequestKind::Question { .. }))
    }

    pub fn unqueue(&self, turn: TurnId) {
        if let Some((thread, _)) = self.queued(turn) {
            self.run(Command::Unqueue { thread: thread.id, turn });
        }
    }

    /// Puts a waiting message into the running turn.
    pub fn send_now(&mut self, turn: TurnId) {
        let Some((thread, Queued { text, attachments, .. })) = self.queued(turn) else { return };
        let (thread, text, attachments) = (thread.id, text.clone(), attachments.clone());
        self.run(Command::Unqueue { thread, turn });
        self.run(Command::Send { thread, text, attachments, delivery: Delivery::Steer });
    }

    /// Before the message ahead of it, or behind the one that follows.
    pub fn move_queued(&mut self, turn: TurnId, up: bool) {
        let Some((thread, _)) = self.queued(turn) else { return };
        let Some(before) = beside(thread, turn, up) else { return };
        self.run(Command::MoveQueued { thread: thread.id, turn, before });
    }

    pub fn edit_queued(&mut self, turn: TurnId, tx: &mut Tx) {
        self.take_queued(turn);
        if self.open.is_some_and(|it| self.changing(it) == Some(turn)) {
            self.write(tx);
        } else {
            self.aside.focus = true;
        }
    }

    /// Takes a waiting message into the field. It keeps its place in the queue.
    pub fn take_queued(&mut self, turn: TurnId) {
        let Some((thread, waiting)) = self.queued(turn) else { return };
        let (thread, Queued { text, attachments, .. }) = (thread.id, waiting.clone());
        let key = Some(thread);
        // An image that is still on its way belongs to the draft.
        if !self.can_change(thread) || self.attached.get(&key).is_some_and(|it| it.pending > 0) {
            return;
        }
        self.leave_change(thread);
        let (draft, attached) = (self.drafts.remove(&key), self.attached.remove(&key));
        // The field beside the chat knows no chips.
        let edit = if self.open == key { self.editing(text.clone()) } else { TextEdit::new(&text) };
        self.drafts.insert(key, edit);
        if !attachments.is_empty() {
            self.attached.insert(key, Attached { files: attachments.clone(), ..Attached::default() });
        }
        self.changes.insert(thread, Change { turn, was: (text, attachments), draft, attached });
    }

    /// Leaves the message as it was and gives the draft back.
    pub fn leave_change(&mut self, thread: ThreadId) {
        if let Some(change) = self.changes.remove(&thread) {
            self.give_back(thread, change);
        }
    }

    /// Sends what is in the field if it is a waiting message. `now` puts it into the running turn.
    pub fn finish_change(&mut self, thread: ThreadId, now: bool) -> bool {
        let Some(change) = self.changes.remove(&thread) else { return false };
        let (turn, written) = (change.turn, self.in_field(thread));
        let (text, attachments) = written.clone();
        // A new session cannot begin inside a turn.
        if now && !self.queued(turn).is_some_and(|it| it.1.fresh) {
            self.run(Command::Unqueue { thread, turn });
            self.run(Command::Send { thread, text, attachments, delivery: Delivery::Steer });
        } else if written != change.was {
            self.run(Command::ChangeQueued { thread, turn, text, attachments });
        }
        self.give_back(thread, change);
        self.save();
        true
    }

    /// Takes the message in the field out of the queue, after its text has gone elsewhere.
    pub fn drop_changed(&mut self, thread: ThreadId) {
        if let Some(turn) = self.changing(thread) {
            self.run(Command::Unqueue { thread, turn });
            self.leave_change(thread);
        }
    }

    /// The message may leave the queue while it is in the field: its turn begins, or somebody removes it.
    /// What was changed stays in the field if that costs no draft.
    pub fn mind_change(&mut self, thread: ThreadId) {
        let Some(turn) = self.changing(thread) else { return };
        let waits = |it: &Thread| it.queue.iter().any(|it| it.turn == turn);
        if self.state.threads.get(&thread).is_some_and(waits) {
            return;
        }
        let Some(change) = self.changes.remove(&thread) else { return };
        if self.in_field(thread) == change.was {
            return self.give_back(thread, change);
        }
        let empty = change.draft.as_ref().is_none_or(|it| it.text.trim().is_empty())
            && change.attached.as_ref().is_none_or(|it| it.files.is_empty());
        if !empty {
            self.give_back(thread, change);
        }
        self.list.notice = Some(Notice::NotQueued { kept: empty });
    }

    /// The draft of a thread, wherever it is at the moment.
    pub fn own_draft(&self, thread: Option<ThreadId>) -> Option<&TextEdit> {
        match thread.and_then(|it| self.changes.get(&it)) {
            Some(change) => change.draft.as_ref(),
            None => self.drafts.get(&thread),
        }
    }

    /// The files that wait with it.
    pub fn own_files(&self, thread: Option<ThreadId>) -> &[Attachment] {
        let attached = match thread.and_then(|it| self.changes.get(&it)) {
            Some(change) => change.attached.as_ref(),
            None => self.attached.get(&thread),
        };
        attached.map_or(&[], |it| &it.files)
    }

    /// Puts another one there.
    pub fn set_own_draft(&mut self, thread: ThreadId, draft: Option<(TextEdit, Attached)>) {
        let (draft, attached) = draft.unzip();
        if let Some(change) = self.changes.get_mut(&thread) {
            (change.draft, change.attached) = (draft, attached);
            return;
        }
        let key = Some(thread);
        match draft {
            Some(draft) => self.drafts.insert(key, draft),
            None => self.drafts.remove(&key),
        };
        match attached {
            Some(attached) => self.attached.insert(key, attached),
            None => self.attached.remove(&key),
        };
    }

    fn in_field(&self, thread: ThreadId) -> (String, Vec<Attachment>) {
        let key = Some(thread);
        let text = self.drafts.get(&key).map(chips::source).unwrap_or_default();
        let files = self.attached.get(&key).map(|it| it.files.clone()).unwrap_or_default();
        (text.trim().to_owned(), files)
    }

    fn give_back(&mut self, thread: ThreadId, change: Change) {
        let key = Some(thread);
        let mut draft = change.draft.unwrap_or_else(|| TextEdit::new(""));
        draft.focused = self.drafts.get(&key).is_some_and(|it| it.focused);
        self.drafts.insert(key, draft);
        match change.attached {
            Some(attached) => self.attached.insert(key, attached),
            None => self.attached.remove(&key),
        };
    }

    /// A message that waits in the open thread or in the one beside it.
    fn queued(&self, turn: TurnId) -> Option<(&Thread, &Queued)> {
        let mut threads = self.thread().into_iter().chain(self.aside());
        threads.find_map(|it| Some((it, it.queue.iter().find(|it| it.turn == turn)?)))
    }
}

/// Before which message it would go. The outer `None` says that there is no way further.
pub fn beside(thread: &Thread, turn: TurnId, up: bool) -> Option<Option<TurnId>> {
    let queue = &thread.queue;
    let at = queue.iter().position(|it| it.turn == turn)?;
    if up {
        return Some(Some(queue.get(at.checked_sub(1)?)?.turn));
    }
    queue.get(at + 1)?;
    Some(queue.get(at + 2).map(|it| it.turn))
}
