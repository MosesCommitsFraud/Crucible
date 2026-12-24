//! What stands at the top of the list: what searches it, what limits it to some projects, and what starts a thread.

use crucible_kit::{Button, KeepsFocus, Kind, Look, Size};
use crucible_proto::ProjectId;
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Key, KeyEvent, ScrollSpec, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{Menu, MenuItem, Placement, Popover, TextInput};

use super::{button, quiet};
use crate::app::App;
use crate::emblem::emblem;
use crate::overview::{self, Only};
use crate::shortcuts::Shortcut;

mod computers;
mod ends;

pub const SEARCH: &str = "sidebar-search";
const FIELD: &str = "scope-search";
const SIDE: f32 = 28.0;
const WIDTH: f32 = 288.0;
/// So many searches are remembered.
const SEARCHES: usize = 10;

/// The menu that limits the list to projects, while it is open.
#[derive(Default)]
pub struct Scope {
    pub search: TextEdit,
    /// Where the arrows are, and for which words.
    line: usize,
    searched: String,
    /// The projects as they stood when it was opened. Pinning one does not move it away from the pointer.
    order: Vec<ProjectId>,
    /// Whether the computers are unfolded.
    computers: bool,
    /// Whose pin the pointer is on.
    on_pin: Option<ProjectId>,
}

#[derive(Clone, Copy, PartialEq)]
enum Entry {
    Add,
    All,
    Project(ProjectId),
}

/// How many buttons [`tools`] has at rest.
pub fn count(app: &App) -> usize {
    2 + usize::from(adds(app)) + usize::from(asks_where(app))
}

/// The bar with the projects has a button for another one itself.
fn adds(app: &App) -> bool {
    !app.settings.rail
}

/// Whether the field takes the place of the other buttons.
pub fn searches_now(app: &App) -> bool {
    app.list.searching || !app.list.search.text.is_empty() || app.list.searches.is_open()
}

pub fn tools(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (open, any) = (searches_now(app), !app.state.projects.is_empty());
    let add = button(&icons::FOLDER_PLUS, look.texts.add_project, look, SIDE, size::ICON).key("add");
    let add = add.on_press(|app: &mut App, tx: &mut Tx| app.add_project_from(tx));
    let new = button(&icons::SQUARE_PEN, look.texts.new_thread, look, SIDE, size::ICON).key("new");
    let new = new.help(new_said(app, look));
    let new = if any || !app.state.threads.is_empty() {
        new.on_press(|app: &mut App, tx: &mut Tx| {
            if tx.mods().shift {
                app.new_thread(app.place());
                app.write(tx);
            } else {
                app.ask_where(tx);
            }
        })
    } else {
        new.disabled(true).opacity(0.64)
    };
    row()
        .key("tools")
        .grow(1.0)
        .min_w(0.0)
        .justify_end()
        .center_y()
        .child(search(app, open, look, layer))
        .children(asks_where(app).then(|| menu(app, look, layer)))
        .children((adds(app) && !open).then_some(add))
        .child(new)
}

/// A button that becomes a field, until the keyboard leaves that without words in it.
fn search(app: &App, open: bool, look: &Look, layer: &mut Vec<El>) -> El {
    let t = &look.theme.t;
    if !open {
        let sign = button(&icons::SEARCH, look.texts.search_threads, look, SIDE, size::ICON).key("open");
        return row().key("search").child(sign.on_press(App::search_list));
    }
    let mut kit = look.theme.kit.clone();
    kit.c.text_faint = t.sidebar_muted;
    let field = TextInput::new(&app.list.search)
        .plain()
        .label(look.texts.search_threads)
        .placeholder(look.texts.search)
        .text_style(font::UI)
        .height(SIDE)
        .width(None)
        .on_edit(|app: &mut App| &mut app.list.search)
        .on_change(|app: &mut App, _| {
            app.list.picked = None;
            app.search_said();
        })
        .on_focus_change(|app: &mut App, inside, _| app.list.searching = inside)
        .on_key_preview(App::hit_key)
        .on_submit(|app: &mut App, _| app.note_search())
        .build(&kit)
        .key(SEARCH);
    let words = row().key("text").child(field);
    let clear = (!app.list.search.text.is_empty()).then(|| {
        let clear = Button::sign(&icons::X, look.texts.clear_thread_search).kind(Kind::GhostMuted);
        let clear = clear.size(Size::Xs).sign_size(12.0).build(look, |app: &mut App, tx: &mut Tx| {
            app.stop_search();
            app.search_list(tx);
        });
        clear.key("clear")
    });
    row()
        .key("search")
        .grow(1.0)
        .min_w(0.0)
        .h(SIDE)
        .pl(6.0)
        .pr(2.0)
        .center_y()
        .radius(size::SMALL_ROW_RADIUS)
        .fill(t.row_hover)
        .focus_within_ring(1.0, -1.0, t.ring.alpha(t.ring.a * 0.7))
        .child(icon(&icons::SEARCH, 14.0).color(quiet(look)).a11y_hidden())
        .child(words.ml(-3.0).grow(1.0).min_w(0.0))
        .children((!app.list.searched.is_empty()).then(|| searches(app, look, layer)))
        .children(clear)
}

