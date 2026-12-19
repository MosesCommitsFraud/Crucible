//! What can be done with a thread, and how the threads are grouped.

use std::time::Duration;

use crucible_kit::Look;
use crucible_proto::ThreadState;
use crucible_theme::{icons, size};
use rune::{El, TextEdit, el};
use rune_kit::{Menu, MenuItem, context_menu};

use super::button;
use crate::app::App;
use crate::overview::{Grouping, Shelf, shelf};

/// The field a thread is renamed in.
pub const RENAME: &str = "rename-field";

const HOUR: Duration = Duration::from_secs(60 * 60);

pub fn filter(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let choice = |name: &str, key: &str, grouping| {
        MenuItem::new(name)
            .key(key)
            .radio(app.list.grouping == grouping)
            .on_select(move |app: &mut App| app.list.grouping = grouping)
    };
    Menu::new("filter")
        .label(texts.group)
        .trigger(button(&icons::FILTER, texts.group, look, size::ROW, size::ICON))
        .open_state(&app.list.filter, |app: &mut App| &mut app.list.filter)
        .item(choice(texts.by_project, "by-project", Grouping::Project))
        .item(choice(texts.by_status, "by-status", Grouping::Status))
        .build(&look.theme.kit, layer)
}

/// The menu of the thread it was opened on.
pub fn thread_menu(app: &App, look: &Look) -> Vec<El> {
    let texts = look.texts;
    let mut layer = Vec::new();
    let Some((id, at)) = app.list.menu else { return layer };
    let Some(thread) = app.state.threads.get(&id) else { return layer };
    if app.list.marks.has(id) && app.marked().len() > 1 {
        let mut menu = context_menu("thread-menu", el(), Some(at))
            .label(texts.more)
            .on_close(|app: &mut App| app.list.menu = None);
        for (name, key, to) in [
            (texts.bring_back, "back", ThreadState::Active),
            (texts.settle, "settle", ThreadState::Settled),
            (texts.archive, "archive", ThreadState::Archived),
        ] {
            let item = MenuItem::new(name).key(key).aria_disabled(!app.can_move_marked(to));
            menu = menu.item(item.on_select(move |app: &mut App| {
                app.list.menu = None;
                app.move_marked(to);
            }));
        }
        menu.build_overlay(&look.theme.kit, &mut layer);
        return layer;
    }
    let item = |name: &str, key: &str, act: fn(&mut App, crucible_proto::ThreadId)| {
        MenuItem::new(name).key(key).on_select(move |app: &mut App| {
            app.list.menu = None;
            act(app, id);
        })
    };
    let busy = app.state.active_turn(id).is_some();
    let mut menu = context_menu("thread-menu", el(), Some(at))
        .label(texts.more)
        .on_close(|app: &mut App| app.list.menu = None)
        .item(item(if thread.pinned { texts.unpin } else { texts.pin }, "pin", App::pin))
        .item(MenuItem::new(texts.rename).key("rename").on_select_tx(move |app: &mut App, tx| {
            app.list.menu = None;
            let title = app.state.threads.get(&id).map_or("", |it| &it.title);
            app.list.renaming = Some((id, TextEdit::new(title)));
            tx.focus(RENAME, true);
        }))
        .separator();
    menu = match shelf(app, thread) {
        Shelf::Active => menu
            .item(item(texts.snooze_hour, "hour", |app, id| app.snooze(id, Some(HOUR))))
            .item(item(texts.snooze_day, "day", |app, id| app.snooze(id, Some(24 * HOUR))))
            .item(item(texts.snooze_week, "week", |app, id| app.snooze(id, Some(7 * 24 * HOUR)))),
        Shelf::Snoozed => menu.item(item(texts.bring_back, "back", |app, id| app.snooze(id, None))),
        Shelf::Settled | Shelf::Archived => {
            menu.item(item(texts.bring_back, "back", |app, id| app.settle(id, false)))
        }
    };
    if !busy {
        menu = menu.separator();
        if thread.state == ThreadState::Active {
            menu = menu.item(item(texts.settle, "settle", |app, id| app.settle(id, true)));
        }
        if thread.state != ThreadState::Archived {
            menu = menu.item(item(texts.archive, "archive", App::archive));
        }
        if app.can_remove_worktree(id) {
            menu = menu.item(item(texts.worktree_remove, "remove-worktree", App::remove_worktree));
        }
    }
    menu.build_overlay(&look.theme.kit, &mut layer);
    layer
}

/// The menu of the project it was opened on.
pub fn project_menu(app: &App, look: &Look) -> Vec<El> {
    let texts = look.texts;
    let mut layer = Vec::new();
    let Some((id, at)) = app.list.project_menu else { return layer };
    let Some(project) = app.state.projects.get(&id) else { return layer };
    let root = project.root.clone();
    context_menu("project-menu", el(), Some(at))
        .label(texts.more)
        .on_close(|app: &mut App| app.list.project_menu = None)
        .item(MenuItem::new(texts.new_thread).key("new").on_select(move |app: &mut App| {
            app.list.project_menu = None;
            app.new_thread(Some(id));
        }))
        .item(MenuItem::new(texts.open_folder).key("folder").on_select_tx(move |app: &mut App, tx| {
            app.list.project_menu = None;
            let _ = tx.open_path(&root);
        }))
        .item(MenuItem::new(texts.edit_actions).key("edit-actions").on_select_tx(move |app: &mut App, tx| {
            app.list.project_menu = None;
            app.edit_actions(id, tx);
        }))
        .separator()
        .item(MenuItem::new(texts.remove_project).key("remove").on_select(move |app: &mut App| {
            app.list.project_menu = None;
            app.remove_project(id);
        }))
        .build_overlay(&look.theme.kit, &mut layer);
    layer
}
