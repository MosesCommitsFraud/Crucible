//! Removing a thread's own worktree, and what would be lost with it.

use crucible_kit::Look;
use crucible_proto::{Failure, ThreadId};
use crucible_theme::font;
use rune::{El, text};

use crate::app::{App, Notice};
use crate::confirm::Confirm;

/// More than anybody reads before deciding.
const MOST: usize = 200;

/// Which worktree is meant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tree {
    Of(ThreadId),
    /// The folder of one that no thread knows any more.
    Left(String),
}

/// A worktree that was not removed, because not everything in it is saved.
pub struct Unsaved {
    pub tree: Tree,
    /// Paths, and commits that are on no branch.
    pub lost: Vec<String>,
}

impl App {
    /// Whether the thread has a worktree of its own that nobody uses right now.
    pub fn can_remove_worktree(&self, thread: ThreadId) -> bool {
        self.state.threads.get(&thread).is_some_and(|it| it.branch.is_some())
            && self.state.active_turn(thread).is_none()
    }

    pub fn remove_worktree(&mut self, thread: ThreadId) {
        self.remove_tree(Tree::Of(thread), false);
    }

    pub fn remove_tree(&mut self, tree: Tree, discard: bool) {
        let path = self.path_of(&tree);
        if let Some(link) = &self.link {
            self.storage.deleting.extend(path);
            link.remove_worktree(tree, discard);
        }
    }

    fn path_of(&self, tree: &Tree) -> Option<String> {
        match tree {
            Tree::Of(thread) => self.state.threads.get(thread).map(|it| it.workdir.clone()),
            Tree::Left(path) => Some(path.clone()),
        }
    }

    /// The user saw what is lost.
    pub fn discard_worktree(&mut self) {
        if let Some(unsaved) = self.unsaved.take() {
            self.remove_tree(unsaved.tree, true);
        }
    }

    fn keep_worktree(&mut self) {
        if let Some(unsaved) = self.unsaved.take() {
            self.done_with_tree(&unsaved.tree);
        }
    }

    pub fn removed_worktree(&mut self, tree: Tree, result: Result<Vec<String>, Failure>) {
        let path = self.path_of(&tree).unwrap_or_default();
        self.storage.deleting.remove(&path);
        match result {
            Ok(lost) if lost.is_empty() => {
                self.storage.worktree_gone(&path);
                self.list.notice = Some(Notice::WorktreeRemoved);
                if self.open.is_some_and(|it| tree == Tree::Of(it)) {
                    self.look_at_changes();
                }
                self.done_with_tree(&tree);
            }
            Ok(lost) => self.unsaved = Some(Unsaved { tree, lost }),
            Err(problem) => {
                self.problem = Some(problem);
                self.done_with_tree(&tree);
            }
        }
    }
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let (theme, texts) = (&look.theme, look.texts);
    let Some(unsaved) = &app.unsaved else { return };
    let line = |said: String| text(said).font(font::CODE).color(theme.text).wrap().wrap_anywhere();
    let shown = unsaved.lost.iter().take(MOST).enumerate();
    let mut lines: Vec<El> = shown.map(|(index, it)| line(it.clone()).key(index.to_string())).collect();
    let more = unsaved.lost.len().saturating_sub(MOST);
    if more > 0 {
        lines.push(line(format!("+{more}")).key("more"));
    }
    Confirm {
        key: "unsaved",
        title: texts.worktree_unsaved,
        why: texts.worktree_lost,
        lines,
        cancel: (texts.worktree_keep, App::keep_worktree),
        act: Some((texts.worktree_discard, App::discard_worktree)),
        harmless: false,
    }
    .show(look, layer);
}