/// Whether the menu of the projects has something to say that the bar of the projects does not.
fn asks_where(app: &App) -> bool {
    let any = !app.state.projects.is_empty();
    any && (!app.settings.rail || app.scoped().len() > 1 || app.homes().len() > 1)
}

/// What the button does, and what it does with Shift where that is something else.
fn new_said(app: &App, look: &Look) -> String {
    let texts = look.texts;
    let with = |said: &str, of| match app.shortcuts.said(of, texts) {
        Some(keys) => format!("{said} ({keys})"),
        None => said.to_owned(),
    };
    let first = with(texts.new_thread, Shortcut::NewThread);
    if app.place().is_some() || overview::offered(app).len() < 2 {
        return first;
    }
    format!("{first}\n{}", with(texts.new_thread_shift, Shortcut::NewHere))
}

/// The menu of what was looked for last.
fn searches(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let said = look.texts.recent_searches;
    let sign = Button::sign(&icons::HISTORY, said).kind(Kind::GhostMuted).size(Size::Xs).sign_size(12.0);
    let menu = Menu::new("searches")
        .label(said)
        .placement(Placement::BottomEnd)
        // Without the keyboard the field closes, and this with it.
        .trigger(sign.on(app.list.searches.is_open()).face(look).keeps_focus())
        .open_state(&app.list.searches, |app: &mut App| &mut app.list.searches);
    let menu = app.list.searched.iter().fold(menu, |menu, it| {
        let words = it.clone();
        menu.item(MenuItem::new(it.clone()).on_select(move |app: &mut App| {
            app.list.search = TextEdit::new(&words);
            app.search_said();
        }))
    });
    let forget = MenuItem::new(look.texts.forget_searches).key("forget").on_select(|app: &mut App| {
        app.stop_search();
        app.list.searched.clear();
    });
    menu.separator().item(forget).build(&look.theme.kit, layer)
}

fn menu(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let chosen: Vec<_> = app.scoped().iter().filter_map(|it| app.state.projects.get(it)).collect();
    let label = if chosen.is_empty() {
        texts.projects.to_owned()
    } else {
        let names: Vec<_> = chosen.iter().map(|it| app.title_of(it)).collect();
        format!("{}: {}", texts.projects, names.join(", "))
    };
    let limited = app.homes_said(texts);
    let label = limited.as_ref().map_or(label.clone(), |it| format!("{label} · {it}"));
    let trigger = button(&icons::LIST_FILTER, &label, look, SIDE, size::ICON).key("scope");
    let trigger = match chosen.as_slice() {
        [] => trigger,
        [one] => face(look, &label).child(emblem(app, one, look, size::ICON)),
        [one, two, ..] => {
            let second = row().radius(size::SMALL_RADIUS).fill(look.theme.t.sidebar).ml(-4.0);
            let second = second.child(emblem(app, two, look, 14.0));
            face(look, &label).child(emblem(app, one, look, 14.0)).child(second)
        }
    };
    let dot = limited.is_some().then(|| {
        let t = &look.theme.t;
        let dot = el().size(6.0, 6.0).radius(3.0).fill(t.warning);
        let ring = row().key("limited").absolute(SIDE - 12.0, 2.0).size(10.0, 10.0).center().radius(5.0);
        ring.fill(t.sidebar).child(dot).a11y_hidden()
    });
    let trigger = trigger.children(dot);
    let open = app.list.scope.is_some();
    let trigger = if open { trigger.fill(look.theme.t.row_hover) } else { trigger };
    let trigger = trigger.expanded(open).on_press(|app: &mut App, tx: &mut Tx| app.toggle_scope(tx));
    let mut popover = Popover::new("scope")
        .trigger(trigger)
        .label(texts.projects)
        .open(open)
        .placement(Placement::BottomStart)
        .boundary(crate::view::BELOW_BAR)
        .padding(0.0)
        .width(WIDTH)
        .on_key(App::scope_key)
        .on_close(|app: &mut App| app.list.scope = None);
    if let Some(scope) = &app.list.scope {
        popover = popover.child(body(app, scope, look));
    }
    popover.build(&look.theme.kit, layer)
}

