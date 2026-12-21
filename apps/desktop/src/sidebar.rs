//! The rail with the projects, and beside it the threads of the one that is chosen.

use std::f32::consts::FRAC_PI_2;
use std::rc::Rc;
use std::time::Duration;

use crucible_kit::{Look, raised};
use crucible_proto::{Project, Request, RequestKind, Thread, ThreadId, ThreadState, Time};
use crucible_theme::{font, icons, size};
use rune::{
    Color, Cursor, El, FileDialogOptions, GrowthSpec, Icon, Key, KeyEvent, PointerPress, ScrollSpec,
    TextEdit, Tx, col, el, icon, row, spacer, text,
};
use rune_kit::{HoverCard, Placement, TextInput};

use crate::app::{App, Connection, Notice};
use crate::daemon;
use crate::emblem::{self, emblem};
use crate::limits;
use crate::making;
use crate::marks;
use crate::others::Thing;
use crate::overview::{self, Below, Grouping, Shelf, Status};
use crate::picker::effort_name;
use crate::reason::own;
use crate::said;
use crate::settings::{self, Page};
use crate::sorting::{self, Row, sortable};

mod menu;

const SEARCH: &str = "sidebar-search";
/// Where the threads of a project start, next to its icon.
const NESTED: f32 = 34.0;
/// How many threads that were put away are shown at first.
const SHELF: usize = 10;

pub fn sidebar(app: &App, look: &Look, lights: f32, layer: &mut Vec<El>) -> El {
    let column = app.spread().then(|| {
        let (key, body) = match app.page {
            Some(page) => ("settings", settings::navigation(app, page, look)),
            None => ("full", full(app, look, layer)),
        };
        col()
            .key("column")
            .w(size::SIDEBAR)
            .h_full()
            .clip_rounded(0.0)
            .child(top(app, look, lights, layer))
            .child(body.key(key).w_full().grow(1.0).min_h(0.0).px(size::INSET).pb(size::INSET))
    });
    layer.extend(menu::project_menu(app, look));
    card(app, look, layer);
    row().key("sidebar").h_full().child(rail(app, look, lights, layer)).children(column)
}

/// How much of the window the rail and the list beside it take.
pub fn width(app: &App) -> f32 {
    if app.spread() { size::RAIL + size::SIDEBAR } else { size::RAIL }
}

