//! Projects and their threads, or only icons while it is collapsed.

use crucible_kit::Look;
use crucible_proto::{Project, Request, RequestKind, Thread, ThreadId, ThreadState, Time};
use crucible_theme::{font, icons, size};
use rune::{
    Color, Cursor, El, FileDialogOptions, Icon, PointerPress, ScrollSpec, TextEdit, Tx, col, el, icon, row,
    spacer, text,
};
use rune_kit::TextInput;

use crate::app::{App, Connection, Notice};
use crate::daemon;
use crate::emblem::emblem;
use crate::making;
use crate::marks;
use crate::overview::{self, Below, Grouping, Shelf, Status};
use crate::reason::own;
use crate::said;
use crate::settings::{self, Page};
use crate::sorting::{Row, sortable};

mod menu;

const SEARCH: &str = "sidebar-search";
/// Where the threads of a project start, next to its icon.
const NESTED: f32 = 34.0;

pub fn sidebar(app: &App, look: &Look, lights: f32, layer: &mut Vec<El>) -> El {
    let width = if app.spread() { size::SIDEBAR } else { size::RAIL };
    let (key, body) = match app.page {
        Some(page) => ("settings", settings::navigation(app, page, look)),
        None if app.sidebar => ("full", full(app, look, layer)),
        None => ("rail", rail(app, look, layer)),
    };
    col()
        .key("sidebar")
        .w(width)
        .h_full()
        .clip_rounded(0.0)
        .child(top(app, look, lights))
        .child(body.key(key).w_full().grow(1.0).min_h(0.0).px(size::INSET).pb(size::INSET))
}

/// The window's own buttons, what collapses the sidebar, and what starts a thread, in one line.
fn top(app: &App, look: &Look, lights: f32) -> El {
    let bar = row().key("top").w_full().h(size::HEADER).px(size::INSET).center_y().window_drag();
    if app.page.is_some() {
        return bar;
    }
    if !app.sidebar {
        return if lights == 0.0 { bar.justify_center().child(toggle(look)) } else { bar };
    }
    let find = button(&icons::SEARCH, look.texts.search, look, size::ROW, size::ICON);
    let new = button(&icons::EDIT, look.texts.new_thread, look, size::ROW, size::ICON);
    bar.pl(if lights > 0.0 { lights + 4.0 } else { size::INSET })
        .child(toggle(look))
        .child(spacer())
        .child(find.key("find").expanded(searches(app)).on_press(|app: &mut App, tx: &mut Tx| {
            if searches(app) {
                app.stop_search();
            } else {
                app.list.searching = true;
                tx.focus_when_shown(SEARCH, false);
            }
        }))
        .child(new.key("new").on_press(|app: &mut App| app.new_thread(None)))
}

fn toggle(look: &Look) -> El {
    button(&icons::LAYOUT_SIDEBAR, look.texts.toggle_sidebar, look, size::ROW, size::ICON)
        .key("toggle")
        .on_press(|app: &mut App| app.sidebar = !app.sidebar)
}

