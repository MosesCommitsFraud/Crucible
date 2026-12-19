//! Where a new thread starts: the page of a project, with its threads and its actions below.

use crucible_kit::{Look, button, icon_button};
use crucible_proto::{Project, ProjectId, Thread};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, ScrollSpec, Tx, col, icon, row, spacer, text};
use rune_kit::{Combobox, ComboboxOption, Select, SelectOption};

use crate::app::{App, Connection};
use crate::emblem::emblem;
use crate::overview::{self, Shelf};
use crate::sidebar::{describe, symbol};

/// Instead of the id of a project.
const FREE: &str = "free";

/// What is listed below the composer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Listed {
    #[default]
    Threads,
    Actions,
}

/// `dock` is where the first message is written.
pub fn page(app: &App, look: &Look, dock: El, layer: &mut Vec<El>) -> El {
    let project = app.project().and_then(|it| app.state.projects.get(&it));
    let head = col()
        .key("head")
        .w_full()
        .gap(4.0)
        .child(row().w_full().child(name(app, project, look, layer)))
        .children(missing(app, look).map(|it| {
            text(it.to_owned()).key("missing").font(font::UI).color(look.theme.muted).wrap().px(8.0)
        }))
        .children(place(app, look, layer));
    let body = col()
        .key("project")
        .w_full()
        .max_w(look.chat)
        .shrink()
        .gap(12.0)
        .child(head)
        .child(dock)
        .children((project.is_some() || app.free).then(|| lists(app, project, look)));
    col()
        .key("main")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(row().w_full().px(24.0).pt(24.0).pb(24.0).justify_center().child(body))
}

fn missing<'a>(app: &'a App, look: &Look) -> Option<&'a str> {
    let texts = look.texts;
    if app.connection != Connection::Connected {
        None
    } else if app.state.projects.is_empty() && !app.free {
        Some(texts.first_project)
    } else if app.project().is_none() && !app.free {
        Some(texts.choose_project)
    } else if app.account().is_none() {
        Some(app.accounts.iter().find_map(|it| it.problem.as_deref()).unwrap_or(texts.no_agent))
    } else {
        None
    }
}

/// The name, which also leads to the other projects.
fn name(app: &App, project: Option<&Project>, look: &Look, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let projects = overview::projects(app).into_iter();
    let mut options: Vec<_> =
        projects.map(|it| ComboboxOption::new(it.id.to_string(), it.name.clone())).collect();
    options.push(ComboboxOption::new(FREE, texts.without_project));
    let chosen = if app.free { Some(FREE.to_owned()) } else { project.map(|it| it.id.to_string()) };
    let name = match project {
        Some(project) => &project.name,
        None if app.free => texts.without_project,
        None => texts.project,
    };
    let trigger = row()
        .h(40.0)
        .px(8.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.raised)
        .cursor(Cursor::Pointer)
        .children(project.map(|it| emblem(app, it, look, 24.0)))
        .child(text(name.to_owned()).key("name").font(font::TITLE).color(theme.text).truncate().shrink())
        .child(icon(&icons::CHEVRON_DOWN, size::ICON).color(theme.muted).a11y_hidden());
    Combobox::new("place", &app.places, &options, |app: &mut App| &mut app.places)
        .label(texts.projects)
        .current(chosen.as_deref())
        .search_placeholder(texts.search)
        .empty_message(texts.nothing_found)
        .width(320.0)
        .trigger(trigger)
        .on_choose(|app: &mut App, id, _| {
            let chosen = app.state.projects.keys().copied().find(|it| it.to_string() == id);
            if chosen.is_some() || id == FREE {
                app.choose_project(chosen);
            }
        })
        .build(&theme.kit, layer)
}

