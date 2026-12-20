//! What can be done with a thread, and how the threads are grouped.

use std::time::Duration;

use crucible_kit::Look;
use crucible_proto::{ProjectId, ThreadId, ThreadState};
use crucible_theme::{font, icons, size};
use rune::{El, TextEdit, Tx, el, row, spacer, text};
use rune_kit::{Menu, MenuEntry, MenuItem, context_menu};

use super::button;
use crate::app::App;
use crate::overview::{self, Grouping, Only, Shelf, shelf};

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
    let part = |name: &str, key: &'static str, entries: Vec<MenuItem>| {
        MenuItem::new(name)
            .key(key)
            .submenu(entries.into_iter().map(MenuEntry::item).collect(), app.list.unfolded == Some(key))
            .on_submenu(move |app: &mut App, open| {
                if open {
                    app.list.unfolded = Some(key);
                } else if app.list.unfolded == Some(key) {
                    app.list.unfolded = None;
                }
            })
    };
    let only = &app.list.only;
    let of_project = |name: &str, key: String, project: Option<ProjectId>| {
        MenuItem::new(name)
            .key(key)
            .radio(only.project == project)
            .on_select(move |app: &mut App| app.limit(Only { project, ..app.list.only.clone() }))
    };
    let of_account = |name: &str, key: String, account: Option<String>| {
        MenuItem::new(name).key(key).radio(only.account == account).on_select(move |app: &mut App| {
            app.limit(Only { account: account.clone(), ..app.list.only.clone() });
        })
    };
    let projects = overview::projects(app).into_iter();
    let projects = projects.map(|it| of_project(&it.name, format!("only-{}", it.id), Some(it.id)));
    let projects =
        std::iter::once(of_project(texts.all_projects, "all-projects".into(), None)).chain(projects);
    let accounts = app.accounts.iter();
    let accounts = accounts.map(|it| of_account(&it.name, format!("only-{}", it.id), Some(it.id.clone())));
    let accounts = std::iter::once(of_account(texts.all_agents, "all-agents".into(), None)).chain(accounts);
    Menu::new("filter")
        .label(texts.group_and_filter)
        .trigger(button(&icons::FILTER, texts.group_and_filter, look, 24.0, 15.0))
        .open_state(&app.list.filter, |app: &mut App| &mut app.list.filter)
        .item(choice(texts.by_project, "by-project", Grouping::Project))
        .item(choice(texts.by_status, "by-status", Grouping::Status))
        .separator()
        .item(part(texts.project, "of-project", projects.collect()))
        .item(part(texts.agent, "of-agent", accounts.collect()))
        .build(&look.theme.kit, layer)
}

impl App {
    pub fn limit(&mut self, only: Only) {
        self.list.only = only;
        self.search_said();
    }
}

/// What the list is limited to, and the way back to everything.
pub fn limits(app: &App, look: &Look) -> Option<El> {
    let (only, texts) = (&app.list.only, look.texts);
    let project = only.project.and_then(|it| app.state.projects.get(&it)).map(|it| it.name.as_str());
    let account =
        app.accounts.iter().find(|it| Some(&it.id) == only.account.as_ref()).map(|it| it.name.as_str());
    let names: Vec<_> = project.into_iter().chain(account).collect();
    only.any().then(|| {
        let said = format!("{} {}", texts.only, names.join(" · "));
        row()
            .key("limits")
            .w_full()
            .h(size::ROW)
            .pl(10.0)
            .pr(3.0)
            .center_y()
            .child(text(said).font(font::SMALL).color(look.theme.frame_text).truncate().shrink())
            .child(spacer())
            .child(
                button(&icons::X, texts.show_all, look, 24.0, 14.0)
                    .key("show-all")
                    .on_press(|app: &mut App| app.limit(Only::default())),
            )
    })
}

impl App {
    /// The name of a thread becomes a field, wherever it stands in the list.
    pub fn rename_in_sidebar(&mut self, id: ThreadId, tx: &mut Tx) {
        let Some(thread) = self.state.threads.get(&id) else { return };
        self.sidebar = true;
        match shelf(self, thread) {
            Shelf::Active => {
                if let Some(project) = thread.project {
                    self.list.closed.remove(&project);
                }
            }
            Shelf::Snoozed => self.list.snoozed = true,
            Shelf::Settled => self.list.settled = true,
            Shelf::Archived => self.list.archived = true,
        }
        self.list.renaming = Some((id, TextEdit::new(&thread.title)));
        tx.focus_when_shown(RENAME, true);
    }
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
            app.rename_in_sidebar(id, tx);
        }));
    if app.can_mark_unread(id) {
        menu = menu.item(item(texts.mark_unread, "unread", App::mark_unread));
    }
    // Others would have to be loaded first.
    if app.open == Some(id) && !app.chat.items().is_empty() {
        menu = menu.item(MenuItem::new(texts.copy_thread).key("copy-thread").on_select_tx(
            move |app: &mut App, tx| {
                app.list.menu = None;
                app.copy_thread(texts, tx);
            },
        ));
    }
    menu = menu.separator();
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
        if app.can_move_thread(id) {
            menu = menu.item(item(texts.move_thread, "move", App::ask_to_move));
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
    let trusted = project.trusted;
    let distrust = trusted.then(|| {
        MenuItem::new(texts.distrust).key("distrust").on_select(move |app: &mut App| {
            app.list.project_menu = None;
            app.distrust(id);
        })
    });
    let menu = context_menu("project-menu", el(), Some(at))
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
        .item(MenuItem::new(texts.edit_actions).key("edit-actions").on_select_tx(
            move |app: &mut App, tx| {
                app.list.project_menu = None;
                app.edit_actions(id, tx);
            },
        ));
    let setup = trusted.then(|| {
        MenuItem::new(texts.worktree_setup).key("edit-setup").on_select_tx(move |app: &mut App, tx| {
            app.list.project_menu = None;
            app.edit_setup(id, tx);
        })
    });
    distrust
        .into_iter()
        .fold(setup.into_iter().fold(menu, |menu, it| menu.item(it)).separator(), |menu, it| menu.item(it))
        .item(MenuItem::new(texts.remove_project).key("remove").on_select(move |app: &mut App| {
            app.list.project_menu = None;
            app.remove_project(id);
        }))
        .build_overlay(&look.theme.kit, &mut layer);
    layer
}
