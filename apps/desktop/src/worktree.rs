//! Removing a thread's own worktree, and what would be lost with it.

use crucible_kit::{Look, button};
use crucible_proto::ThreadId;
use crucible_theme::{font, size};
use rune::{El, ScrollSpec, col, row, spacer, text};
use rune_kit::Dialog;

use crate::app::{App, Notice};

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
    let lines = shown.map(|(index, it)| line(it.clone()).key(index.to_string()));
    let more = unsaved.lost.len().saturating_sub(MOST);
    let lost = col()
        .key("lost")
        .w_full()
        .max_h(240.0)
        .px(12.0)
        .py(8.0)
        .gap(4.0)
        .radius(size::CONTROL_RADIUS)
        .border(1.0, theme.line)
        .scroll(ScrollSpec::default())
        .children(lines)
        .children((more > 0).then(|| line(format!("+{more}")).key("more")));
    let buttons = row()
        .key("buttons")
        .w_full()
        .gap(8.0)
        .child(spacer())
        .child(
            button(look, texts.worktree_discard, false, true, |app: &mut App| app.discard_worktree())
                .key("discard"),
        )
        .child(button(look, texts.worktree_keep, true, true, |app: &mut App| app.unsaved = None).key("keep"));
    Dialog::alert("unsaved", texts.worktree_unsaved)
        .open(true)
        .width(480.0)
        .fit()
        .body_padded(true)
        .on_close(|app: &mut App| app.unsaved = None)
        .child(
            col()
                .w_full()
                .gap(16.0)
                .child(text(texts.worktree_lost).key("why").font(font::UI).color(theme.muted).wrap())
                .child(lost)
                .child(buttons),
        )
        .build(&theme.kit, layer);
}
