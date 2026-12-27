//! Bringing a thread's files back to how they were before a turn, or single ones to before the changes shown.

use crucible_diff::{Source, Touched, touched};
use crucible_kit::{Look, counts, file_name};
use crucible_proto::{Changes, Command, Kept, Origin, Section, ThreadId, TurnId};
use crucible_theme::font;
use rune::{El, row, spacer, text};

use crate::app::{App, Notice};
use crate::confirm::Confirm;

/// What going back would undo, until the user decided.
pub struct GoingBack {
    pub thread: ThreadId,
    pub to: Kept,
    pub files: Vec<Touched>,
    /// Folders that stay as they are.
    pub apart: Vec<String>,
}

impl App {
    /// Only in a worktree of its own, since nobody else works there, and only while its agent rests.
    pub fn can_restore(&self) -> bool {
        self.open.is_some_and(|it| self.can_remove_worktree(it))
    }

    /// Whether what a thread changed can be seen beside the chat.
    pub fn shows_changes(&self) -> bool {
        self.can_restore() || self.can_branch_off()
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

    /// In the project's own folder others may work too, so nothing is brought back there.
    pub fn can_branch_off(&self) -> bool {
        self.thread().is_some_and(|it| {
            let found = it.project.and_then(|it| self.repositories.get(&it));
            it.branch.is_none() && found.is_some_and(Option::is_some)
        })
    }

    /// A new thread that starts where this one was, with the same message to change.
    fn branch_off(&mut self, thread: ThreadId, turn: TurnId) {
        if self.can_rewind(turn) {
            return self.fork_apart(turn);
        }
        let said = self.chat.said(turn).map(|(text, files)| (text.to_owned(), files.to_vec()));
        self.new_thread(self.thread().and_then(|it| it.project));
        self.origin = Some(Origin { thread, turn });
        let (text, attachments) = said.unwrap_or_default();
        self.write_again(text, attachments);
    }

    /// Asks what has changed since the turn began. The answer opens the dialog, or a new thread.
    pub fn go_back(&mut self, turn: TurnId) {
        if !self.chat.is_whole() && self.chat.said(turn).is_none() {
            // What was said there is still to come, and is written anew then.
            return;
        }
        if let (Some(thread), Some(link)) = (self.open, &self.link) {
            link.changes_since(thread, Kept::Before { turn });
        }
    }

    pub fn may_go_back(&mut self, thread: ThreadId, to: Kept, changes: Option<Changes>) {
        if self.open != Some(thread) {
            return;
        }
        let shared = self.thread().is_some_and(|it| it.branch.is_none());
        match (changes, to) {
            (Some(_), Kept::Before { turn }) if shared => self.branch_off(thread, turn),
            (Some(changes), _) => {
                self.going_back =
                    Some(GoingBack { thread, to, files: touched(&changes.patch), apart: changes.apart });
            }
            (None, _) => self.list.notice = Some(Notice::NotKept),
        }
    }

    pub fn restore(&mut self) {
        if let (Some(it), Some(link)) = (self.going_back.take(), &self.link) {
            link.restore(it.thread, it.to);
        }
    }

    /// Whether another agent may have made some of the changes shown.
    pub fn shares_changes(&self) -> bool {
        let turn = self.open.and_then(|it| self.state.turns.get(&it));
        *self.review.source() == Source::LastTurn && turn.is_some_and(|it| it.shared)
    }

    /// Whether the agent rests. The daemon also knows about others in the same folder.
    pub fn can_discard(&self) -> bool {
        let resting = self.open.is_some_and(|it| self.state.active_turn(it).is_none());
        // What a commit or an earlier turn changed may have been changed again since.
        resting && !matches!(self.review.source(), Source::Commit(_) | Source::Turn { .. })
    }

    /// Asks nothing first, since it can be undone.
    pub fn discard(&mut self, paths: Vec<String>, section: Option<Section>) {
        let (Some(thread), Some(link)) = (self.open, &self.link) else { return };
        let since = match self.review.source() {
            Source::LastTurn => self.state.turns.get(&thread).map(|it| Kept::Before { turn: it.id }),
            Source::Uncommitted => Some(Kept::Committed),
            Source::Thread | Source::Turn { .. } | Source::Commit(_) => None,
        };
        link.discard(thread, since, paths, section, self.against().cloned());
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
    let mut lines: Vec<El> =
        back.files.iter().enumerate().map(|(index, it)| line(it).key(index.to_string())).collect();
    let close = |app: &mut App| app.going_back = None;
    let nothing = lines.is_empty();
    if !back.apart.is_empty() {
        let said = text(texts.restore_apart).font(font::UI).color(look.theme.muted).wrap();
        lines.push(said.key("apart").pt(if nothing { 0.0 } else { 8.0 }));
        let name = |it: &String| {
            row().w_full().gap(8.0).center_y().children(file_name(look, it)).key(format!("apart-{it}"))
        };
        lines.extend(back.apart.iter().map(name));
    }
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
