//! Projects and their threads, or only icons while it is collapsed.

use crucible_kit::Look;
use crucible_proto::{Project, ProjectId, Thread, ThreadState, TurnState};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, FileDialogOptions, Icon, ScrollSpec, Tx, col, el, icon, row, spacer, text};

use crate::app::{App, Connection};

pub fn sidebar(app: &App, look: &Look, lights: f32) -> El {
    let open = app.sidebar;
    let width = if open { size::SIDEBAR } else { size::RAIL };
    let body = if open { full(app, look) } else { rail(app, look) };
    col()
        .key("sidebar")
        .w(width)
        .h_full()
        .padding(size::CARD_INSET)
        .clip_rounded(0.0)
        .child(top(app, look, lights))
        .child(body.key(if open { "full" } else { "rail" }).w_full().grow(1.0).min_h(0.0))
}

/// Room for the window's own buttons, and the button that collapses the sidebar.
fn top(app: &App, look: &Look, lights: f32) -> El {
    let bar = row().key("top").w_full().h(size::HEADER).center_y().window_drag().pl(if app.sidebar {
        lights
    } else {
        0.0
    });
    if app.sidebar || lights == 0.0 { bar.child(spacer()).child(toggle(look)) } else { bar }
}

fn toggle(look: &Look) -> El {
    button(&icons::LAYOUT_SIDEBAR, look.texts.toggle_sidebar, look, size::ROW, size::ICON)
        .key("toggle")
        .on_press(|app: &mut App| app.sidebar = !app.sidebar)
}

