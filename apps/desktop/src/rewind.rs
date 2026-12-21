//! Going back to an earlier message of a conversation, and going on from one in another thread.

use crucible_kit::{Look, word};
use crucible_proto::{Attachment, Command, ThreadId, TurnId};
use crucible_theme::{font, icons, size};
use rune::{El, TextEdit, Tx, icon, row, spacer, text};

use crate::app::App;
use crate::branch;

/// The message that is written again once the daemon has gone back or made the other thread.
pub struct Coming {
    thread: ThreadId,
    /// Goes back to this turn. `None` for another thread.
    turn: Option<TurnId>,
    said: (String, Vec<Attachment>),
}

impl App {
    /// Whether the agent of the open thread can go on from an earlier place at all.
    pub fn forks(&self) -> bool {
        self.open.is_some() && self.account().is_some_and(|it| it.capabilities.fork)
    }

    pub fn can_rewind(&self, turn: TurnId) -> bool {
        self.forks()
            && self.open.is_some_and(|it| self.state.active_turn(it).is_none())
            && self.chat.can_go_on(turn)
    }

    pub fn rewound(&self) -> Option<TurnId> {
        self.thread().and_then(|it| it.rewound.as_ref()).map(|it| it.turn)
    }

    /// The last message that is still shown.
    pub fn takes_back(&self) -> Option<TurnId> {
        let (asked, rewound) = (self.chat.asked(), self.rewound());
        let shown = asked.iter().take_while(|it| Some(**it) != rewound);
        shown.last().copied().filter(|it| self.forks() && self.chat.can_go_on(*it))
    }

    fn said(&self, turn: TurnId) -> (String, Vec<Attachment>) {
        self.chat.said(turn).map(|(text, files)| (text.to_owned(), files.to_vec())).unwrap_or_default()
    }

    /// Takes back this message and all after it. It can be written anew then, or everything be brought back.
    pub fn rewind(&mut self, turn: TurnId, tx: &mut Tx) {
        let Some(thread) = self.open else { return };
        self.coming = Some(Coming { thread, turn: Some(turn), said: self.said(turn) });
        self.run(Command::GoBack { thread, turn: Some(turn) });
        self.write(tx);
    }

    pub fn bring_back(&mut self) {
        let Some(thread) = self.open else { return };
        self.coming = None;
        self.forget_words();
        self.run(Command::GoBack { thread, turn: None });
    }

    /// The message that was taken back leaves the composer, unless it was changed there.
    fn forget_words(&mut self) {
        let Some(said) = self.rewound().map(|it| self.said(it)) else { return };
        if self.draft().text.trim() == said.0.trim() {
            *self.draft_mut() = TextEdit::new("");
            if self.attached() == said.1 {
                self.attached.remove(&self.open);
            }
        }
    }

    /// Another thread that says the same until this turn, or all of it.
    pub fn fork(&mut self, before: Option<TurnId>) {
        self.fork_with(before, None);
    }

    /// Whether another thread can go on from after this turn.
    pub fn can_fork_after(&self, turn: TurnId) -> bool {
        match self.chat.after(turn) {
            Some(next) => self.can_rewind(next),
            None => self.forks() && !self.chat.working(),
        }
    }

    /// Another thread that goes on from the answer of this turn.
    pub fn fork_after(&mut self, turn: TurnId) {
        let before = self.chat.after(turn);
        self.fork(before);
        // Unlike before a message, nothing is to be written again.
        if let Some(coming) = &mut self.coming {
            coming.said = Default::default();
        }
    }

    /// The same with the files from back then, in a worktree of its own.
    pub fn fork_apart(&mut self, before: TurnId) {
        let id = ThreadId::new();
        let name = branch::name(&self.said(before).0, id);
        self.fork_with(Some(before), Some((id, name)));
    }

    fn fork_with(&mut self, before: Option<TurnId>, apart: Option<(ThreadId, String)>) {
        let Some(thread) = self.open else { return };
        let said = before.map(|it| self.said(it)).unwrap_or_default();
        let (id, branch) = apart.map_or((ThreadId::new(), None), |(id, name)| (id, Some(name)));
        self.coming = Some(Coming { thread: id, turn: None, said });
        self.run(Command::Fork { id, thread, before, branch });
    }

    /// Follows the daemon: the chat shows what is left, and the message is there to be changed.
    pub fn arrived(&mut self) {
        let is_there = self.coming.as_ref().is_some_and(|it| match it.turn {
            Some(turn) => self.open == Some(it.thread) && self.rewound() == Some(turn),
            None => self.state.threads.contains_key(&it.thread),
        });
        if let Some(it) = self.coming.take_if(|_| is_there) {
            if it.turn.is_none() {
                self.open(it.thread);
            } else if let Some(before) = self.chat.rewound()
                && self.draft().text.trim() == self.said(before).0.trim()
            {
                *self.draft_mut() = TextEdit::new("");
                self.attached.remove(&self.open);
            }
            self.write_again(it.said.0, it.said.1);
        }
        self.chat.rewind(self.rewound());
    }
}

/// Says above the composer what was taken back, and how it comes back.
pub fn bar(app: &App, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let turn = app.rewound()?;
    let count = app.chat.asked().iter().skip_while(|it| **it != turn).count().max(1);
    let files = app
        .can_restore()
        .then(|| word(look, texts.files_too).key("files").on_press(move |app: &mut App| app.go_back(turn)));
    let said = text((texts.taken_back)(count)).font(font::UI).color(theme.muted).truncate().shrink();
    Some(
        row()
            .key("rewound")
            .w_full()
            .h(size::ROW + 8.0)
            .pl(14.0)
            .pr(8.0)
            .gap(8.0)
            .center_y()
            .child(icon(&icons::ARROW_BACK_UP, size::ICON).color(theme.muted).a11y_hidden())
            .child(said)
            .child(spacer())
            .children(files)
            .child(word(look, texts.bring_back_messages).key("bring-back").on_press(App::bring_back)),
    )
}