/// Where a new thread works. An open one says it in its infos.
fn place(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    app.project()?;
    let glyph = icon(&icons::GIT_BRANCH, 14.0).color(look.theme.muted).a11y_hidden();
    let line = row().key("where").w_full().min_h(size::ROW).pl(8.0).center_y();
    if app.origin.is_some() {
        let said = text(look.texts.earlier_files).font(font::UI_MEDIUM).color(look.theme.text);
        let not = icon_button(look, &icons::X, look.texts.current_files)
            .key("no-origin")
            .on_press(|app: &mut App| app.origin = None);
        return Some(line.gap(6.0).child(glyph).child(said.truncate().shrink()).child(not));
    }
    if app.lacks_git() {
        let said = text(look.texts.without_git).font(font::SMALL).color(look.theme.muted);
        return Some(line.child(said.key("without-git").truncate().shrink()));
    }
    // Its place is there before anything is known, so that nothing below it moves.
    let Some(spot) = spot(app, look, layer) else { return Some(line) };
    Some(line.child(glyph).child(spot).children(base(app, look, layer)))
}

/// The project's own folder, or a worktree for this thread alone. Without Git there is only the folder.
fn spot(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    const APART: &str = "apart";
    let texts = look.texts;
    let here = match &app.repository()?.branch {
        Some(branch) => format!("{} ({branch})", texts.project_folder),
        None => texts.project_folder.into(),
    };
    let options = vec![SelectOption::new("here", here), SelectOption::new(APART, texts.own_worktree)];
    let select = Select::options("spot", options)
        .label(texts.workplace)
        .current(Some(if app.apart { APART } else { "here" }))
        .open_state(&app.spots, |app: &mut App| &mut app.spots)
        .on_choose(|app: &mut App, id, _| app.apart = id == APART)
        .build(&look.theme.kit, layer);
    Some(select)
}

/// The branch that a worktree of its own starts at, and is compared with later.
fn base(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let found = app.repository().filter(|it| app.apart && !it.branches.is_empty())?;
    let chosen = app.base().or(found.branch.as_ref());
    let name = chosen.map_or_else(|| texts.no_branch.to_owned(), |it| format!("{} {it}", texts.from_branch));
    let options: Vec<ComboboxOption> =
        found.branches.iter().map(|it| ComboboxOption::new(it.clone(), it.clone())).collect();
    let trigger = row()
        .h(size::ROW)
        .px(8.0)
        .gap(4.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.raised)
        .cursor(Cursor::Pointer)
        .child(text(name).font(font::UI_MEDIUM).color(theme.text).truncate().shrink())
        .child(icon(&icons::CHEVRON_DOWN, 14.0).color(theme.muted).a11y_hidden());
    let choice = Combobox::new("base", &app.bases, &options, |app: &mut App| &mut app.bases)
        .label(texts.base_branch)
        .current(chosen.map(String::as_str))
        .search_placeholder(texts.search_branch)
        .empty_message(texts.nothing_found)
        .width(320.0)
        .trigger(trigger)
        .on_choose(|app: &mut App, id, _| app.base = Some(id.to_owned()))
        .build(&theme.kit, layer);
    Some(row().key("base-place").min_w(0.0).shrink().child(choice))
}

