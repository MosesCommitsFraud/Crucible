//! Moving a thread between the project's folder and a worktree of its own.

pub mod project;

use crucible_kit::{Look, button};
use crucible_proto::{Failure, ThreadId};
use crucible_theme::font;
use rune::{El, col, row, spacer, text};
use rune_kit::Dialog;

use crate::app::{App, Notice};
use crate::branch;

impl App {
    /// Not while the agent works.
    pub fn can_move_thread(&self, thread: ThreadId) -> bool {
        self.has_other_place(thread) && self.state.active_turn(thread).is_none()
    }

    /// Only between two places in one repository.
    pub fn has_other_place(&self, thread: ThreadId) -> bool {
        let Some(it) = self.state.threads.get(&thread) else { return false };
        let project = it.project.and_then(|it| self.state.projects.get(&it));
        // What is not known yet, the daemon finds out.
        let lacks_git = |id| self.repositories.get(id).is_some_and(Option::is_none);
        project.is_some_and(|it| it.trusted && !lacks_git(&it.id))
    }

    pub fn ask_to_move(&mut self, thread: ThreadId) {
        self.info = false;
        self.moving = Some(thread);
    }

    fn move_thread(&mut self, carry: bool) {
        let Some(id) = self.moving.take() else { return };
        let Some(thread) = self.state.threads.get(&id) else { return };
        let branch = thread.branch.is_none().then(|| branch::name(&thread.title, id));
        if let Some(link) = &self.link {
            link.move_thread(id, branch, carry);
        }
    }

    pub fn moved_thread(&mut self, thread: ThreadId, result: Result<(), Failure>) {
        match result {
            Ok(()) => {
                self.list.notice = Some(Notice::Moved);
                self.look_around(thread);
            }
            Err(problem) => self.problem = Some(problem),
        }
    }

    /// Its files are those of another branch now.
    pub fn switched(&mut self, thread: ThreadId, result: Result<(), Failure>) {
        match result {
            Ok(()) => self.look_around(thread),
            Err(problem) => self.problem = Some(problem),
        }
    }

    fn look_around(&mut self, thread: ThreadId) {
        if self.open == Some(thread) {
            self.look_at_project();
            self.look_at_changes();
            self.look_at_files();
        }
    }
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let (theme, texts) = (&look.theme, look.texts);
    let Some(thread) = app.moving.and_then(|it| app.state.threads.get(&it)) else { return };
    let (title, why) = match &thread.branch {
        Some(branch) => (texts.move_to_folder, texts.move_to_folder_detail.replace("{}", branch)),
        None => (texts.move_to_worktree, texts.move_to_worktree_detail.to_owned()),
    };
    let enabled = app.can_move_thread(thread.id);
    let close = |app: &mut App| app.moving = None;
    let buttons = row()
        .key("buttons")
        .w_full()
        .gap(8.0)
        .child(button(look, texts.cancel, false, true, close).key("cancel"))
        .child(spacer())
        .child(
            button(look, texts.move_clean, false, enabled, |app: &mut App| app.move_thread(false))
                .key("clean"),
        )
        .child(
            button(look, texts.move_with_changes, true, enabled, |app: &mut App| app.move_thread(true))
                .key("act"),
        );
    let body = col()
        .w_full()
        .gap(16.0)
        .child(text(why).key("why").font(font::UI).color(theme.text).wrap())
        .child(text(texts.move_detail).key("what").font(font::UI).color(theme.muted).wrap())
        .child(buttons);
    let dialog = Dialog::new("move", title)
        .layer_margin(crucible_theme::size::DIALOG_MARGIN)
        .open(true)
        .width(520.0)
        .fit()
        .body_padded(true)
        .on_close(close)
        .child(body);
    crate::sheet::over(dialog, look, layer);
}
