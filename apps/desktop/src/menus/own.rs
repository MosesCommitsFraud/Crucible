//! Crucible's own commands. Their names are the same in every language.

use crucible_kit::Texts;
use crucible_proto::{COMPACT, Command, Delivery};
use rune::Tx;

use crate::app::App;
use crate::picker::efforts_of;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Own {
    Model,
    Effort,
    Mode,
    Fork,
    Side,
    /// The same, as others call it.
    Btw,
    Undo,
    Redo,
    Compact,
    Goal,
    Clear,
    Worktree,
    Secret,
}

impl Own {
    pub const ALL: [Self; 13] = [
        Self::Model,
        Self::Effort,
        Self::Mode,
        Self::Fork,
        Self::Side,
        Self::Btw,
        Self::Undo,
        Self::Redo,
        Self::Compact,
        Self::Goal,
        Self::Clear,
        Self::Worktree,
        Self::Secret,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Model => "model",
            Self::Effort => "effort",
            Self::Mode => "permissions",
            Self::Fork => "fork",
            Self::Side => "side",
            Self::Btw => "btw",
            Self::Undo => "undo",
            Self::Redo => "redo",
            Self::Compact => "compact",
            Self::Goal => "goal",
            Self::Clear => "clear",
            Self::Worktree => "worktree",
            Self::Secret => "secret",
        }
    }

    pub fn detail(self, app: &App, texts: &Texts) -> &'static str {
        match self {
            Self::Model => texts.slash_model,
            Self::Effort => texts.slash_effort,
            Self::Mode => texts.slash_mode,
            Self::Fork => texts.slash_fork,
            Self::Side => texts.slash_side,
            Self::Btw => texts.slash_btw,
            Self::Undo => texts.slash_undo,
            Self::Redo => texts.slash_redo,
            Self::Compact => texts.slash_compact,
            Self::Goal => texts.slash_goal,
            Self::Clear => texts.slash_clear,
            Self::Worktree if app.thread().is_some_and(|it| it.branch.is_some()) => texts.move_to_folder,
            Self::Worktree => texts.move_to_worktree,
            Self::Secret => texts.slash_secret,
        }
    }
}

impl App {
    pub(super) fn has(&self, own: Own) -> bool {
        match own {
            Own::Model => self.account().is_some_and(|it| !it.models.is_empty()),
            Own::Effort => !efforts_of(self).is_empty(),
            Own::Mode => self.account().is_some(),
            Own::Worktree => self.open.is_some_and(|it| self.has_other_place(it)),
            Own::Undo => self.takes_back().is_some(),
            Own::Redo => self.rewound().is_some(),
            Own::Side | Own::Btw => self.can_ask_aside(),
            Own::Clear => self.can_clear(),
            Own::Secret => self.can_add_key(),
            Own::Fork => self.forks() && !self.chat.asked().is_empty(),
            // Claude Code lists its own.
            Own::Goal => self.account().is_some_and(|it| it.provider == "codex"),
            // Without a session there is nothing to shorten.
            Own::Compact => self.thread().is_some_and(|it| it.native.is_some()) && self.untrusted().is_none(),
        }
    }

    /// Whether this only works once the agent is done. It is shown nevertheless, so that nobody looks for it.
    pub(super) fn waits(&self, own: Own) -> bool {
        matches!(own, Own::Worktree | Own::Compact | Own::Undo | Own::Fork)
            && self.open.is_some_and(|it| self.state.active_turn(it).is_some())
    }

    pub fn can_compact(&self) -> bool {
        self.has(Own::Compact)
    }

    pub fn compacts_later(&self) -> bool {
        self.waits(Own::Compact)
    }

    pub fn compact_now(&mut self) {
        let Some(thread) = self.open else { return };
        let (text, attachments) = (COMPACT.to_owned(), Vec::new());
        self.run(Command::Send { thread, text, attachments, delivery: Delivery::Queue });
    }

    pub(super) fn do_own(&mut self, own: Own, tx: &mut Tx) {
        match (own, self.open) {
            (Own::Model, _) => self.pick(tx),
            (Own::Effort, _) => self.pick_effort(tx),
            (Own::Mode, _) => self.open_modes(tx),
            (Own::Worktree, Some(thread)) => self.ask_to_move(thread),
            (Own::Compact, Some(_)) => self.compact_now(),
            (Own::Undo, _) => {
                if let Some(turn) = self.takes_back() {
                    self.rewind(turn, tx);
                }
            }
            (Own::Redo, _) => self.bring_back(),
            (Own::Clear, _) => self.clear_session(),
            (Own::Secret, _) => self.add_key(tx),
            (Own::Fork, _) => self.fork(None),
            // What they need is written behind them.
            (Own::Side | Own::Btw | Own::Goal, _) | (Own::Worktree | Own::Compact, None) => {}
        }
    }
}
