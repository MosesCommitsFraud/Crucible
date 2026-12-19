//! Removing a thread's own worktree, and what would be lost with it.

use crucible_kit::Look;
use crucible_proto::ThreadId;
use crucible_theme::font;
use rune::{El, text};

use crate::app::{App, Notice};
use crate::confirm::Confirm;

/// More than anybody reads before deciding.
const MOST: usize = 200;

/// A worktree that was not removed, because not everything in it is saved.
pub struct Unsaved {
    pub thread: ThreadId,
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
        if let Some(link) = &self.link {
            link.remove_worktree(thread, false);
        }
    }

    /// The user saw what is lost.
    pub fn discard_worktree(&mut self) {
        if let (Some(unsaved), Some(link)) = (self.unsaved.take(), &self.link) {
            link.remove_worktree(unsaved.thread, true);
        }
    }

    pub fn removed_worktree(&mut self, thread: ThreadId, lost: Vec<String>) {
        if !lost.is_empty() {
            self.unsaved = Some(Unsaved { thread, lost });
            return;
        }
        self.list.notice = Some(Notice::WorktreeRemoved);
        if self.open == Some(thread) {
            self.look_at_changes();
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
        cancel: (texts.worktree_keep, |app: &mut App| app.unsaved = None),
        act: Some((texts.worktree_discard, App::discard_worktree)),
        harmless: false,
    }
    .show(look, layer);
}
