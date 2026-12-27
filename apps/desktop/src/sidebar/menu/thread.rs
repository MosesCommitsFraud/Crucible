//! The menu of a thread.

use crucible_kit::Look;
use crucible_proto::{Thread, ThreadId, ThreadState};
use crucible_theme::icons;
use rune::{El, el};
use rune_kit::{MenuEntry, MenuItem, context_menu};

use super::{Submenu, apart, harmful, item, marked, more, snooze};
use crate::app::App;
use crate::others::Thing;
use crate::overview::{self, Shelf, shelf};
use crate::picker::Wish;
use crate::settings::Page;

pub fn thread_menu(app: &App, look: &Look) -> Vec<El> {
    let texts = look.texts;
    let mut layer = Vec::new();
    let Some((id, at)) = app.list.menu else { return layer };
    let Some(thread) = app.state.threads.get(&id) else { return layer };
    let menu =
        context_menu("thread-menu", el(), Some(at)).label(texts.more).on_close_tx(App::leave_thread_menu);
    let parts = if app.list.marks.has(id) && app.marked().len() > 1 {
        vec![marked::lines(app, look)]
    } else {
        vec![
            placing(app, thread, look),
            changing(app, thread, look),
            rest(app, thread, look),
            leaving(app, thread, look),
        ]
    };
    let mut parts = parts.into_iter();
    let first = parts.next().unwrap_or_default().into_iter().fold(menu, |menu, it| menu.item(it));
    parts
        .fold(first, |menu, part| part.into_iter().fold(menu.custom(apart(look)), |menu, it| menu.item(it)))
        .build_overlay(&look.theme.kit, &mut layer);
    layer
}

/// Does something with the thread once it is chosen.
fn does(item: MenuItem, id: ThreadId, act: fn(&mut App, ThreadId)) -> MenuItem {
    item.on_select(move |app: &mut App| {
        app.close_menu();
        act(app, id);
    })
}

/// The branch it works on, its own or the one its project is on.
fn branch(app: &App, thread: &Thread) -> Option<String> {
    let shared = || app.repositories.get(&thread.project?)?.as_ref()?.branch.clone();
    thread.branch.clone().or_else(shared)
}

/// Where it stands in the list.
fn placing(app: &App, thread: &Thread, look: &Look) -> Vec<MenuItem> {
    let (texts, id) = (look.texts, thread.id);
    let (glyph, name) =
        if thread.pinned { (&icons::PIN_OFF, texts.unpin_thread) } else { (&icons::PIN, texts.pin_thread) };
    let here = thread.project.is_some() && thread.gone.is_none();
    let beside = branch(app, thread).filter(|_| here).map(|branch| {
        let name = texts.new_thread_on.replacen("{}", &branch, 1);
        item(look, &icons::MESSAGE_SQUARE_PLUS, &name, "new-on-branch").on_select_tx(
            move |app: &mut App, tx| {
                app.close_menu();
                app.new_thread_beside(id, tx);
            },
        )
    });
    let mut lines: Vec<_> = beside.into_iter().collect();
    lines.push(does(item(look, glyph, name, "pin"), id, App::pin));
    let away = shelf(app, thread);
    lines.push(match away {
        Shelf::Active | Shelf::Snoozed => {
            let busy = app.state.active_turn(id).is_some();
            let settle = item(look, &icons::CIRCLE_CHECK, texts.settle, "settle").aria_disabled(busy);
            does(settle, id, |app, id| app.settle(id, true))
        }
        Shelf::Settled => {
            let back = item(look, &icons::UNDO_2, texts.unsettle, "back");
            does(back, id, |app, id| app.settle(id, false))
        }
        Shelf::Archived => {
            let back = item(look, &icons::UNDO_2, texts.bring_back, "back");
            does(back, id, |app, id| app.settle(id, false))
        }
    });
    if away == Shelf::Snoozed {
        lines.push(does(item(look, &icons::ALARM_CLOCK_OFF, texts.wake, "wake"), id, |app, id| {
            app.wake_thread(id)
        }));
    } else if app.can_snooze(id) {
        lines.push(snooze(app, look, texts.snooze, vec![id]));
    }
    lines
}