fn lists(app: &App, project: Option<&Project>, look: &Look) -> El {
    let texts = look.texts;
    let tab = |name: &str, key: &str, listed: Listed| {
        let shown = app.listed == listed;
        let color = if shown { look.theme.text } else { look.theme.muted };
        row()
            .key(key.to_owned())
            .h(size::ROW)
            .px(10.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .hover_fill(look.theme.raised)
            .cursor(Cursor::Pointer)
            .role("tab")
            .label(name.to_owned())
            .a11y_selected(shown)
            .focusable(true)
            .child(text(name.to_owned()).font(font::UI_MEDIUM).color(color))
            .on_press(move |app: &mut App| app.listed = listed)
    };
    let tabs = row()
        .key("lists")
        .w_full()
        .role("tablist")
        .child(tab(texts.threads, "threads-tab", Listed::Threads))
        // Only a project has any.
        .children(project.map(|_| tab(texts.actions, "actions-tab", Listed::Actions)));
    let list = match project.filter(|_| app.listed == Listed::Actions) {
        Some(project) => actions(project, look),
        None => threads(app, project.map(|it| it.id), look),
    };
    col().key("below").w_full().pt(12.0).gap(4.0).child(tabs).child(list)
}

/// The threads of this project alone, whatever the sidebar is limited to.
fn threads(app: &App, project: Option<ProjectId>, look: &Look) -> El {
    let texts = look.texts;
    let of = |shelf| overview::all_of(app, project, shelf);
    let (active, snoozed, settled) = (of(Shelf::Active), of(Shelf::Snoozed), of(Shelf::Settled));
    let list = col().key("threads").w_full().gap(1.0);
    if active.is_empty() && snoozed.is_empty() && settled.is_empty() {
        return list.child(hint(texts.no_threads, look));
    }
    let away = [("snoozed", texts.snoozed, snoozed), ("settled", texts.settled, settled)];
    let away = away.into_iter().filter(|it| !it.2.is_empty()).map(|(key, name, threads)| {
        let heading = row()
            .key("heading")
            .h(size::ROW)
            .px(10.0)
            .gap(6.0)
            .center_y()
            .child(text(name).font(font::SMALL).color(look.theme.muted))
            .child(text(threads.len().to_string()).font(font::SMALL).color(look.theme.muted));
        // Older ones are found by searching.
        let rows = threads.into_iter().take(20).map(|it| thread(app, it, look));
        col().key(key).w_full().pt(8.0).gap(1.0).child(heading).children(rows)
    });
    list.children(active.into_iter().map(|it| thread(app, it, look))).children(away)
}

fn thread(app: &App, thread: &Thread, look: &Look) -> El {
    let theme = &look.theme;
    let id = thread.id;
    let status = overview::status(app, thread);
    let title = if thread.title.is_empty() { look.texts.new_thread } else { &thread.title };
    let said = describe(status, thread.unread, app.now, look);
    line(id.to_string(), look)
        .role("button")
        .label(format!("{title}, {said}"))
        .focusable(true)
        .cursor(Cursor::Pointer)
        .child(
            text(title.to_owned())
                .font(if thread.unread { font::UI_MEDIUM } else { font::UI })
                .color(theme.text)
                .truncate()
                .grow(1.0)
                .shrink(),
        )
        .children(
            thread.branch.as_ref().map(|it| {
                text(it.clone()).font(font::SMALL).color(theme.muted).truncate().max_w(200.0).shrink()
            }),
        )
        .children(
            overview::span(thread.updated, app.now).map(|it| text(it).font(font::SMALL).color(theme.muted)),
        )
        .child(row().w(size::ICON).justify_end().children(symbol(status, thread.unread, false, look)))
        .on_press(move |app: &mut App| app.open(id))
}

fn actions(project: &Project, look: &Look) -> El {
    let theme = &look.theme;
    let id = project.id;
    let edit = button(look, look.texts.edit_actions, false, true, move |app: &mut App, tx: &mut Tx| {
        app.edit_actions(id, tx);
    });
    let rows = project.actions.iter().enumerate().map(|(index, it)| {
        let held = if cfg!(target_os = "macos") { "⌃" } else { "Alt+" };
        let keys = (index < 9).then(|| format!("{held}{}", index + 1));
        line(format!("action-{index}"), look)
            .child(text(it.name.clone()).font(font::UI).color(theme.text).truncate().max_w(200.0))
            .child(text(it.command.clone()).font(font::CODE).color(theme.muted).truncate().grow(1.0).shrink())
            .children(keys.map(|it| text(it).font(font::SMALL).color(theme.muted)))
    });
    col()
        .key("actions-list")
        .w_full()
        .gap(1.0)
        .child(hint(look.texts.actions_detail, look))
        .children(rows)
        .child(row().w_full().pt(8.0).child(spacer()).child(edit.key("edit-actions")))
}

fn line(key: String, look: &Look) -> El {
    row()
        .key(key)
        .w_full()
        .h(size::ROW + 4.0)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover(look.theme.raised)
}

fn hint(said: &str, look: &Look) -> El {
    text(said.to_owned()).key("hint").font(font::UI).color(look.theme.muted).wrap().px(10.0).py(6.0)
}