/// The button with the signs of what the list is limited to.
fn face(look: &Look, label: &str) -> El {
    row()
        .key("scope")
        .size(SIDE, SIDE)
        .center()
        .radius(size::CONTROL_RADIUS)
        .hover(look.theme.t.row_hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
}

fn body(app: &App, scope: &Scope, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let field = TextInput::new(&scope.search)
        .plain()
        .label(texts.search_projects)
        .placeholder(texts.search_projects)
        .text_style(font::UI)
        .height(26.0)
        .width(None)
        .on_edit(|app: &mut App| match &mut app.list.scope {
            Some(scope) => &mut scope.search,
            None => &mut app.list.search,
        })
        .on_key_preview(App::scope_key)
        .build(&look.theme.kit)
        .key(FIELD);
    let search = row()
        .key("search")
        .w_full()
        .h(26.0)
        .center_y()
        .child(icon(&icons::SEARCH, size::ICON).color(t.muted_foreground.alpha(0.55)).a11y_hidden())
        .child(row().key("text").ml(-3.0).grow(1.0).min_w(0.0).child(field));
    let line = el().key("line").w_full().h(1.0).fill(t.primary);
    let entries = app.scope_entries(scope);
    let at = scope.at();
    let none = entries.is_empty().then(|| {
        let said = text(texts.nothing_found).font(font::UI).color(t.muted_foreground);
        row().key("nothing").w_full().h(32.0).center().child(said)
    });
    let rows = entries.iter().enumerate().map(|(i, it)| entry(app, *it, i, i == at, look));
    col()
        .key("body")
        .w_full()
        .min_h(0.0)
        .shrink()
        .child(col().key("head").w_full().px(13.0).pt(10.0).gap(6.0).child(search).child(line))
        .child(
            col()
                .key("list")
                .w_full()
                .max_h(368.0)
                .min_h(0.0)
                .shrink()
                .padding(5.0)
                .scroll(ScrollSpec::default())
                .role("listbox")
                .label(texts.projects)
                .children(rows)
                .children(none),
        )
        .children(computers::filter(app, scope, look))
}

fn entry(app: &App, entry: Entry, at: usize, pointed: bool, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let sign = |glyph| icon(glyph, size::ICON).color(t.muted_foreground).a11y_hidden();
    let project = match entry {
        Entry::Project(id) => app.state.projects.get(&id),
        _ => None,
    };
    let title = project.map(|it| app.title_of(it)).unwrap_or_default();
    let (sign, name, chosen) = match (entry, project) {
        (Entry::Add, _) => (sign(&icons::FOLDER_PLUS), texts.add_project, false),
        (_, Some(it)) => (emblem(app, it, look, size::ICON), &*title, app.scoped().contains(&it.id)),
        _ => (sign(&icons::FOLDER), texts.all_projects, app.scoped().is_empty()),
    };
    let badge = chosen.then(|| {
        let check = icon(&icons::CHECK, 8.0).color(t.primary_foreground);
        row()
            .key("chosen")
            .absolute(6.0, 6.0)
            .size(16.0, 16.0)
            .center()
            .radius(8.0)
            .fill(t.popover)
            .child(row().size(12.0, 12.0).center().radius(6.0).fill(t.primary).child(check))
            .a11y_hidden()
    });
    let row = row()
        .key(line_key(at))
        .w_full()
        .h(32.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(size::SMALL_RADIUS)
        .cursor(Cursor::Pointer)
        .role("option")
        .label(name)
        .a11y_selected(chosen)
        .child(row().key("sign").size(size::ICON, size::ICON).child(sign).children(badge))
        .child(text(name.to_owned()).font(font::UI).color(t.foreground).truncate().shrink())
        .children(project.and_then(|it| ends::badge(app, it.id, look)))
        .children(project.map(|it| ends::acts(app, it, pointed, look)).into_iter().flatten())
        .on_hover_change(move |app: &mut App, inside, _| {
            if inside {
                app.point_in_scope(at);
            }
        })
        .on_press(move |app: &mut App, tx: &mut Tx| {
            let more = tx.mods().shift;
            app.take_scope(entry, more, tx);
        });
    let row = match entry {
        Entry::Project(id) => {
            row.on_secondary_press(move |app: &mut App, _, _: &mut Tx| app.set_from_scope(id))
        }
        _ => row,
    };
    if pointed { row.fill(t.foreground.alpha(0.09)) } else { row }
}

fn line_key(line: usize) -> String {
    format!("scope-{line}")
}

impl Scope {
    /// Other words start at the first entry again.
    fn at(&self) -> usize {
        if self.searched == self.search.text { self.line } else { 0 }
    }
}

impl App {
    /// What was marked may not be listed any more, and another list starts at its top.
    pub fn limit(&mut self, only: Only) {
        if self.list.only != only {
            self.list.marks.clear();
            self.list.to_top = true;
        }
        self.list.only = only;
        self.search_said();
    }

    pub fn limit_to(&mut self, projects: Vec<ProjectId>) {
        self.limit(Only { projects, ..self.list.only.clone() });
    }

    /// The projects the list is limited to, or none if it shows all of them.
    pub fn scoped(&self) -> Vec<ProjectId> {
        let mut scoped = Vec::new();
        for id in self.list.only.projects.iter().filter(|it| self.state.projects.contains_key(it)) {
            let first = self.first_of(*id);
            if !scoped.contains(&first) {
                scoped.push(first);
            }
        }
        scoped
    }

    pub fn toggle_scope(&mut self, tx: &mut Tx) {
        if self.list.scope.take().is_some() {
            return;
        }
        let order = overview::offered(self).into_iter().map(|it| it.id).collect();
        let computers = self.homes().iter().any(|it| self.list.only.without.contains(it));
        let mut scope = Scope { order, computers, ..Scope::default() };
        let first = self.scoped().first().map_or(Entry::All, |it| Entry::Project(*it));
        scope.line = self.scope_entries(&scope).iter().position(|it| *it == first).unwrap_or(0);
        self.list.scope = Some(scope);
        tx.focus_when_shown(FIELD, false);
    }

    fn scope_entries(&self, scope: &Scope) -> Vec<Entry> {
        let words = scope.search.text.trim().to_lowercase();
        let mut projects = overview::offered(self);
        projects.retain(|it| self.lists_project(it.id) && self.title_of(it).to_lowercase().contains(&words));
        projects.sort_by_key(|it| scope.order.iter().position(|id| *id == it.id).unwrap_or(usize::MAX));
        let fixed = words.is_empty().then_some([Entry::Add, Entry::All]);
        fixed.into_iter().flatten().chain(projects.into_iter().map(|it| Entry::Project(it.id))).collect()
    }

    fn point_in_scope(&mut self, line: usize) {
        if let Some(scope) = &mut self.list.scope {
            scope.line = line;
            scope.searched = scope.search.text.clone();
        }
    }

    fn scope_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(scope) = &self.list.scope else { return false };
        let (at, entries) = (scope.at(), self.scope_entries(scope));
        if let Some(Entry::Project(project)) = entries.get(at) {
            if self.means(key, Shortcut::Pin, tx) {
                self.pin_in_scope(*project);
                return true;
            }
            if key.key == Key::ContextMenu || (key.key == Key::Function(10) && key.mods.shift) {
                self.set_from_scope(*project);
                return true;
            }
        }
        match key.key {
            Key::Escape => self.list.scope = None,
            Key::Up | Key::Down => {
                let last = entries.len().saturating_sub(1);
                let line = if key.key == Key::Up { at.saturating_sub(1) } else { (at + 1).min(last) };
                self.point_in_scope(line);
                tx.scroll_into_view(line_key(line));
            }
            Key::Enter => {
                if let Some(entry) = entries.get(at) {
                    self.take_scope(*entry, key.mods.shift, tx);
                }
            }
            _ => return false,
        }
        true
    }

    /// `more` adds a project to those that are chosen, or takes it away, and leaves the menu open.
    fn take_scope(&mut self, entry: Entry, more: bool, tx: &mut Tx) {
        match entry {
            Entry::Add => self.add_project_from(tx),
            Entry::All => self.limit_to(Vec::new()),
            Entry::Project(project) if more => {
                let mut projects = self.scoped();
                match projects.iter().position(|it| *it == project) {
                    Some(at) => _ = projects.remove(at),
                    None => projects.push(project),
                }
                return self.limit_to(projects);
            }
            Entry::Project(project) => self.limit_to(vec![project]),
        }
        self.list.scope = None;
    }

    fn search_list(&mut self, tx: &mut Tx) {
        self.list.searching = true;
        tx.focus(SEARCH, tx.focus_visible());
    }

    /// Keeps the words that are looked for now.
    pub fn note_search(&mut self) {
        let words = self.list.search.text.trim().to_owned();
        if !words.is_empty() {
            let searched = &mut self.list.searched;
            searched.retain(|it| *it != words);
            searched.insert(0, words);
            searched.truncate(SEARCHES);
        }
    }

    pub fn stop_search(&mut self) {
        self.note_search();
        self.list.search = TextEdit::new("");
        self.list.picked = None;
        self.search_said();
    }
}