/// What the list is about, and what groups and limits it.
fn top(app: &App, look: &Look, lights: f32, layer: &mut Vec<El>) -> El {
    let theme = &look.theme;
    // The window's own buttons reach over the rail.
    let start = (lights - size::RAIL).max(0.0) + size::INSET;
    let bar = row().key("top").w_full().h(size::HEADER).pl(start).pr(size::INSET).gap(2.0).center_y();
    let bar = bar.window_drag();
    if app.page.is_some() {
        return bar;
    }
    let place = app.place().and_then(|it| app.state.projects.get(&it));
    let name = place.map_or(look.texts.all_projects, |it| it.name.as_str());
    let name = text(name.to_owned()).key("name").font(font::TITLE_SMALL).color(theme.frame_text).truncate();
    // It leads to the page of the project, where a thread starts.
    let name = row()
        .key("place")
        .h(size::ROW)
        .px(8.0)
        .min_w(0.0)
        .shrink()
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover(theme.frame_hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(name_of(app, look))
        .focusable(true)
        .child(name.shrink())
        .on_press(|app: &mut App, tx: &mut Tx| {
            app.new_thread(app.place());
            app.write(tx);
        })
        .on_secondary_press(|app: &mut App, at, _| app.list.project_menu = app.place().map(|it| (it, at)));
    let pulls = place.map(|_| {
        button(&icons::GIT_PULL_REQUEST, look.texts.pull_requests, look, size::ROW, size::ICON)
            .key("pulls")
            .on_press(App::show_pulls)
    });
    bar.child(name).child(spacer()).children(pulls).child(menu::filter(app, look, layer))
}

fn name_of(app: &App, look: &Look) -> String {
    let place = app.place().and_then(|it| app.state.projects.get(&it));
    place.map_or(look.texts.all_projects, |it| it.name.as_str()).to_owned()
}

/// Hides the list beside the rail and brings it back.
pub fn toggle(look: &Look) -> El {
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
    let list = if search.is_empty() { overview(app, look) } else { results(app, search, look) };
    layer.extend(menu::thread_menu(app, look));
    col()
        .child(tools(app, look))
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
                .label(look.texts.threads)
                // One stop for Tab, at the thread that is open. The arrows go on from there.
                .focus_group()
                .focus_group_active(app.thread().map(|it| it.id.to_string()).unwrap_or_default())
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
        .children(limits::footer(app, look, layer))
        .children(app.spent_lately(look.texts).map(|(it, priced)| {
            let said = format!("{it} {}", look.texts.in_a_day);
            let muted = look.theme.frame_muted;
            let name = format!("{}: {said}", look.texts.usage);
            // A price stands beside the word for what it is. Tokens name themselves and are longer: beside them
            // the word would be cut to its first letters, so they stand alone.
            let line = if priced {
                line(&icons::CHART_BAR, look.texts.usage, false, look)
                    .child(spacer())
                    .child(text(said).key("amount").font(font::SMALL).color(muted).pr(4.0))
            } else {
                line(&icons::CHART_BAR, &said, false, look)
            };
            line.key("usage-lately")
                .label(name)
                .help(look.texts.usage)
                .on_press(|app: &mut App| app.show_page(Page::Usage))
        }))
}

/// Where one project is shown, it has no heading to drag a thread onto. This line stands for it, and says so while a
/// thread is dragged that could go there.
fn shown(app: &App, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let top = app.place().filter(|_| app.list.grouping == Grouping::Project).map(Row::Top)?;
    let pins = app.drags_to(top);
    let (name, color) =
        if pins { (texts.pin_here, theme.frame_text) } else { (texts.threads, theme.frame_muted) };
    let line = row()
        .key("shown")
        .w_full()
        .h(24.0)
        .px(10.0)
        .gap(5.0)
        .center_y()
        .children(pins.then(|| icon(&icons::PIN, 12.0).key("pin").color(color).a11y_hidden()))
        .child(text(name).font(font::SMALL_MEDIUM).color(color).truncate().shrink());
    Some(sorting::takes(app, top, line, look))
}

/// What searches the list, adds a project and starts a thread.
fn tools(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let add = button(&icons::FOLDER_PLUS, texts.add_project, look, size::ROW, size::ICON)
        .key("add-project")
        .on_press(|_: &mut App, tx: &mut Tx| pick_project(tx));
    let new = button(&icons::EDIT, texts.new_thread, look, size::ROW, size::ICON).key("new").on_press(
        |app: &mut App, tx: &mut Tx| {
            app.new_thread(app.place());
            app.write(tx);
        },
    );
    row().key("tools").w_full().gap(2.0).center_y().pb(4.0).child(find(app, look)).child(add).child(new)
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
    let well = row()
        .key("search")
        .grow(1.0)
        .min_w(0.0)
        .h(size::ROW)
        .pl(8.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover(theme.frame_hover)
        .child(icon(&icons::SEARCH, 14.0).color(theme.frame_muted).a11y_hidden())
        .child(row().key("text").grow(1.0).min_w(0.0).child(field));
    // It is always there, and takes the key only for what is written in it.
    if app.list.search.text.is_empty() { well } else { well.on_escape(|app: &mut App, _| app.stop_search()) }
}

impl App {
    fn stop_search(&mut self) {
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

fn overview(app: &App, look: &Look) -> Vec<El> {
    let texts = look.texts;
    if app.state.projects.is_empty() && app.state.threads.is_empty() {
        let connected = app.connection == Connection::Connected;
        let empty = connected.then(|| hint(texts.no_threads, look).key("empty"));
        return empty.into_iter().collect();
    }
    let place = app.place();
    let mut list = Vec::new();
    if place.is_some() || app.list.grouping == Grouping::Project {
        let waiting = overview::waiting(app).filter(|(_, thread)| place.is_none() || thread.project == place);
        let waiting: Vec<_> = waiting.collect();
        if !waiting.is_empty() {
            let heading = heading(texts.needs_you, waiting.len(), look);
            let rows = waiting.into_iter().map(|(request, thread)| asks(app, request, thread, look));
            list.push(section("needs-you", rows, Some(heading)));
        }
    }
    list.extend(shown(app, look));
    let mut group = |key: &str, name: &str, threads: Vec<&Thread>| {
        if !threads.is_empty() {
            let heading = heading(name, threads.len(), look);
            list.push(group_of(key, threads, Some(heading), app, look, |app, it, look| {
                thread(app, it, true, look)
            }));
        }
    };
    match (place, app.list.grouping) {
        (_, Grouping::Status) => {
            let [waiting, working, resting] = overview::by_status(app);
            group("needs-you", texts.needs_you, waiting);
            group("works", texts.works, working);
            group("rests", texts.rests, resting);
        }
        (Some(project), Grouping::Project) => {
            let threads = overview::of_project(app, project);
            if threads.is_empty() {
                list.push(hint(texts.no_threads, look).key("none"));
            }
            list.push(group_of("threads", threads, None, app, look, |app, it, look| {
                placed(app, it, true, look)
            }));
        }
        (None, Grouping::Project) => {
            list.extend(overview::shown_projects(app).into_iter().map(|it| project(app, it, look)));
            let free = overview::without_project(app);
            if !free.is_empty() {
                let heading = heading(texts.without_project, free.len(), look);
                list.push(group_of("free", free, Some(heading), app, look, |app, it, look| {
                    thread(app, it, false, look)
                }));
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
        // A long one shows its newest, the rest on demand.
        let hidden = threads.len().saturating_sub(SHELF);
        let cut = open && hidden > 1 && app.list.whole != Some(shelf);
        let shown = if cut { SHELF } else { threads.len() };
        let more = cut.then(|| {
            let label = (texts.more_threads)(hidden);
            row()
                .key("more")
                .w_full()
                .h(size::ROW)
                .px(10.0)
                .center_y()
                .radius(size::CONTROL_RADIUS)
                .hover(look.theme.frame_hover)
                .cursor(Cursor::Pointer)
                .role("button")
                .label(label.clone())
                .focusable(true)
                .focus_ring(RING.0, RING.1, look.focus)
                .hover_group()
                .child(text(label).font(font::SMALL).color(look.theme.frame_muted))
                .on_press(move |app: &mut App| app.list.whole = Some(shelf))
        });
        let threads = threads.into_iter().filter(|_| open).take(shown).collect();
        list.push(
            group_of(key, threads, Some(heading), app, look, |app, it, look| thread(app, it, true, look))
                .children(more),
        );
    }
    list
}

/// How high the row of a thread is.
fn high(app: &App) -> f32 {
    if app.settings.below == Below::Nothing { size::ROW } else { size::THREAD }
}

fn section(key: &str, rows: impl Iterator<Item = El>, heading: Option<El>) -> El {
    col().key(key.to_owned()).w_full().gap(1.0).children(heading).children(threads(rows))
}

/// A group of threads with its heading.
fn group_of(
    key: &str,
    threads: Vec<&Thread>,
    heading: Option<El>,
    app: &App,
    look: &Look,
    row: impl Fn(&App, &Thread, &Look) -> El + 'static,
) -> El {
    col().key(key.to_owned()).w_full().gap(1.0).children(heading).children(on_demand(threads, app, look, row))
}

/// A thread that can be dragged to another place, unless it is being renamed.
fn placed(app: &App, it: &Thread, project: bool, look: &Look) -> El {
    let row = thread(app, it, project, look);
    if app.list.renaming.as_ref().is_some_and(|renaming| renaming.0 == it.id) {
        return row;
    }
    sortable(app, Row::Thread(it.id), row, look)
}

/// The rows of threads. Only those in sight are built at all, so a long list costs no more than a short one.
/// Like [`threads`], a group without any has none.
fn on_demand(
    threads: Vec<&Thread>,
    app: &App,
    look: &Look,
    row: impl Fn(&App, &Thread, &Look) -> El + 'static,
) -> Option<El> {
    let high = high(app);
    (!threads.is_empty()).then(|| {
        let ids: Rc<[ThreadId]> = threads.iter().map(|it| it.id).collect();
        let (keys, look) = (ids.clone(), look.clone());
        col().key("rows").w_full().gap(1.0).growth(GrowthSpec::default()).virtual_rows(
            ids.len(),
            high,
            move |_: &App, i| keys[i].to_string().into(),
            move |app: &App, i| app.state.threads.get(&ids[i]).map_or_else(el, |it| row(app, it, &look)),
        )
    })
}

/// The rows of a group. Those out of sight are not laid out or drawn, so a long list costs little more than a short one.
/// A folded group has none: rows that leave it go at once, as they do elsewhere, instead of fading in its place.
fn threads(rows: impl Iterator<Item = El>) -> Option<El> {
    let rows: Vec<El> = rows.collect();
    (!rows.is_empty()).then(|| {
        col().key("rows").w_full().gap(1.0).growth(GrowthSpec::default()).virtualize(size::ROW).children(rows)
    })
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
        .focus_ring(RING.0, RING.1, look.focus)
        .hover_group()
        .child(spacer())
        .child(icon(chevron, 14.0).color(look.theme.frame_muted).a11y_hidden())
}

/// The projects, one below the other, and at its foot what concerns all of them. It is always there.
fn rail(app: &App, look: &Look, lights: f32, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    // None of them is chosen while the settings are open.
    let place = app.page.is_none().then(|| app.place());
    // The mark stands for itself, without a tile around it.
    let all = place == Some(None);
    let sign = icon(&icons::CRUCIBLE, 26.0).color(theme.frame_text).a11y_hidden();
    let sign = if all { sign } else { sign.group_opacity(0.62, 1.0) };
    let home = tile(look, texts.all_projects, all, Face::Bare, sign)
        .key("home")
        .on_press(|app: &mut App| app.show_project(None));
    // The window's own buttons stand there on macOS.
    let (above, below) = if lights > 0.0 { (None, Some(home)) } else { (Some(home), None) };
    let projects = overview::projects(app).into_iter().map(|project| {
        let id = project.id;
        let state = strongest(app, &overview::all_of(app, Some(id), Shelf::Active));
        let label = match state {
            Some((status, unread)) => {
                format!("{}: {}", project.name, describe(status, unread, app.now, look))
            }
            None => project.name.clone(),
        };
        let label = match app.machine_of(Thing::Project(id)) {
            Some(machine) => format!("{label} · {machine}"),
            None => label,
        };
        // Its own picture lies on the tile, its letters take the whole of it.
        let (face, sign) = if emblem::pictured(app, project) {
            (Face::Plain, emblem(app, project, look, 26.0))
        } else {
            let color = theme.named(&project.name);
            (Face::Tinted(color), emblem::monogram(&project.name, color, 32.0))
        };
        let it = tile(look, &label, place == Some(Some(id)), face, sign)
            .key(id.to_string())
            .children(state.and_then(|(status, unread)| badge(status, unread, look)))
            .on_press(move |app: &mut App| app.show_project(Some(id)))
            .on_secondary_press(move |app: &mut App, at, _| app.list.project_menu = Some((id, at)));
        sortable(app, Row::Project(id), it, look).drag_payload(Row::Project(id))
    });
    let quiet = |glyph, label, key: &str| {
        button(glyph, label, look, size::RAIL_BUTTON, size::RAIL_ICON).key(key).radius(size::RAIL_RADIUS)
    };
    // It lies in the list of the projects, where nothing gets a ring by itself.
    let add = quiet(&icons::PLUS, texts.add_project, "add").focus_ring(3.0, 0.0, look.focus);
    let working = overview::working(app).count();
    let working = (working > 0).then(|| {
        col()
            .key("working")
            .w_full()
            .py(6.0)
            .gap(4.0)
            .items_center()
            .label(format!("{}: {working}", texts.works))
            .child(crucible_kit::working(look, theme.frame_accent))
            .child(text(working.to_string()).font(font::SMALL).color(theme.frame_muted))
    });
    let reading = app.inbox.shown && app.page.is_none();
    let unread = app.unread_notices();
    let inbox = quiet(&icons::INBOX, texts.inbox, "inbox").on_press(App::toggle_inbox);
    let inbox = if reading { inbox.fill(theme.frame_selected) } else { inbox };
    let dot = el().key("badge").absolute(size::RAIL_BUTTON - 12.0, 4.0).size(8.0, 8.0).radius(4.0);
    let inbox = inbox.children((unread > 0).then(|| dot.fill(theme.frame_accent).a11y_hidden()));
    let counted = app.page == Some(Page::Usage);
    let usage = quiet(&icons::CHART_BAR, texts.usage, "usage")
        .on_press(move |app: &mut App| if counted { app.page = None } else { app.show_page(Page::Usage) });
    let usage = if counted { usage.fill(theme.frame_selected) } else { usage };
    let around = app.page == Some(Page::Environments);
    let machines =
        quiet(&icons::SERVER, texts.environments, "environments").on_press(move |app: &mut App| {
            if around { app.page = None } else { app.show_page(Page::Environments) }
        });
    let machines = if around { machines.fill(theme.frame_selected) } else { machines };
    let settings = quiet(&icons::SETTINGS, texts.settings, "settings").on_press(App::toggle_settings);
    let settings = if app.page.is_some() && !counted && !around {
        settings.fill(theme.frame_selected)
    } else {
        settings
    };
    let line = el().key("line").size(24.0, 1.0).fill(theme.frame_hover);
    col()
        .key("rail")
        .w(size::RAIL)
        .h_full()
        .pb(size::INSET + 2.0)
        .items_center()
        .fill(theme.rail)
        .child(row().key("head").w_full().h(size::HEADER).center().window_drag().children(above))
        .children(below)
        // The mark has the same room above and below it.
        .child(row().key("rule").w_full().h(9.0).justify_center().child(line))
        .child(
            col()
                .key("projects")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .py(4.0)
                .gap(8.0)
                .items_center()
                .scroll(ScrollSpec::default())
                .role("list")
                .label(texts.projects)
                // One stop for Tab, at the project that is chosen. The arrows go on from there.
                .focus_group()
                .focus_group_active(place.flatten().map(|it| it.to_string()).unwrap_or_default())
                .children(projects)
                .child(making::menu(app, add, look, layer)),
        )
        .children(working)
        // Below the list it stands at its foot. Folded away, it is here.
        .children((!app.spread()).then(|| crate::limits::rail(app, look, layer)).flatten())
        .child(inbox)
        .child(usage)
        .child(machines)
        .child(settings)
}

/// What lies below the sign of a tile.
enum Face {
    /// Nothing. The sign is enough.
    Bare,
    Plain,
    /// The colour of a project that has only letters.
    Tinted(Color),
}

/// A place in the rail with the sign of what it leads to. The chosen one stands out of the rail and has a bar at
/// the window's edge.
fn tile(look: &Look, label: &str, chosen: bool, below: Face, sign: El) -> El {
    let theme = &look.theme;
    let side = size::RAIL_BUTTON;
    let bar = el()
        .key("bar")
        .absolute(0.0, (side - 20.0) / 2.0)
        .size(3.0, 20.0)
        .corners([0.0, 2.0, 2.0, 0.0])
        .fill(theme.frame_text);
    // The ring of the keyboard lies around the face, not around the row, which is as wide as the rail. The
    // projects are a list, and no row of a list gets one by itself.
    let face = row()
        .key("face")
        .size(side, side)
        .center()
        .radius(size::RAIL_RADIUS)
        .focus_ring(3.0, 0.0, look.focus)
        .child(sign);
    let face = match (chosen, below) {
        (_, Face::Bare) => face,
        (true, Face::Plain) => raised(look, face),
        (true, Face::Tinted(tint)) => raised(look, face).gradient(tint.alpha(0.36), tint.alpha(0.24)),
        (false, Face::Plain) => resting(look, face.fill(theme.frame_hover).group_fill(theme.frame_selected)),
        (false, Face::Tinted(tint)) => {
            resting(look, face.fill(tint.alpha(emblem::TINT)).group_fill(tint.alpha(0.27)))
        }
    };
    row()
        .w_full()
        .h(side)
        .justify_center()
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label)
        .help(label)
        .a11y_selected(chosen)
        .focusable(true)
        .children(chosen.then_some(bar))
        .child(face)
}

/// A tile that is not chosen still lies on the rail as a thing of its own: light on its upper edge and a short
/// shadow, less than the chosen one has.
fn resting(look: &Look, face: El) -> El {
    let relief = &look.theme.relief;
    face.border_gradient(1.0, relief.rim_bottom, Color::TRANSPARENT).shadow(1.0, 2.0, relief.soft)
}

/// What the threads of a project say together, at the corner of its tile. Each has a shape of its own.
fn badge(status: Status, unread: bool, look: &Look) -> Option<El> {
    let theme = &look.theme;
    let (side, round, color) = match status {
        Status::Permission | Status::Question => (10.0, 5.0, theme.frame_attention),
        Status::Failed => (9.0, 2.0, theme.frame_error),
        Status::Idle(_) if unread => (8.0, 4.0, theme.frame_accent),
        Status::Idle(_) => return None,
        Status::Working(_) => {
            let field = crucible_kit::working(look, theme.frame_accent);
            return Some(chip(16.0, look).child(field));
        }
    };
    let dot = el().key("dot").size(side, side).radius(round).fill(color);
    Some(chip(side + 4.0, look).child(dot))
}

/// Keeps a badge apart from the tile below it.
fn chip(side: f32, look: &Look) -> El {
    let from = (size::RAIL + size::RAIL_BUTTON) / 2.0;
    row()
        .key("badge")
        .absolute(from - side + 4.0, -4.0)
        .size(side, side)
        .center()
        .radius(side / 2.0)
        .fill(look.theme.rail_edge)
        .a11y_hidden()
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
        .focus_ring(RING.0, RING.1, look.focus)
        .child(emblem(app, project, look, 18.0))
        .child(
            text(project.name.clone())
                .key("name")
                .font(font::HEADING)
                .color(theme.frame_text)
                .truncate()
                .shrink(),
        )
        // The name says which project it is, and this that it is not here.
        .children(app.machine_of(Thing::Project(id)).map(|it| {
            let sign = icon(&icons::SERVER, 13.0).color(theme.frame_muted);
            row().key("machine").center_y().label(it.to_owned()).help(it.to_owned()).child(sign)
        }))
        .child(
            row()
                .key("fold")
                .gap(4.0)
                .center_y()
                .children(count)
                .child(icon(chevron, 14.0).color(theme.frame_muted).a11y_hidden()),
        )
        .child(spacer())
        .children(state.map(|it| row().key("state").center_y().child(it)))
        .child(
            button(&icons::DOTS, look.texts.more, look, 24.0, 14.0)
                .key("more")
                .tab_index(-1)
                .group_opacity(0.0, 1.0)
                .on_press(move |app: &mut App, tx: &mut Tx| app.list.project_menu = Some((id, pressed(tx)))),
        )
        .child(
            button(&icons::EDIT, look.texts.new_thread, look, 24.0, 14.0)
                .key("new")
                .tab_index(-1)
                .group_opacity(0.0, 1.0)
                .on_press(move |app: &mut App, tx: &mut Tx| {
                    app.new_thread(Some(id));
                    app.write(tx);
                }),
        )
        .on_press(move |app: &mut App| {
            if !app.list.closed.remove(&id) {
                app.list.closed.insert(id);
            }
        })
        // As a tree is walked: to the left it folds, to the right it unfolds.
        .on_key(move |app: &mut App, key: &KeyEvent, _: &mut Tx| match key.key {
            Key::Left if open => app.list.closed.insert(id),
            Key::Right if !open => app.list.closed.remove(&id),
            _ => false,
        })
        .on_secondary_press(move |app: &mut App, at, _| app.list.project_menu = Some((id, at)));
    let heading = sortable(app, Row::Top(id), heading, look);
    let threads = if open { threads } else { Vec::new() };
    let threads = on_demand(threads, app, look, |app, it, look| placed(app, it, false, look));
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
    // The list of one project says which one at its top.
    let project = overview::project(app, thread).filter(|_| placed && app.place().is_none());
    let project = project.map(|it| it.name.as_str());
    let fresh = selected || thread.unread || status.waits();
    let color = if fresh { theme.frame_text } else { theme.frame_muted };
    let font = if thread.unread { font::UI_MEDIUM } else { font::UI };
    let pinned = thread
        .pinned
        .then(|| icon(&icons::PIN, 12.0).key("pinned").color(theme.frame_muted).label(look.texts.pin));
    // The row's menu holds what they do, so Tab passes them by.
    let act = |glyph, label: &str, key: &str| button(glyph, label, look, 24.0, 14.0).key(key).tab_index(-1);
    let lit = if app.list.marks.any() { app.list.marks.has(id) } else { selected };
    let mut actions = row().key("buttons").h_full().pr(10.0).center_y();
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
    let state = row().key("state").h(20.0).justify_end().center_y().child(
        row()
            .key("symbol")
            .center_y()
            .group_opacity(1.0, 0.0)
            .children(number.or_else(|| symbol(status, thread.unread, true, look)).or(quiet)),
    );
    // The title has the whole row. The actions come over its end when the pointer is there, on the colour the row
    // has then, so that the words fade out below them.
    let ground = rune_kit::over(if lit { theme.frame_selected } else { theme.frame_hover }, theme.frame);
    let fade = el()
        .key("fade")
        .w(20.0)
        .h_full()
        .linear_gradient(FRAC_PI_2, [(0.0, ground.alpha(0.0)), (1.0, ground)])
        .a11y_hidden();
    let actions = row()
        .key("actions")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .justify_end()
        .clip_rounded(size::CONTROL_RADIUS)
        .group_opacity(0.0, 1.0)
        .child(fade)
        .child(actions.fill(ground));
    let marked = app.list.marks.has(id);
    let check = marked.then(|| icon(&icons::CHECK, 12.0).key("marked").color(theme.frame_text).a11y_hidden());
    let said = describe(status, thread.unread, app.now, look);
    let below = below(app, thread, look).map(|(sign, it)| {
        let said = project.into_iter().chain([it]).collect::<Vec<_>>().join(" · ");
        let agent = app.account_of(thread);
        second_line(Some(sign), said, look)
            .child(spacer())
            .children(agent.map(|it| emblem::agent(&it.provider, look, 13.0).opacity(0.8)))
    });
    let beside = project.filter(|_| below.is_none());
    surface(lit, look)
        .key(id.to_string())
        .h(if below.is_some() { size::THREAD } else { size::ROW })
        // In line with the name of its project.
        .pl(if placed { 10.0 } else { NESTED })
        .hover_group()
        .role("treeitem")
        .label(format!("{title}, {said}"))
        .hover_delays(CARD_AFTER, CARD_FOR)
        .on_hover_change(move |app: &mut App, inside, _| app.point_at_thread(id, inside))
        .child(el().key(anchor(id)).absolute(0.0, 0.0).w_full().h_full())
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
                .children(below),
        )
        .child(actions)
        .on_press(move |app: &mut App, tx: &mut Tx| app.press_thread(id, tx.mods()))
        .on_secondary_press(move |app: &mut App, at, _| app.list.menu = Some((id, at)))
}

/// What the user wants below the title, or `None` for a single line: the branch of its own, what it did last, or else
/// the computer it works on.
fn below<'a>(app: &'a App, thread: &'a Thread, look: &Look) -> Option<(&'static Icon, &'a str)> {
    let other = app.machine_of(Thing::Thread(thread.id));
    let place = || match &thread.branch {
        Some(branch) => (&icons::GIT_BRANCH, branch.as_str()),
        None => match other {
            Some(other) => (&icons::SERVER, other),
            None => (&icons::DEVICE_DESKTOP, look.texts.this_machine),
        },
    };
    let step = || app.list.steps.get(&thread.id).map(|it| (&icons::LIST_DETAILS, it.as_str()));
    match app.settings.below {
        Below::Nothing => None,
        Below::Branch => Some(place()),
        Below::Step => Some(step().unwrap_or_else(place)),
    }
}

fn second_line(sign: Option<&'static Icon>, said: String, look: &Look) -> El {
    let muted = look.theme.frame_muted;
    row()
        .key("second")
        .w_full()
        .gap(5.0)
        .center_y()
        .children(sign.map(|it| icon(it, 12.0).key("sign").color(muted).a11y_hidden()))
        .child(text(said).key("below").font(font::SMALL).color(muted).truncate().shrink())
}

/// How long the pointer rests on a thread before its card comes, and how long that stays without it.
const CARD_AFTER: Duration = Duration::from_millis(500);
const CARD_FOR: Duration = Duration::from_millis(80);

fn anchor(thread: ThreadId) -> String {
    format!("row-of-{thread}")
}

impl App {
    fn point_at_thread(&mut self, thread: ThreadId, inside: bool) {
        if inside {
            self.list.pointed = Some(thread);
        } else if self.list.pointed == Some(thread) {
            self.list.pointed = None;
        }
    }
}

/// What is known about the thread under the pointer, beside its row.
fn card(app: &App, look: &Look, layer: &mut Vec<El>) {
    let (theme, texts) = (&look.theme, look.texts);
    let list = &app.list;
    // A menu, a drag or a name that is written have the place for themselves.
    let busy = list.menu.is_some() || list.dragged.is_some() || list.renaming.is_some();
    let Some(thread) = list.pointed.filter(|_| !busy).and_then(|it| app.state.threads.get(&it)) else {
        return;
    };
    let line = |key: &str, sign: El, said: String| {
        let said = text(said).font(font::SMALL).color(theme.muted).truncate().shrink();
        row().key(key.to_owned()).w_full().h(20.0).gap(8.0).center_y().child(sign).child(said)
    };
    let sign = |glyph| icon(glyph, 14.0).color(theme.muted).a11y_hidden();
    let title = if thread.title.is_empty() { texts.new_thread } else { &thread.title };
    let status = describe(overview::status(app, thread), thread.unread, app.now, look);
    let project = overview::project(app, thread);
    let shared = || app.repositories.get(&thread.project?)?.as_ref()?.branch.clone();
    let branch = thread.branch.clone().or_else(shared);
    let account = app.account_of(thread);
    let model = account.map(|of| {
        let model = thread.model.as_ref().and_then(|id| of.models.iter().find(|it| it.id == *id));
        let model = model.or(of.models.first()).map_or(of.name.as_str(), |it| it.name.as_str());
        let effort = thread.effort.as_deref().map(|it| effort_name(Some(it), texts));
        let said = std::iter::once(model.to_owned()).chain(effort).collect::<Vec<_>>().join(" ");
        line("model", emblem::agent(&of.provider, look, 14.0), said)
    });
    let place = if thread.branch.is_some() { texts.own_worktree } else { texts.project_folder };
    let (machine, of) = match app.machine_of(Thing::Thread(thread.id)) {
        Some(other) => (&icons::SERVER, other),
        None => (&icons::DEVICE_DESKTOP, texts.this_machine),
    };
    let body = col()
        .w_full()
        .px(8.0)
        .py(6.0)
        .gap(3.0)
        .child(text(title.to_owned()).key("title").font(font::UI_MEDIUM).color(theme.text).wrap())
        .child(text(status).key("status").font(font::SMALL).color(theme.muted).pb(3.0))
        .children(project.map(|it| line("project", emblem(app, it, look, 14.0), it.name.clone())))
        .child(line("machine", sign(machine), of.to_owned()))
        .child(line("folder", sign(&icons::FOLDER), place.to_owned()))
        .children(branch.map(|it| line("branch", sign(&icons::GIT_BRANCH), it)))
        .children(model);
    HoverCard::new("thread-card")
        .anchor_key(anchor(thread.id))
        .placement(Placement::RightStart)
        .gutter(10.0)
        .width(280.0)
        .open(true)
        .child(body)
        .build_overlay(&theme.kit, layer);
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
    let below = (app.settings.below != Below::Nothing).then(|| second_line(None, first.to_owned(), look));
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
        .h(high(app))
        .px(6.0)
        .center_y()
        .child(row().key("rename").grow(1.0).min_w(0.0).child(field))
        .on_escape(|app: &mut App, _| app.list.renaming = None)
}

fn notice(notice: &Notice, look: &Look) -> El {
    let texts = look.texts;
    let counted;
    let (said, undo) = match notice {
        Notice::Archived(..) => (texts.archived, true),
        Notice::Settled(threads, _) if threads.len() > 1 => {
            counted = (texts.settled_threads)(threads.len());
            (counted.as_str(), true)
        }
        Notice::Settled(..) => (texts.settled, true),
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
        .child(text(said.to_owned()).font(font::SMALL).color(look.theme.frame_muted).truncate().shrink())
        .child(spacer())
        .children(undo)
}

pub fn line(glyph: &'static Icon, label: &str, selected: bool, look: &Look) -> El {
    let glyph = icon(glyph, size::ICON).color(look.theme.frame_text).a11y_hidden();
    surface(selected, look).role("button").label(label).child(glyph).child(name(label, look))
}

/// A row for a sentence. It goes on in a second line where a name would be cut.
pub fn sentence(glyph: &'static Icon, said: &str, look: &Look) -> El {
    let theme = &look.theme;
    let glyph = icon(glyph, size::ICON).color(theme.frame_text).a11y_hidden();
    let words = text(said.to_owned()).font(font::UI).color(theme.frame_text).wrap().w(0.0).grow(1.0);
    row()
        .w_full()
        .min_h(size::ROW)
        .px(10.0)
        .py(6.0)
        .gap(8.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .cursor(Cursor::Pointer)
        .hover(theme.frame_hover)
        .role("button")
        .label(said)
        .focusable(true)
        .child(glyph)
        .child(words)
}

fn name(label: &str, look: &Look) -> El {
    text(label.to_owned()).font(font::UI).color(look.theme.frame_text).truncate().shrink()
}

/// How wide the ring of the keyboard is on a row of a list, and how far inside its edge. A list gives its rows
/// none, and the look of a row under the pointer alone does not show on the row that is chosen. Inside, so that
/// what the list is cut by takes nothing of it.
const RING: (f32, f32) = (2.0, -2.0);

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
        .focusable(true)
        .focus_ring(RING.0, RING.1, look.focus)
        .hover_group();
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
