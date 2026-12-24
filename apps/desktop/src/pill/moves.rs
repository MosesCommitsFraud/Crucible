//! What the pill remembers, and that it also moves for what no input of the user has caused.

use std::cell::Cell;

use crucible_proto::{RequestId, ThreadId, TurnId};
use rune::Tx;

use super::Done;
use crate::app::App;

/// What makes the pill another one.
#[derive(Clone, PartialEq, Eq)]
struct Face {
    thread: Option<ThreadId>,
    request: Option<(RequestId, bool, usize)>,
    works: bool,
    done: bool,
    problem: bool,
    background: usize,
    voice: bool,
}

#[derive(Default)]
pub struct Moves {
    face: Option<Face>,
    /// The next drawing moves the pill and nothing in the conversation.
    lands: Cell<bool>,
    /// The turn that was seen at work last.
    pub(super) live: Option<(ThreadId, TurnId)>,
    pub(super) done: Option<Done>,
}

impl App {
    /// The framework draws at once what no input has caused, unless it is told otherwise.
    pub fn move_pill(&mut self, tx: &mut Tx) {
        let request = self.to_answer().map(|it| {
            (it.request.id, self.chat.is_question_folded(it.request.id), self.chat.question_at(it.request.id))
        });
        let face = Face {
            thread: self.open,
            request,
            works: self.chat.working(),
            done: self.pill.done.is_some(),
            problem: self.problem.is_some(),
            background: self.thread().map_or(0, |it| it.background.len()),
            voice: self.voice.busy(),
        };
        let before = self.pill.face.replace(face.clone());
        // Another thread is there at once, with its pill.
        if before.is_some_and(|it| it.thread == face.thread && it != face) {
            tx.animated();
            self.pill.lands.set(true);
        }
    }

    /// Whether the conversation keeps still while the pill moves.
    pub fn lands_at_once(&self) -> bool {
        self.pill.lands.take()
    }
}