pub fn button(glyph: &'static Icon, label: &str, look: &Look, side: f32, drawn: f32) -> El {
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

fn full(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let search = app.list.search.text.trim();
    let list = if search.is_empty() { overview(app, look, layer) } else { results(app, search, look) };
    let foot = foot(app, look, layer);
    layer.extend(menu::thread_menu(app, look));
    layer.extend(menu::project_menu(app, look));
    col()
        .children(
            searches(app).then(|| row().key("tools").w_full().center_y().pb(4.0).child(find(app, look))),
        )
        .children(menu::limits(app, look))
        .child(
            col()
                .key("projects")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .pt(4.0)
                .pb(10.0)
                .gap(8.0)
                .scroll(ScrollSpec::default())
                .role("tree")
                .label(look.texts.projects)
                .children(list)
                .children(making::clones(app, look).filter(|_| search.is_empty())),
        )
        .children(connection(app, look))
        .children(marks::bar(app, look))
        .children(app.list.notice.as_ref().map(|it| notice(it, look)))
        .children(daemon::outdated(app, look))
        .children(app.storage_warning(look.texts).map(|it| {
            line(&icons::ALERT_TRIANGLE, &it, false, look)
                .key("storage-warning")
                .help(look.texts.storage)
                .on_press(|app: &mut App| app.show_page(Page::Storage))
        }))
        .child(foot)
}

/// The way to the settings, and how many agents are at work right now.
fn foot(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let theme = &look.theme;
    let working = overview::working(app).count();
    let working = (working > 0).then(|| {
        row()
            .key("working")
            .px(10.0)
            .gap(7.0)
            .center_y()
            .label(format!("{}: {working}", look.texts.works))
            .child(crucible_kit::working(look, theme.frame_accent))
            .child(text(working.to_string()).font(font::SMALL).color(theme.frame_muted))
    });
    let settings = line(&icons::SETTINGS, look.texts.settings, false, look);
    row()
        .key("foot")
        .w_full()
        .pt(size::INSET)
        .center_y()
        .child(settings.key("settings").min_w(0.0).shrink().on_press(App::toggle_settings))
        .children(working)
        .child(menu::filter(app, look, layer))
}

/// What the list shows, how it is sorted, and what adds to it.
fn shown(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let name = match app.list.grouping {
        Grouping::Project => texts.projects,
        Grouping::Status => texts.threads,
    };
    let add = button(&icons::PLUS, texts.add_project, look, 24.0, 15.0).key("add");
    row()
        .key("shown")
        .w_full()
        .h(24.0)
        .pl(10.0)
        .pr(3.0)
        .gap(2.0)
        .center_y()
        .child(text(name).font(font::SMALL_MEDIUM).color(look.theme.frame_muted).truncate().shrink())
        .child(spacer())
        .child(making::menu(app, add, look, layer))
}

fn find(app: &App, look: &Look) -> El {
    let theme = &look.theme;
    let field = TextInput::new(&app.list.search)
        .plain()
        .label(look.texts.search)
        .placeholder(look.texts.search)
        .width(None)
        .on_edit(|app: &mut App| &mut app.list.search)
        .on_change(|app: &mut App, _| app.search_said())
        .build(&theme.kit)
        .key(SEARCH);
    row()
        .key("search")
        .grow(1.0)
        .min_w(0.0)
        .h(size::ROW)
        .pl(8.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .fill(theme.frame_hover)
        .child(icon(&icons::SEARCH, 14.0).color(theme.frame_muted).a11y_hidden())
        .child(row().key("text").grow(1.0).min_w(0.0).child(field))
        .on_escape(|app: &mut App, _| app.stop_search())
}

fn searches(app: &App) -> bool {
    app.list.searching || !app.list.search.text.is_empty()
}

impl App {
    fn stop_search(&mut self) {
        self.list.searching = false;
        self.list.search = TextEdit::new("");
        self.search_said();
    }
}

fn results(app: &App, search: &str, look: &Look) -> Vec<El> {
    let (found, said) = (overview::matching(app, search), said::hits(app, look));
    if found.is_empty() && said.is_empty() {
        return vec![hint(look.texts.nothing_found, look).key("nothing")];
    }
    let mut lists = Vec::new();
    if !found.is_empty() {
        lists.push(section("found", found.into_iter().map(|it| thread(app, it, true, look)), None));
    }
    if !said.is_empty() {
        let heading = heading(look.texts.in_threads, said.len(), look);
        lists.push(section("said", said.into_iter(), Some(heading)));
    }
    lists
}

fn overview(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    let shown = shown(app, look, layer);
    if app.state.projects.is_empty() && app.state.threads.is_empty() {
        let connected = app.connection == Connection::Connected;
        let empty = connected.then(|| hint(texts.no_threads, look).key("empty"));
        return std::iter::once(shown).chain(empty).collect();
    }
    let mut list = Vec::new();
    if app.list.grouping == Grouping::Project {
        let waiting: Vec<_> = overview::waiting(app).collect();
        if !waiting.is_empty() {
            let heading = heading(texts.needs_you, waiting.len(), look);
            let rows = waiting.into_iter().map(|(request, thread)| asks(app, request, thread, look));
            list.push(section("needs-you", rows, Some(heading)));
        }
    }
    list.push(shown);
    let mut group = |key: &str, name: &str, threads: Vec<&Thread>| {
        if !threads.is_empty() {
            let heading = heading(name, threads.len(), look);
            list.push(section(key, threads.into_iter().map(|it| thread(app, it, true, look)), Some(heading)));
        }
    };
    match app.list.grouping {
        Grouping::Status => {
            let [waiting, working, resting] = overview::by_status(app);
            group("needs-you", texts.needs_you, waiting);
            group("works", texts.works, working);
            group("rests", texts.rests, resting);
        }
        Grouping::Project => {
            list.extend(overview::shown_projects(app).into_iter().map(|it| project(app, it, look)));
            let free = overview::without_project(app);
            if !free.is_empty() {
                let heading = heading(texts.without_project, free.len(), look);
                list.push(section(
                    "free",
                    free.into_iter().map(|it| thread(app, it, false, look)),
                    Some(heading),
                ));
            }
        }
    }
    let away = [
        ("snoozed", texts.snoozed, Shelf::Snoozed, app.list.snoozed),
        ("settled", texts.settled, Shelf::Settled, app.list.settled),
        ("archived", texts.archived, Shelf::Archived, app.list.archived),
    ];
    // They rest at the bottom, as long as there is room above them.
    list.push(spacer().key("rest"));
    for (key, name, shelf, open) in away {
        let threads = overview::threads(app, shelf);
        if threads.is_empty() {
            continue;
        }
        let heading = fold(name, threads.len(), open, look).on_press(move |app: &mut App| match shelf {
            Shelf::Snoozed => app.list.snoozed = !app.list.snoozed,
            Shelf::Archived => app.list.archived = !app.list.archived,
            _ => app.list.settled = !app.list.settled,
        });
        let threads = threads.into_iter().filter(|_| open).map(|it| thread(app, it, true, look));
        list.push(section(key, threads, Some(heading)));
    }
    list
}

fn section(key: &str, rows: impl Iterator<Item = El>, heading: Option<El>) -> El {
    col().key(key.to_owned()).w_full().gap(1.0).children(heading).children(rows)
}

fn heading(name: &str, count: usize, look: &Look) -> El {
    let muted = look.theme.frame_muted;
    row()
        .key("heading")
        .w_full()
        .h(size::ROW)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .child(text(name.to_owned()).font(font::SMALL_MEDIUM).color(muted).truncate().shrink())
        .child(text(count.to_string()).key("count").font(font::SMALL).color(muted))
}

/// A heading that shows and hides what is below it.
fn fold(name: &str, count: usize, open: bool, look: &Look) -> El {
    let chevron = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
    heading(name, count, look)
        .radius(size::CONTROL_RADIUS)
        .hover(look.theme.frame_hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(name)
        .expanded(open)
        .focusable(true)
        .child(spacer())
        .child(icon(chevron, 14.0).color(look.theme.frame_muted).a11y_hidden())
}

fn rail(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let action =
        |glyph, label, key: &str| button(glyph, label, look, size::RAIL_BUTTON, size::RAIL_ICON).key(key);
    let working = overview::working(app).count();
    let projects = overview::projects(app).into_iter().map(|project| {
        let id = project.id;
        let waits = overview::waiting(app).any(|(_, thread)| thread.project == Some(id));
        let label =
            if waits { format!("{}: {}", project.name, look.texts.needs_you) } else { project.name.clone() };
        el().key(id.to_string())
            .size(size::RAIL_BUTTON, size::RAIL_BUTTON)
            .child(
                row()
                    .key("button")
                    .w_full()
                    .h_full()
                    .center()
                    .radius(size::CONTROL_RADIUS)
                    .hover(look.theme.frame_hover)
                    .cursor(Cursor::Pointer)
                    .role("button")
                    .label(label.clone())
                    .help(label)
                    .focusable(true)
                    .child(emblem(app, project, look, 20.0))
                    .on_press(move |app: &mut App| app.new_thread(Some(id))),
            )
            .children(waits.then(|| {
                el().key("waits")
                    .absolute(size::RAIL_BUTTON - 11.0, 5.0)
                    .size(6.0, 6.0)
                    .radius(3.0)
                    .fill(look.theme.frame_attention)
            }))
    });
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
        .child(
            col()
                .key("projects")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .pt(8.0)
                .gap(4.0)
                .items_center()
                .scroll(ScrollSpec::default())
                .children(projects),
        )
        .children((working > 0).then(|| {
            row()
                .key("working")
                .size(size::RAIL_BUTTON, size::RAIL_BUTTON)
                .center()
                .gap(4.0)
                .child(crucible_kit::working(look, look.theme.frame_text))
                .child(text(working.to_string()).font(font::SMALL).color(look.theme.frame_muted))
        }))
        .child(making::menu(app, action(&icons::FOLDER_PLUS, look.texts.add_project, "add"), look, layer))
        .child(spacer())
        .child(action(&icons::SETTINGS, look.texts.settings, "settings").on_press(App::toggle_settings))
}

fn project(app: &App, project: &Project, look: &Look) -> El {
    let theme = &look.theme;
    let id = project.id;
    let open = !app.list.closed.contains(&id);
    let threads = overview::of_project(app, id);
    let chevron = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
    let count = (!open && !threads.is_empty())
        .then(|| text(threads.len().to_string()).key("count").font(font::SMALL).color(theme.frame_muted));
    let state = if open { None } else { strongest(app, &threads) };
    let state = state.and_then(|(status, unread)| symbol(status, unread, true, look));
    let heading = row()
        .key("heading")
        .w_full()
        .h(size::ROW)
        .pl(8.0)
        .pr(3.0)
        .gap(8.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover(theme.frame_hover)
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("treeitem")
        .label(project.name.clone())
        .expanded(open)
        .focusable(true)
        // It shows what a press there does as soon as the pointer is on the row.
        .child(
            el().key("mark")
                .size(18.0, 18.0)
                .child(row().key("emblem").group_opacity(1.0, 0.0).child(emblem(app, project, look, 18.0)))
                .child(
                    button(chevron, look.texts.threads, look, 24.0, 14.0)
                        .key("fold")
                        .absolute(-3.0, -3.0)
                        .group_opacity(0.0, 1.0)
                        .on_press(move |app: &mut App| {
                            if !app.list.closed.remove(&id) {
                                app.list.closed.insert(id);
                            }
                        }),
                ),
        )
        .child(
            text(project.name.clone())
                .key("name")
                .font(font::UI_MEDIUM)
                .color(theme.frame_text)
                .truncate()
                .shrink(),
        )
        .children(count)
        .child(spacer())
        .children(state.map(|it| row().key("state").center_y().child(it)))
        .child(
            button(&icons::DOTS, look.texts.more, look, 24.0, 14.0)
                .key("more")
                .group_opacity(0.0, 1.0)
                .on_press(move |app: &mut App, tx: &mut Tx| app.list.project_menu = Some((id, pressed(tx)))),
        )
        .on_press(move |app: &mut App| app.new_thread(Some(id)))
        .on_secondary_press(move |app: &mut App, at, _| app.list.project_menu = Some((id, at)));
    let heading = sortable(app, Row::Top(id), heading, look);
    let threads = threads.into_iter().filter(|_| open).map(|it| {
        let row = thread(app, it, false, look);
        if app.list.renaming.as_ref().is_some_and(|renaming| renaming.0 == it.id) {
            return row;
        }
        sortable(app, Row::Thread(it.id), row, look)
    });
    let group = col().key(id.to_string()).w_full().gap(1.0).child(heading).children(threads);
    sortable(app, Row::Project(id), group, look)
}

/// What a closed project says about its threads: the one that needs the user first, then who works, then news.
fn strongest(app: &App, threads: &[&Thread]) -> Option<(Status, bool)> {
    let states = threads.iter().map(|it| (overview::status(app, it), it.unread));
    states.filter_map(|it| Some((weight(it)?, it))).max_by_key(|it| it.0).map(|it| it.1)
}

fn weight((status, unread): (Status, bool)) -> Option<u8> {
    match status {
        Status::Permission | Status::Question => Some(3),
        Status::Failed => Some(2),
        Status::Working(_) => Some(1),
        Status::Idle(_) => unread.then_some(0),
    }
}

/// Where a menu opens. A key has no place, so it is next to the sidebar then.
fn pressed(tx: &Tx) -> PointerPress {
    tx.press_point().map_or(PointerPress { x: size::SIDEBAR, y: size::HEADER }, |it| it.window())
}

/// `placed` adds the project, where the list does not say it.
fn thread(app: &App, thread: &Thread, placed: bool, look: &Look) -> El {
    let theme = &look.theme;
    let id = thread.id;
    if let Some((_, title)) = app.list.renaming.as_ref().filter(|it| it.0 == id) {
        return rename(app, id, title, look);
    }
    let selected = app.open == Some(id);
    let status = overview::status(app, thread);
    let title = if thread.title.is_empty() { look.texts.new_thread } else { &thread.title };
    let project = overview::project(app, thread).filter(|_| placed).map(|it| it.name.as_str());
    let fresh = selected || thread.unread || status.waits();
    let color = if fresh { theme.frame_text } else { theme.frame_muted };
    let font = if thread.unread { font::UI_MEDIUM } else { font::UI };
    let pinned = thread
        .pinned
        .then(|| icon(&icons::PIN, 12.0).key("pinned").color(theme.frame_muted).label(look.texts.pin));
    let act = |glyph, label: &str, key: &str| button(glyph, label, look, 24.0, 14.0).key(key);
    let mut actions = row()
        .key("actions")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .justify_end()
        .center_y()
        .group_opacity(0.0, 1.0);
    if app.state.active_turn(id).is_none() {
        let settled = thread.state != ThreadState::Active;
        let (glyph, label) = if settled {
            (&icons::ARROW_UP, look.texts.bring_back)
        } else {
            (&icons::CHECK, look.texts.settle)
        };
        actions = actions
            .child(act(glyph, label, "settle").on_press(move |app: &mut App| app.settle(id, !settled)));
    }
    actions = actions.child(act(&icons::DOTS, look.texts.more, "more").on_press(
        move |app: &mut App, tx: &mut Tx| {
            app.list.menu = Some((id, pressed(tx)));
        },
    ));
    let number = app.list.numbered.iter().position(|it| *it == id).map(|it| {
        text((it + 1).to_string()).key("number").font(font::SMALL).color(theme.frame_muted).a11y_hidden()
    });
    let quiet = match status {
        Status::Idle(since) if !thread.unread => overview::span(since, app.now),
        _ => None,
    };
    let quiet = quiet.map(|it| text(it).key("time").font(font::SMALL).color(theme.frame_muted).a11y_hidden());
    // The actions take its place without moving anything.
    let state = row()
        .key("state")
        .h(20.0)
        .min_w(48.0)
        .justify_end()
        .center_y()
        .child(
            row()
                .key("symbol")
                .pr(5.0)
                .center_y()
                .group_opacity(1.0, 0.0)
                .children(number.or_else(|| symbol(status, thread.unread, true, look)).or(quiet)),
        )
        .child(actions);
    let marked = app.list.marks.has(id);
    let check = marked.then(|| icon(&icons::CHECK, 12.0).key("marked").color(theme.frame_text).a11y_hidden());
    let said = describe(status, thread.unread, app.now, look);
    let below = below(app, thread).map(|it| project.into_iter().chain(it).collect::<Vec<_>>().join(" · "));
    let beside = project.filter(|_| below.is_none());
    surface(if app.list.marks.any() { marked } else { selected }, look)
        .key(id.to_string())
        .h(if below.is_some() { size::THREAD } else { size::ROW })
        // In line with the name of its project.
        .pl(if placed { 10.0 } else { NESTED })
        .hover_group()
        .role("treeitem")
        .label(format!("{title}, {said}"))
        .help(format!("{title} · {said}"))
        .child(
            col()
                .key("text")
                .grow(1.0)
                .min_w(0.0)
                .child(
                    row()
                        .key("top")
                        .w_full()
                        .gap(6.0)
                        .center_y()
                        .children(check.or(pinned))
                        .child(
                            text(title.to_owned())
                                .key("title")
                                .font(font)
                                .color(color)
                                .truncate()
                                .grow(1.0)
                                .shrink(),
                        )
                        .children(beside.map(|it| {
                            text(it.to_owned())
                                .key("project")
                                .font(font::SMALL)
                                .color(theme.frame_muted)
                                .truncate()
                                .max_w(72.0)
                        }))
                        .child(state),
                )
                .children(below.map(|it| second_line(it, look))),
        )
        .on_press(move |app: &mut App, tx: &mut Tx| app.press_thread(id, tx.mods()))
        .on_secondary_press(move |app: &mut App, at, _| app.list.menu = Some((id, at)))
}

/// What the user wants below the title, or `None` for a single line.
fn below<'a>(app: &'a App, thread: &'a Thread) -> Option<Option<&'a str>> {
    let agent = || app.accounts.iter().find(|it| it.id == thread.account).map(|it| it.name.as_str());
    let place = || thread.branch.as_deref().or_else(agent);
    match app.settings.below {
        Below::Nothing => None,
        Below::Branch => Some(place()),
        Below::Step => Some(app.list.steps.get(&thread.id).map(String::as_str).or_else(place)),
    }
}

fn second_line(said: String, look: &Look) -> El {
    text(said).key("below").font(font::SMALL).color(look.theme.frame_muted).truncate()
}

/// The one state of a thread. Each has a shape of its own, so that the colour is never needed to tell them apart.
/// `framed` says whether it stands on the frame or on the card.
pub fn symbol(status: Status, unread: bool, framed: bool, look: &Look) -> Option<El> {
    let theme = &look.theme;
    let (accent, attention, error) = if framed {
        (theme.frame_accent, theme.frame_attention, theme.frame_error)
    } else {
        (theme.accent, theme.attention, theme.error)
    };
    let (glyph, color) = match status {
        Status::Permission => (&icons::HAND_STOP, attention),
        Status::Question => (&icons::HELP_CIRCLE, attention),
        Status::Failed => (&icons::ALERT_CIRCLE, error),
        Status::Working(_) => return Some(crucible_kit::working(look, accent).key("works")),
        Status::Idle(_) if unread => {
            let dot = el().key("dot").size(8.0, 8.0).radius(4.0).fill(accent);
            return Some(row().key("unread").size(size::ICON, size::ICON).center().child(dot).a11y_hidden());
        }
        Status::Idle(_) => return None,
    };
    // The row says it in words.
    Some(icon(glyph, size::ICON).key("glyph").color(color).a11y_hidden())
}

pub fn describe(status: Status, unread: bool, now: Time, look: &Look) -> String {
    let texts = look.texts;
    let (said, since) = match status {
        Status::Permission => return texts.status_permission.into(),
        Status::Question => return texts.status_question.into(),
        Status::Failed => return texts.status_failed.into(),
        Status::Working(since) => (texts.works, since),
        Status::Idle(since) => (if unread { texts.unread } else { texts.rests }, since),
    };
    match overview::span(since, now) {
        Some(span) => format!("{said}, {span}"),
        None => said.to_owned(),
    }
}

/// A request, whichever thread it comes from.
fn asks(app: &App, request: &Request, thread: &Thread, look: &Look) -> El {
    let theme = &look.theme;
    let id = thread.id;
    let asked = match &request.kind {
        RequestKind::Permission { title, .. } => title.as_str(),
        RequestKind::Question { questions } => questions.first().map_or("", |it| &it.text),
        RequestKind::Plan { .. } => look.texts.plan,
    };
    let status = overview::asked(request);
    let said = describe(status, false, app.now, look);
    let first = asked.lines().next().unwrap_or_default();
    let below = (app.settings.below != Below::Nothing).then(|| second_line(first.to_owned(), look));
    surface(false, look)
        .key(request.id.to_string())
        .h(if below.is_some() { size::THREAD } else { size::ROW })
        .role("treeitem")
        .label(format!("{}, {said}: {asked}", thread.title))
        .help(format!("{said}: {first}"))
        .child(
            col()
                .key("text")
                .grow(1.0)
                .min_w(0.0)
                .child(
                    row()
                        .key("top")
                        .w_full()
                        .gap(6.0)
                        .center_y()
                        .child(
                            text(thread.title.clone())
                                .key("title")
                                .font(font::UI)
                                .color(theme.frame_text)
                                .truncate()
                                .grow(1.0)
                                .shrink(),
                        )
                        .child(row().key("symbol").pr(5.0).children(symbol(status, false, true, look))),
                )
                .children(below),
        )
        .on_press(move |app: &mut App| app.open(id))
}

fn rename(app: &App, id: ThreadId, title: &TextEdit, look: &Look) -> El {
    let field = TextInput::new(title)
        .label(look.texts.rename)
        .width(None)
        .on_edit(|app: &mut App| match &mut app.list.renaming {
            Some((_, title)) => title,
            None => &mut app.list.search,
        })
        .on_submit(|app: &mut App, _| app.rename())
        .build(&look.theme.kit)
        .key(menu::RENAME);
    row()
        .key(id.to_string())
        .w_full()
        .h(if app.settings.below == Below::Nothing { size::ROW } else { size::THREAD })
        .px(6.0)
        .center_y()
        .child(row().key("rename").grow(1.0).min_w(0.0).child(field))
        .on_escape(|app: &mut App, _| app.list.renaming = None)
}

fn notice(notice: &Notice, look: &Look) -> El {
    let texts = look.texts;
    let (said, undo) = match notice {
        Notice::Archived(..) => (texts.archived, true),
        Notice::WorktreeRemoved => (texts.worktree_removed, false),
        Notice::Moved => (texts.moved, false),
        Notice::Restored(..) => (texts.restored, true),
        Notice::Discarded(..) => (texts.discarded, true),
        Notice::NotKept => (texts.turn_not_kept, false),
    };
    let undo = undo.then(|| {
        row()
            .key("undo")
            .h(24.0)
            .px(8.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .hover(look.theme.frame_hover)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(texts.undo)
            .focusable(true)
            .child(text(texts.undo).font(font::SMALL).color(look.theme.frame_text))
            .on_press(|app: &mut App| app.undo())
    });
    row()
        .key("notice")
        .w_full()
        .h(size::ROW)
        .pl(10.0)
        .center_y()
        .live_region(rune::LiveRegion::Polite)
        .child(text(said).font(font::SMALL).color(look.theme.frame_muted).truncate().shrink())
        .child(spacer())
        .children(undo)
}

pub fn line(glyph: &'static Icon, label: &str, selected: bool, look: &Look) -> El {
    signed(glyph, look.theme.frame_text, label, selected, look)
}

/// The same with the sign in a colour of its own.
pub fn signed(glyph: &'static Icon, color: Color, label: &str, selected: bool, look: &Look) -> El {
    let glyph = icon(glyph, size::ICON).color(color).a11y_hidden();
    surface(selected, look).role("button").label(label).child(glyph).child(name(label, look))
}

fn name(label: &str, look: &Look) -> El {
    text(label.to_owned()).font(font::UI).color(look.theme.frame_text).truncate().shrink()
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
        // The other says it where the chat is.
        Connection::Connected | Connection::Broken => return None,
        Connection::Connecting => look.texts.connecting,
        Connection::Lost => look.texts.disconnected,
    };
    Some(hint(said, look).key("connection").live_region(rune::LiveRegion::Polite))
}

fn hint(said: &str, look: &Look) -> El {
    text(said.to_owned()).font(font::SMALL).color(look.theme.frame_muted).wrap().px(10.0).py(6.0)
}

pub fn pick_project(tx: &mut Tx) {
    tx.open_folder(FileDialogOptions::default(), |app: &mut App, chosen, _| match chosen {
        Ok(Some(folder)) => app.add_project(&folder),
        Ok(None) => {}
        Err(error) => app.problem = Some(own(&error)),
    });
}