/// What it is called and how it is treated.
fn changing(app: &App, thread: &Thread, look: &Look) -> Vec<MenuItem> {
    let (texts, id) = (look.texts, thread.id);
    let rename =
        item(look, &icons::PENCIL, texts.rename_thread, "rename").on_select_tx(move |app: &mut App, tx| {
            app.rename_where_asked(id, tx);
            app.close_menu();
        });
    let mut lines = vec![rename];
    if app.writer(Wish::Writer).is_some() {
        let comes = app.retitling.contains(&id);
        let name = if comes { texts.new_title_comes } else { texts.new_title };
        let retitle = item(look, &icons::REFRESH, name, "retitle").disabled(comes);
        lines.push(does(retitle, id, App::write_title));
    }
    if app.can_mark_unread(id) {
        lines.push(does(item(look, &icons::MAIL_OPEN, texts.mark_unread, "unread"), id, App::mark_unread));
    }
    if app.can_relocate(id) {
        let busy = app.state.active_turn(id).is_some();
        let move_to = item(look, &icons::FOLDER, texts.move_to_project, "move-to").aria_disabled(busy);
        lines.push(does(move_to, id, App::ask_to_relocate));
    }
    if app.can_hand_over(id) {
        let goals = app.goals(&app.home_of(Thing::Thread(id))).into_iter().enumerate();
        let goals = goals.map(|(at, it)| {
            let line = item(look, it.picture, it.name, &format!("goal-{at}"));
            let line = it.first.into_iter().fold(line, MenuItem::shortcut);
            MenuEntry::item(line.on_select(move |app: &mut App| {
                app.close_menu();
                app.open(id);
                app.continue_on(id, it.goal.clone());
            }))
        });
        let there = item(look, &icons::HAND_OVER, texts.continue_on, "hand-over");
        lines.push(more(app, there, Submenu::Goals, goals.collect()));
    }
    if app.can_become_project(id) {
        let busy = app.state.active_turn(id).is_some();
        let into = item(look, &icons::FOLDER_PLUS, texts.into_project, "into-project").aria_disabled(busy);
        lines.push(does(into, id, App::become_project));
    }
    if let Some(project) = overview::project(app, thread) {
        let only = app.first_of(project.id);
        let all = app.scoped() == [only];
        let name = if all {
            texts.show_all_projects.to_owned()
        } else {
            texts.filter_by.replacen("{}", &app.title_of(project), 1)
        };
        lines.push(item(look, &icons::FOLDER_TREE, name, "filter").on_select(move |app: &mut App| {
            app.close_menu();
            app.limit_to(if all { Vec::new() } else { vec![only] });
        }));
    }
    let choice = |name, key, chosen, on: bool| {
        let line = MenuItem::new(name).key(key).selected(chosen);
        let line = if chosen { line.a11y_description(texts.marked) } else { line };
        MenuEntry::item(line.on_select(move |app: &mut App| {
            app.close_menu();
            app.settle_alone(id, on);
        }))
    };
    let ways = vec![
        choice(texts.as_settings_say, "as-settings-say", !thread.stays, true),
        choice(texts.never, "never", thread.stays, false),
    ];
    lines.push(more(app, item(look, &icons::TIMER, texts.auto_settle, "settling"), Submenu::Settling, ways));
    lines
}

/// What can be taken from it, and where its project is set up.
fn rest(app: &App, thread: &Thread, look: &Look) -> Vec<MenuItem> {
    let texts = look.texts;
    let copies = |glyph, name, key, said: String| {
        MenuEntry::item(item(look, glyph, name, key).on_select_tx(move |app: &mut App, tx| {
            app.close_menu();
            tx.copy(said.clone());
        }))
    };
    let mut ways = vec![copies(&icons::FOLDER, texts.path, "copy-path", thread.workdir.clone())];
    if let Some(branch) = branch(app, thread) {
        ways.push(copies(&icons::GIT_BRANCH, texts.branch_below, "copy-branch", branch));
    }
    // Before its first turn, nothing was said in it.
    if app.state.turns.contains_key(&thread.id) {
        let (whole, id) = (item(look, &icons::MESSAGE_SQUARE, texts.thread, "copy-thread"), thread.id);
        ways.push(MenuEntry::item(whole.on_select_tx(move |app: &mut App, tx| {
            app.close_menu();
            app.copy_thread(id, tx);
        })));
    }
    ways.push(copies(&icons::HASH, texts.thread_id, "copy-id", thread.id.to_string()));
    let mut lines = vec![more(app, item(look, &icons::COPY, texts.copy, "copy"), Submenu::Copy, ways)];
    if let Some(project) = thread.project {
        lines.push(item(look, &icons::SETTINGS, texts.project_settings, "project").on_select(
            move |app: &mut App| {
                app.close_menu();
                app.show_scope(Some(project));
                app.show_page(Page::Projects);
            },
        ));
    }
    lines
}

fn leaving(app: &App, thread: &Thread, look: &Look) -> Vec<MenuItem> {
    let (texts, id) = (look.texts, thread.id);
    let busy = app.state.active_turn(id).is_some();
    let archive = (thread.state != ThreadState::Archived).then(|| {
        let archive = item(look, &icons::ARCHIVE, texts.archive_thread, "archive").aria_disabled(busy);
        does(archive, id, App::archive)
    });
    let delete = harmful(look, &icons::TRASH, texts.delete, "delete");
    archive.into_iter().chain([does(delete, id, |app, id| app.ask_to_delete(vec![id]))]).collect()
}