fn button(glyph: &'static Icon, label: &str, look: &Look, side: f32, drawn: f32) -> El {
    row()
        .size(side, side)
        .center()
        .radius(size::CONTROL_RADIUS)
        .hover(look.theme.frame_hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .child(icon(glyph, drawn).color(look.theme.frame_text).a11y_hidden())
}

fn full(app: &App, look: &Look) -> El {
    let projects = app.state.projects.values().map(|project| group(app, project, look));
    let empty = app.state.projects.is_empty() && app.connection == Connection::Connected;
    col()
        .child(
            line(&icons::EDIT, look.texts.new_thread, app.open.is_none(), look)
                .key("new")
                .on_press(|app: &mut App| app.new_thread(None)),
        )
        .child(
            col()
                .key("projects")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .pt(12.0)
                .gap(12.0)
                .scroll(ScrollSpec::default())
                .role("tree")
                .label(look.texts.projects)
                .children(projects)
                .children(empty.then(|| hint(look.texts.no_threads, look).key("empty"))),
        )
        .children(connection(app, look))
        .child(
            line(&icons::FOLDER_PLUS, look.texts.add_project, false, look)
                .key("add")
                .on_press(|_: &mut App, tx: &mut Tx| pick_project(tx)),
        )
}

fn rail(app: &App, look: &Look) -> El {
    let action =
        |glyph, label, key: &str| button(glyph, label, look, size::RAIL_BUTTON, size::RAIL_ICON).key(key);
    let working = working(app).count();
    col()
        .gap(4.0)
        .items_center()
        .child(
            action(&icons::LAYOUT_SIDEBAR, look.texts.toggle_sidebar, "toggle")
                .on_press(|app: &mut App| app.sidebar = true),
        )
        .child(
            action(&icons::EDIT, look.texts.new_thread, "new").on_press(|app: &mut App| app.new_thread(None)),
        )
        .child(spacer())
        .children((working > 0).then(|| {
            row()
                .key("working")
                .size(size::RAIL_BUTTON, size::RAIL_BUTTON)
                .center()
                .gap(4.0)
                .child(crucible_kit::working(look, look.theme.frame_text))
                .child(text(working.to_string()).font(font::SMALL).color(look.theme.frame_muted))
        }))
        .child(
            action(&icons::FOLDER_PLUS, look.texts.add_project, "add")
                .on_press(|_: &mut App, tx: &mut Tx| pick_project(tx)),
        )
}

fn group(app: &App, project: &Project, look: &Look) -> El {
    let id = project.id;
    let mut threads: Vec<&Thread> = app
        .state
        .threads
        .values()
        .filter(|it| it.project == Some(id) && it.state != ThreadState::Archived)
        .collect();
    threads.sort_by_key(|it| (!it.pinned, std::cmp::Reverse(it.updated)));
    let heading = row()
        .key("heading")
        .w_full()
        .h(size::ROW)
        .pl(10.0)
        .center_y()
        .hover_group()
        .child(text(project.name.clone()).font(font::SMALL).color(look.theme.frame_muted).truncate().shrink())
        .child(spacer())
        .child(
            button(&icons::PLUS, look.texts.new_thread, look, 24.0, 14.0)
                .key("new")
                .group_opacity(0.0, 1.0)
                .on_press(move |app: &mut App| app.new_thread(Some(id))),
        );
    col()
        .key(id.to_string())
        .w_full()
        .gap(1.0)
        .child(heading)
        .children(threads.into_iter().map(|it| thread(app, it, look)))
}

fn thread(app: &App, thread: &Thread, look: &Look) -> El {
    let theme = &look.theme;
    let id = thread.id;
    let selected = app.open == Some(id);
    let waits = app.state.requests_of(id).next().is_some();
    let active = app.state.active_turn(id).is_some();
    let failed = app.state.turns.get(&id).is_some_and(|it| it.state == TurnState::Failed) && thread.unread;
    let title = if thread.title.is_empty() { look.texts.new_thread } else { &thread.title };
    let status = if waits {
        Some(icon(&icons::MESSAGE, 14.0).color(theme.frame_attention).label(look.texts.permission))
    } else if active {
        Some(crucible_kit::working(look, look.theme.frame_text))
    } else if failed {
        Some(icon(&icons::ALERT_TRIANGLE, 14.0).color(theme.frame_error).label(look.texts.turn_failed))
    } else if thread.unread {
        Some(el().size(6.0, 6.0).radius(3.0).fill(theme.frame_text))
    } else {
        None
    };
    let color = if selected || thread.unread || waits { theme.frame_text } else { theme.frame_muted };
    surface(selected, look)
        .key(id.to_string())
        .role("treeitem")
        .label(title)
        .child(text(title.to_owned()).key("title").font(font::UI).color(color).truncate().grow(1.0).shrink())
        .children(status.map(|it| row().key("status").size(16.0, 16.0).center().child(it)))
        .on_press(move |app: &mut App| app.open(id))
}

fn line(glyph: &'static Icon, label: &str, selected: bool, look: &Look) -> El {
    surface(selected, look)
        .role("button")
        .label(label)
        .child(icon(glyph, size::ICON).color(look.theme.frame_text).a11y_hidden())
        .child(text(label.to_owned()).font(font::UI).color(look.theme.frame_text).truncate().shrink())
}

fn surface(selected: bool, look: &Look) -> El {
    let line = row()
        .w_full()
        .h(size::ROW)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .cursor(Cursor::Pointer)
        .a11y_selected(selected)
        .focusable(true);
    if selected { line.fill(look.theme.frame_selected) } else { line.hover(look.theme.frame_hover) }
}

fn connection(app: &App, look: &Look) -> Option<El> {
    let said = match app.connection {
        Connection::Connected => return None,
        Connection::Connecting => look.texts.connecting,
        Connection::Lost => look.texts.disconnected,
    };
    Some(hint(said, look).key("connection").live_region(rune::LiveRegion::Polite))
}

fn hint(said: &str, look: &Look) -> El {
    text(said.to_owned()).font(font::SMALL).color(look.theme.frame_muted).wrap().px(10.0).py(6.0)
}

fn working(app: &App) -> impl Iterator<Item = &crucible_proto::ThreadId> {
    app.state.threads.keys().filter(|it| app.state.active_turn(**it).is_some())
}

fn pick_project(tx: &mut Tx) {
    tx.open_folder(FileDialogOptions::default(), |app: &mut App, chosen, _| match chosen {
        Ok(Some(folder)) => app.add_project(&folder),
        Ok(None) => {}
        Err(error) => app.problem = Some(error.to_string()),
    });
}

/// The name a new thread's project is shown with.
pub fn project_name(app: &App, project: Option<ProjectId>) -> Option<&str> {
    app.state.projects.get(&project?).map(|it| it.name.as_str())
}
