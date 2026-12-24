//! The list of the sidebar: the threads by what they need, or the projects with theirs, and below them what was put
//! away.

use std::f32::consts::PI;
use std::rc::Rc;
use std::time::Duration;

use crucible_kit::Look;
use crucible_proto::{Thread, ThreadId};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, GrowthSpec, Icon, ScrollSpec, Tx, col, el, icon, row, spacer, text};

use super::{RING, entry, folder, parts, row as thread, small, unsent};
use crate::app::{App, Connection};
use crate::making;
use crate::overview::{self, Grouping, Section, Shelf};
use crate::prefetch;
use crate::said;
use crate::shifts;
use crate::sorting::{self, Row, sortable, takes};
use crate::sweep;

/// How many threads that were put away are shown at first.
const SHELF: usize = 10;
/// How many more it shows each time.
const DEEPER: usize = 25;

pub fn list(app: &App, look: &Look) -> El {
    let search = app.list.search.text.trim();
    let list = if search.is_empty() { overview(app, look) } else { results(app, search, look) };
    let list = col()
        .key("threads")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(size::INSET)
        .pb(size::INSET)
        // Folders stand apart from each other. A heading is enough between the parts by state.
        .gap(if overview::grouping(app) == Grouping::Project { 9.0 } else { 0.0 })
        .scroll(ScrollSpec::default())
        .role("tree")
        .label(look.texts.threads)
        // One stop for Tab, at the thread that is open. The arrows go on from there.
        .focus_group()
        .focus_group_active(app.thread().map(|it| it.id.to_string()).unwrap_or_default())
        .children(list)
        .children(making::clones(app, look).filter(|_| search.is_empty()));
    sweep::takes(None, list)
}

fn results(app: &App, search: &str, look: &Look) -> Vec<El> {
    let picked = app.picked_hit();
    let (found, said) = (overview::matching(app, search), said::hits(app, picked, look));
    if found.is_empty() && said.is_empty() {
        return vec![nothing(look, look.texts.no_threads_found).key("nothing")];
    }
    let mut lists = Vec::new();
    if !found.is_empty() {
        lists.push(group(
            "found",
            None,
            on_demand(found, (size::THREAD_LOW, 0.0), look, move |app, it, look| {
                let row = col().w_full().child(loose(app, it, look));
                said::pickable(said::Hit::Thread(it.id), picked, row, look)
            }),
        ));
    }
    if !said.is_empty() {
        let heading = heading(look.texts.in_threads, said.len(), look);
        let rows = col()
            .key("rows")
            .w_full()
            .gap(1.0)
            .growth(GrowthSpec::default())
            .virtualize(size::THREAD)
            .children(said);
        lists.push(group("said", Some(heading), Some(rows)));
    }
    lists
}

fn overview(app: &App, look: &Look) -> Vec<El> {
    let texts = look.texts;
    if app.state.projects.is_empty() && app.state.threads.is_empty() {
        // Before the daemon answered nobody knows whether there are any.
        let known = app.connection == Connection::Connected;
        return known.then(|| no_projects(look)).into_iter().collect();
    }
    if overview::grouping(app) == Grouping::State {
        return by_state(app, look);
    }
    let folders = overview::shown_projects(app).into_iter().map(|it| folder::folder(app, it, look));
    let mut list: Vec<El> = folders.collect();
    let free = overview::without_project(app);
    if !free.is_empty() {
        let heading = heading(texts.without_project, free.len(), look);
        let here = pin_among(app, &free, look);
        let rows = col().key("those").w_full().children(here).children(folder::rows(app, free, look));
        list.push(group("free", Some(heading), Some(rows)));
    }
    finished(app, list, look)
}

/// The folders with what stands above and below them.
fn finished(app: &App, mut list: Vec<El>, look: &Look) -> Vec<El> {
    if list.is_empty() {
        list.push(nobody(app, look));
    }
    list.splice(..0, unsent::cards(app, look));
    list.extend(shelves(app, look));
    list
}

/// What was put away rests at the bottom, as long as there is room above it.
fn shelves(app: &App, look: &Look) -> impl Iterator<Item = El> {
    let shelves = [Shelf::Snoozed, Shelf::Settled].map(|it| shelf(app, it, look));
    [spacer().key("rest")].into_iter().chain(shelves.into_iter().flatten())
}

