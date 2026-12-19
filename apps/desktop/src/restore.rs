//! Bringing a thread's files back to how they were before a turn, or single ones to before the changes shown.

use crucible_diff::{Source, Touched, touched};
use crucible_kit::{Look, counts, file_name};
use crucible_proto::{Changes, Command, Kept, Section, ThreadId, TurnId};
use rune::{El, row, spacer};

use crate::app::{App, Notice};
use crate::confirm::Confirm;

/// What going back would undo, until the user decided.
pub struct GoingBack {
    pub thread: ThreadId,
    pub to: Kept,
    pub files: Vec<Touched>,
}

impl App {
    /// Only in a worktree of its own, since nobody else works there, and only while its agent rests.
    pub fn can_restore(&self) -> bool {
        self.open.is_some_and(|it| self.can_remove_worktree(it))
    }

    pub fn is_kept(&self, turn: TurnId) -> bool {
        self.thread().is_some_and(|it| it.kept.contains(&turn))
    }

    /// The files from before the turn stay for good, or expire like all others again.
    pub fn keep_files(&mut self, turn: TurnId) {
        if let Some(thread) = self.open {
            self.run(Command::KeepFiles { thread, turn, keep: !self.is_kept(turn) });
        }
    }

    /// Asks what has changed since the turn began. The answer opens the dialog.
    pub fn go_back(&mut self, turn: TurnId) {
        if let (Some(thread), Some(link)) = (self.open, &self.link) {
            link.changes_since(thread, Kept::Before { turn });
        }
    }

    pub fn may_go_back(&mut self, thread: ThreadId, to: Kept, changes: Option<Changes>) {
        if self.open != Some(thread) {
            return;
        }
        match changes {
            Some(changes) => {
                self.going_back = Some(GoingBack { thread, to, files: touched(&changes.patch) });
            }
            None => self.list.notice = Some(Notice::NotKept),
        }
    }

    pub fn restore(&mut self) {
        if let (Some(it), Some(link)) = (self.going_back.take(), &self.link) {
            link.restore(it.thread, it.to);
        }
    }

    /// Whether the agent rests. The daemon also knows about others in the same folder.
    pub fn can_discard(&self) -> bool {
        let resting = self.open.is_some_and(|it| self.state.active_turn(it).is_none());
        // What a commit changed may have been changed again since.
        resting && !matches!(self.review.source(), Source::Commit(_))
    }

    /// Asks nothing first, since it can be undone.
    pub fn discard(&mut self, paths: Vec<String>, section: Option<Section>) {
        let (Some(thread), Some(link)) = (self.open, &self.link) else { return };
        let since = match self.review.source() {
            Source::LastTurn => self.state.turns.get(&thread).map(|it| Kept::Before { turn: it.id }),
            Source::Uncommitted => Some(Kept::Committed),
            Source::Thread | Source::Commit(_) => None,
        };
        link.discard(thread, since, paths, section);
    }

    pub fn discarded(&mut self, thread: ThreadId, paths: Vec<String>, since: Option<Kept>, before: Kept) {
        let undone = matches!(since, Some(Kept::Restored { .. }));
        self.list.notice = (!undone).then_some(Notice::Discarded(thread, paths, before));
        if self.open == Some(thread) {
            self.look_at_changes();
        }
    }

    pub fn restored(&mut self, thread: ThreadId, before: Kept) {
        self.list.notice = Some(Notice::Restored(thread, before));
        if self.open == Some(thread) {
            self.look_at_changes();
        }
    }
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    let Some(back) = &app.going_back else { return };
    let line = |it: &Touched| {
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .children(file_name(look, &it.path))
            .child(spacer())
            .children(counts(look, it.added, it.removed))
    };
    let lines: Vec<El> =
        back.files.iter().enumerate().map(|(index, it)| line(it).key(index.to_string())).collect();
    let close = |app: &mut App| app.going_back = None;
    let nothing = lines.is_empty();
    Confirm {
        key: "going-back",
        title: texts.restore,
        why: if nothing { texts.restore_nothing } else { texts.restore_detail },
        lines,
        cancel: (if nothing { texts.close } else { texts.cancel }, close),
        act: (!nothing).then_some((texts.restore_yes, App::restore)),
        harmless: true,
    }
    .show(look, layer);
}