/// The threads by what they need of the user. A part without any is not there.
fn by_state(app: &App, look: &Look) -> Vec<El> {
    let sections = overview::sections(app);
    let any = sections.iter().any(|it| !it.1.is_empty());
    let mut list = Vec::new();
    for (section, threads) in sections {
        if section == Section::Idle {
            list.extend(unsent::section(app, look));
        }
        if threads.is_empty() {
            let pins = section == Section::Pinned && app.drags_to(Row::Pins);
            list.extend(pins.then(|| pin_here(app, look)));
            continue;
        }
        let (key, name) = match section {
            Section::Pinned => ("pinned", look.texts.pinned),
            Section::Needs => ("needs", look.texts.needs_you),
            Section::Working => ("working", look.texts.in_work),
            Section::Drafts | Section::Idle => ("idle", look.texts.idle),
        };
        let heading = folds(section, name, threads.len(), app, look);
        list.push(group(key, Some(heading), cards(app, overview::unfolded(app, section, threads), look)));
    }
    if !any {
        list.push(nobody(app, look));
    }
    list.extend(shelves(app, look));
    list
}

/// The heading of a part, which shows and hides what is in it.
pub fn folds(section: Section, name: &str, count: usize, app: &App, look: &Look) -> El {
    folding(name, count, !app.list.folded.contains(&section), look).on_press(move |app: &mut App| {
        if !app.list.folded.remove(&section) {
            app.list.folded.insert(section);
        }
    })
}

/// The same above these threads, while one of them is dragged and none is pinned.
pub fn pin_among(app: &App, threads: &[&Thread], look: &Look) -> Option<El> {
    let Some(Row::Thread(dragged)) = app.list.dragged else { return None };
    let own = threads.iter().any(|it| it.id == dragged) && !threads.iter().any(|it| it.pinned);
    (own && app.drags_to(Row::Pins)).then(|| pin_here(app, look))
}

/// Takes the first thread that is pinned by dragging it.
fn pin_here(app: &App, look: &Look) -> El {
    takes(app, Row::Pins, drop_here("pin-here", &icons::PIN, look.texts.pin_here, look), look)
}

/// The outline of a place that a dragged thread can be let go over.
fn drop_here(key: &str, glyph: &'static Icon, said: &str, look: &Look) -> El {
    let muted = look.theme.t.sidebar_muted;
    row()
        .key(key.to_owned())
        .w_full()
        .h(size::FOLDER)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .radius(size::SMALL_ROW_RADIUS)
        .border(1.0, look.theme.t.sidebar_border)
        .child(icon(glyph, 12.0).color(muted).a11y_hidden())
        .child(text(said.to_owned()).font(font::SMALL_MEDIUM).color(muted))
}

/// Where a dragged thread is put away. They stay below the list, so that they are in sight however long it is.
pub fn places_away(app: &App, look: &Look) -> Option<El> {
    let texts = look.texts;
    let all = [
        (Shelf::Snoozed, "snooze-here", &icons::ALARM_CLOCK, texts.snooze_here),
        (Shelf::Settled, "settle-here", &icons::CIRCLE_CHECK, texts.settle_here),
    ];
    let places = all.into_iter().filter(|it| app.drags_to(Row::Away(it.0)));
    let places = places
        .map(|(shelf, key, glyph, said)| {
            takes(app, Row::Away(shelf), drop_here(key, glyph, said, look), look)
        })
        .collect::<Vec<_>>();
    let shown = (!places.is_empty()).then(|| col().key("put-away").w_full().px(size::INSET).pt(4.0).gap(4.0));
    shown.map(|it| it.children(places))
}

fn no_projects(look: &Look) -> El {
    let add = small(look, Some(&icons::PLUS), look.texts.add_project);
    nothing(look, look.texts.no_projects)
        .key("empty")
        .child(add.key("add-project").on_press(|app: &mut App, tx: &mut Tx| app.add_project_from(tx)))
}

/// No thread is active, in all projects or in those the list is limited to.
fn nobody(app: &App, look: &Look) -> El {
    let (scoped, texts) = (app.scoped(), look.texts);
    if scoped.is_empty() && !app.list.only.without.is_empty() {
        let all = small(look, None, texts.show_all_environments).key("all-environments");
        let all = all.on_press(|app: &mut App| app.leave_out(Vec::new()));
        return nothing(look, texts.no_threads_there).key("empty").child(all);
    }
    if scoped.is_empty() {
        return nothing(look, texts.no_threads).key("empty");
    }
    // Settled ones may well be there.
    let settled = !overview::threads(app, Shelf::Settled).is_empty();
    let one = scoped.first().filter(|_| scoped.len() == 1).and_then(|it| app.state.projects.get(it));
    let one = one.map(|it| app.title_of(it));
    let said = match (one, settled) {
        (Some(it), true) => texts.none_active_in.replacen("{}", &it, 1),
        (Some(it), false) => texts.no_threads_in.replacen("{}", &it, 1),
        (None, true) => texts.none_active_in_these.to_owned(),
        (None, false) => texts.no_threads_in_these.to_owned(),
    };
    let all = small(look, None, look.texts.show_all_projects).key("all-projects");
    nothing(look, &said).key("empty").child(all.on_press(|app: &mut App| app.limit_to(Vec::new())))
}

/// A sentence in the place of the list.
fn nothing(look: &Look, said: &str) -> El {
    let said = text(said.to_owned()).key("words").font(font::SMALL).wrap();
    let color = look.theme.t.muted_foreground;
    col().w_full().px(8.0).py(24.0).gap(8.0).items_center().child(said.color(color.alpha(0.6)))
}

/// A heading that shows and hides what is below it. It is fainter while that is hidden.
fn folding(name: &str, count: usize, open: bool, look: &Look) -> El {
    let t = &look.theme.t;
    let heading = heading(name, count, look)
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{name}, {count}"))
        .expanded(open)
        .focusable(true)
        .focus_ring(RING.0, RING.1, look.focus)
        .hover(t.row_hover);
    if open { heading } else { heading.group_opacity(0.6, 1.0) }
}

/// What was put away, with a heading that shows and hides it.
fn shelf(app: &App, shelf: Shelf, look: &Look) -> Option<El> {
    let (list, texts) = (&app.list, look.texts);
    let (key, name, open) = match shelf {
        // The settings have a page for what is archived.
        Shelf::Active | Shelf::Archived => return None,
        Shelf::Snoozed => ("snoozed", texts.snoozed, list.snoozed),
        Shelf::Settled => ("settled", texts.settled, list.settled),
    };
    let threads = overview::threads(app, shelf);
    if threads.is_empty() {
        return None;
    }
    let heading = folding(name, threads.len(), open, look).on_press(move |app: &mut App| match shelf {
        Shelf::Snoozed => app.list.snoozed = !app.list.snoozed,
        _ => app.list.settled = !app.list.settled,
    });
    if !open {
        return Some(group(key, Some(heading), None));
    }
    // A long one shows its newest, the rest on demand.
    let shown = SHELF + app.list.deeper.filter(|it| it.0 == shelf).map_or(0, |it| it.1);
    let hidden = threads.len().saturating_sub(shown);
    let more = (hidden > 0).then(|| {
        step(&icons::CHEVRON_DOWN, false, &(texts.show_more)(hidden.min(DEEPER)), look)
            .key("more")
            .on_press(move |app: &mut App| app.list.deeper = Some((shelf, shown - SHELF + DEEPER)))
    });
    let all = (shelf == Shelf::Settled).then(|| {
        step(&icons::HISTORY, false, texts.all_settled, look).key("all").on_press(App::show_settled)
    });
    let rows = threads.into_iter().take(shown).collect();
    let group = group(key, Some(heading), on_demand(rows, (size::THREAD_LOW, 0.0), look, loose));
    Some(group.children(more).children(all))
}

impl App {
    /// Whether a thread is an [`entry`]. That is only for a list without folders, and only while nobody arranged
    /// the rows.
    pub fn shows_entries(&self) -> bool {
        overview::grouping(self) == Grouping::State && self.two_lined() && self.list.layout.is_usual()
    }

    /// The setting is about the rows of one project.
    fn two_lined(&self) -> bool {
        self.settings.two_lines || self.railed().is_none()
    }
}

fn group(key: &str, heading: Option<El>, rows: Option<El>) -> El {
    col().key(key.to_owned()).w_full().gap(1.0).children(heading).children(rows)
}

pub fn heading(name: &str, count: usize, look: &Look) -> El {
    let muted = look.theme.t.sidebar_muted;
    let count = text(count.to_string()).key("count").font(font::SMALL).color(muted.alpha(muted.a * 0.8));
    row()
        .key("heading")
        .w_full()
        .h(size::FOLDER)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .radius(size::SMALL_ROW_RADIUS)
        .child(text(name.to_owned()).font(font::SMALL_MEDIUM).color(muted).truncate().shrink())
        .child(count)
}

/// A line that shows more of a list, or less of it.
pub fn step(glyph: &'static Icon, turned: bool, said: &str, look: &Look) -> El {
    let t = &look.theme.t;
    let glyph = icon(glyph, size::ICON).color(t.sidebar_muted).group_color(t.sidebar_foreground);
    let said = said.to_owned();
    row()
        .w_full()
        .h(size::THREAD_LOW)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(size::SMALL_ROW_RADIUS)
        .hover(t.row_hover)
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(said.clone())
        .focusable(true)
        .focus_ring(RING.0, RING.1, look.focus)
        .child(glyph.rotate(if turned { PI } else { 0.0 }).a11y_hidden())
        .child(
            text(said)
                .font(font::UI)
                .truncate()
                .shrink()
                .color(t.sidebar_muted)
                .group_color(t.sidebar_foreground),
        )
}

/// Threads that say themselves which project they belong to.
fn cards(app: &App, threads: Vec<&Thread>, look: &Look) -> Option<El> {
    // What takes the press is what it is dragged by.
    if app.shows_entries() {
        return on_demand(threads, (entry::HIGH, 0.0), look, |app, it, look| {
            movable(app, it, entry::entry(app, it, look), look)
        });
    }
    if app.railed().is_some() {
        return folder::rows(app, threads, look);
    }
    on_demand(threads, (parts::high(&app.list.layout), 2.0), look, |app, it, look| {
        movable(app, it, thread::card(app, it, look), look)
    })
}

/// A thread that was put away or found. It has no place of its own among the others, but can be dragged out.
fn loose(app: &App, thread: &Thread, look: &Look) -> El {
    let row = thread::slim(app, thread, look);
    if is_renamed(app, thread) { row } else { sorting::drags(Row::Thread(thread.id), row) }
}

fn is_renamed(app: &App, thread: &Thread) -> bool {
    app.list.renaming.as_ref().is_some_and(|it| it.0 == thread.id)
}

/// A thread that can be dragged to another place, unless it is being renamed.
pub fn movable(app: &App, thread: &Thread, row: El, look: &Look) -> El {
    if is_renamed(app, thread) {
        return row;
    }
    sortable(app, Row::Thread(thread.id), row, look)
}

/// Around the row of a thread, what it does wherever it stands.
fn place(app: &App, id: ThreadId, apart: f32, row: El) -> El {
    let place = col()
        .w_full()
        .py(apart)
        .hover_delays(prefetch::RESTS, Duration::ZERO)
        .on_hover_change(move |app: &mut App, inside, tx: &mut Tx| app.rest_on(id, inside, tx))
        .child(row)
        .children(shifts::guard(app, id));
    sweep::takes(Some(id), place)
}

/// The rows of threads. Only those in sight are built at all, so a long list costs no more than a short one.
/// A folded group has none: rows that leave it go at once, as they do elsewhere, instead of fading in its place.
pub fn on_demand(
    threads: Vec<&Thread>,
    (high, apart): (f32, f32),
    look: &Look,
    row: impl Fn(&App, &Thread, &Look) -> El + 'static,
) -> Option<El> {
    (!threads.is_empty()).then(|| {
        let ids: Rc<[ThreadId]> = threads.iter().map(|it| it.id).collect();
        let (keys, look) = (ids.clone(), look.clone());
        col().key("rows").w_full().gap(1.0).growth(GrowthSpec::default()).virtual_rows(
            ids.len(),
            high + 2.0 * apart,
            move |_: &App, i| keys[i].to_string().into(),
            move |app: &App, i| {
                let thread = app.state.threads.get(&ids[i]);
                thread.map_or_else(el, |it| place(app, it.id, apart, row(app, it, &look)))
            },
        )
    })
}
