//! The projects can be put into areas, such as one for work and one for what is one's own. The bar of the projects
//! and the list show only those of the area that is chosen.

use std::collections::BTreeSet;

use crucible_kit::{Button, Kind, Look, Size, separator, well};
use crucible_proto::{ProjectId, Thread};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, PointerPress, TextEdit, Tx, col, el, row, text};
use rune_kit::{Menu, MenuEntry, MenuItem, TextInput, context_menu};
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::overview::{self, Shelf, Wants};
use crate::sheet::Sheet;
use crate::sidebar::{Submenu, menu_item, state_dot};

/// How long a name gets. Several stand side by side.
const LONGEST: usize = 24;
const WIDTH: f32 = 420.0;
const HIGH: f32 = 26.0;
const FIELD: &str = "area-name";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Area {
    pub name: String,
    pub projects: BTreeSet<ProjectId>,
}

#[derive(Default)]
pub struct Areas {
    pub all: Vec<Area>,
    /// The one the list shows, by its name. All projects are there without one.
    pub chosen: Option<String>,
    naming: Option<Naming>,
    /// The menu of one of them, or that of all.
    menu: Option<(Option<String>, PointerPress)>,
}

struct Naming {
    /// The one that gets another name. Otherwise it is a new one.
    of: Option<String>,
    /// What goes into the new one.
    project: Option<ProjectId>,
    name: TextEdit,
}

enum Wrong {
    Empty,
    Long,
    Taken,
}

impl Areas {
    fn chosen(&self) -> Option<&Area> {
        self.all.iter().find(|it| Some(&it.name) == self.chosen.as_ref())
    }

    fn wrong(&self) -> Option<Wrong> {
        let naming = self.naming.as_ref()?;
        let name = naming.name.text.trim();
        let same =
            |it: &Area| it.name.to_lowercase() == name.to_lowercase() && Some(&it.name) != naming.of.as_ref();
        if name.is_empty() {
            Some(Wrong::Empty)
        } else if name.chars().count() > LONGEST {
            Some(Wrong::Long)
        } else {
            self.all.iter().any(same).then_some(Wrong::Taken)
        }
    }
}

impl App {
    fn is_in(&self, area: &Area, project: ProjectId) -> bool {
        area.projects.iter().any(|it| self.is_same(*it, project))
    }

    fn area_of(&self, project: ProjectId) -> Option<&Area> {
        self.areas.all.iter().find(|it| self.is_in(it, project))
    }

    /// The projects of the chosen area. `None` while all of them are shown.
    pub fn in_area(&self) -> Option<BTreeSet<ProjectId>> {
        let area = self.areas.chosen()?;
        Some(self.state.projects.keys().copied().filter(|it| self.is_in(area, *it)).collect())
    }

    /// Whether the chosen area has it, or there is none.
    pub fn area_has(&self, project: ProjectId) -> bool {
        self.areas.chosen().is_none_or(|it| self.is_in(it, project))
    }

    pub fn choose_area(&mut self, name: Option<String>) {
        if self.areas.chosen == name {
            return;
        }
        self.areas.chosen = name;
        self.list.marks.clear();
        self.list.to_top = true;
        // A project that is chosen stays so where it is there as well.
        let mut projects = self.scoped();
        projects.retain(|it| self.area_has(*it));
        self.limit_to(projects);
        self.project_of_area();
    }

    /// A new thread is not written for a project that is out of sight.
    fn project_of_area(&mut self) {
        if self.open.is_some() || self.free || self.project().is_some_and(|it| self.area_has(it)) {
            return;
        }
        let first = overview::offered(self).into_iter().map(|it| it.id).find(|it| self.area_has(*it));
        if let Some(first) = first {
            self.choose_project(Some(self.starts_in(first)));
        }
    }

    /// Whoever opens something of another area is there afterwards, or sees all where it belongs to none.
    pub fn follow_area(&mut self, project: Option<ProjectId>) {
        if !project.is_some_and(|it| self.area_has(it)) && self.areas.chosen.is_some() {
            self.areas.chosen = project.and_then(|it| self.area_of(it)).map(|it| it.name.clone());
        }
    }

    /// A project is in one area at most.
    pub fn put_in_area(&mut self, project: ProjectId, name: Option<&str>) {
        let same: Vec<_> = self.alike(project).into_iter().map(|it| it.id).chain([project]).collect();
        for area in &mut self.areas.all {
            area.projects.retain(|it| !same.contains(it));
            if Some(area.name.as_str()) == name {
                area.projects.insert(project);
            }
        }
    }

    /// What is added while an area is shown belongs to it.
    pub fn added_to_area(&mut self, project: ProjectId) {
        if let Some(name) = self.areas.chosen.clone() {
            self.put_in_area(project, Some(&name));
        }
    }

    pub fn name_area(&mut self, of: Option<String>, project: Option<ProjectId>, tx: &mut Tx) {
        let name = TextEdit::new(of.as_deref().unwrap_or_default());
        self.areas.naming = Some(Naming { of, project, name });
        tx.focus_when_shown(FIELD, tx.focus_visible());
    }

    fn save_area(&mut self) {
        if self.areas.wrong().is_some() {
            return;
        }
        let Some(naming) = self.areas.naming.take() else { return };
        let name = naming.name.text.trim().to_owned();
        if let Some(area) = self.areas.all.iter_mut().find(|it| Some(&it.name) == naming.of.as_ref()) {
            area.name.clone_from(&name);
            if self.areas.chosen == naming.of {
                self.areas.chosen = Some(name);
            }
            return;
        }
        self.areas.all.push(Area { name: name.clone(), projects: BTreeSet::new() });
        if let Some(project) = naming.project {
            self.put_in_area(project, Some(&name));
        }
    }

    /// Its projects are only in no area any more.
    fn remove_area(&mut self, name: &str) {
        if self.areas.chosen.as_deref() == Some(name) {
            self.choose_area(None);
        }
        self.areas.all.retain(|it| it.name != name);
    }

    pub fn open_areas(&mut self, of: Option<String>, at: PointerPress) {
        self.areas.menu = Some((of, at));
    }
}

/// The areas side by side above the list, once there are any.
pub fn strip(app: &App, look: &Look) -> Option<El> {
    if app.areas.all.is_empty() {
        return None;
    }
    let texts = look.texts;
    let chosen = app.areas.chosen().map(|it| it.name.as_str());
    let all = tab(app, None, texts.every_area, chosen.is_none(), look).key("area-all");
    let areas = app.areas.all.iter().enumerate();
    let areas = areas.map(|(at, it)| {
        let on = chosen == Some(it.name.as_str());
        tab(app, Some(it), &it.name, on, look).key(format!("area-{at}"))
    });
    let strip = row().key("areas").w_full().px(size::INSET).pb(6.0).gap(2.0).center_y();
    Some(strip.role("radiogroup").label(texts.areas).child(all).children(areas))
}

/// One of them. While another is chosen, a dot says that something in it wants the user.
fn tab(app: &App, area: Option<&Area>, name: &str, on: bool, look: &Look) -> El {
    let t = &look.theme.t;
    let waiting = area.filter(|_| !on && app.areas.chosen.is_some()).map(|it| waiting(app, it));
    let state = waiting.and_then(|it| state_dot(app, &it, look));
    let dot = state.map(|it| el().key("wants").size(5.0, 5.0).radius(2.5).fill(it.0).a11y_hidden());
    let label = state.map_or(name.to_owned(), |it| format!("{name}, {}", it.1));
    let (goes, opens) = (area.map(|it| it.name.clone()), area.map(|it| it.name.clone()));
    let ink = if on { t.sidebar_foreground } else { t.sidebar_muted };
    let tab = row()
        .h(HIGH)
        .min_w(0.0)
        .shrink()
        .px(9.0)
        .gap(5.0)
        .center_y()
        .radius(size::SMALL_ROW_RADIUS)
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("radio")
        .label(label)
        .a11y_selected(on)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .child(
            text(name.to_owned())
                .key("name")
                .font(font::SMALL_MEDIUM)
                .color(ink)
                .group_color(t.sidebar_foreground)
                .truncate()
                .shrink(),
        )
        .children(dot)
        .on_press(move |app: &mut App| app.choose_area(goes.clone()))
        .on_secondary_press(move |app: &mut App, at, _| app.open_areas(opens.clone(), at));
    if on { tab.fill(t.row_active) } else { tab.hover_fill(t.row_hover) }
}

/// The threads of an area that need the user or have news.
fn waiting<'a>(app: &'a App, area: &Area) -> Vec<&'a Thread> {
    let all = app.state.threads.values();
    let own =
        all.filter(|it| it.project.is_some_and(|it| area.projects.contains(&it) || app.is_in(area, it)));
    let own = own.filter(|it| overview::shelf(app, it) == Shelf::Active && !app.is_side_chat(it));
    own.filter(|it| overview::wants(app, it) != Wants::Nothing).collect()
}

/// In the menu of a project: which area it is in.
pub fn choices(app: &App, project: ProjectId, look: &Look) -> MenuItem {
    let texts = look.texts;
    let now = app.area_of(project).map(|it| it.name.clone());
    let choice = |name: &str, key: String, to: Option<String>| {
        let item = MenuItem::new(name.to_owned()).key(key).checked(now == to);
        MenuEntry::item(item.on_select(move |app: &mut App| {
            app.close_menu();
            app.put_in_area(project, to.as_deref());
        }))
    };
    let mut lines: Vec<_> = app
        .areas
        .all
        .iter()
        .enumerate()
        .map(|(at, it)| choice(&it.name, format!("in-area-{at}"), Some(it.name.clone())))
        .collect();
    if !lines.is_empty() {
        lines.push(choice(texts.no_area, "in-no-area".into(), None));
        lines.push(MenuEntry::Custom(row().w_full().px(8.0).py(4.0).child(separator(look))));
    }
    let new = MenuItem::new(texts.new_area).key("new-area").on_select_tx(move |app: &mut App, tx| {
        app.close_menu();
        app.name_area(None, Some(project), tx);
    });
    lines.push(MenuEntry::item(new));
    let open = app.list.submenu == Some(Submenu::Area);
    menu_item(look, &icons::FOLDER, texts.area, "area").submenu(lines, open).on_submenu(
        |app: &mut App, open| {
            if open {
                app.list.submenu = Some(Submenu::Area);
            } else {
                app.list.submenu.take_if(|it| *it == Submenu::Area);
            }
        },
    )
}

/// The menu of an area or of all of them, and the window that asks for a name.
pub fn over(app: &App, look: &Look, layer: &mut Vec<El>) {
    menu(app, look, layer);
    dialog(app, look, layer);
}

fn menu(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some((of, at)) = &app.areas.menu else { return };
    let texts = look.texts;
    let close = |app: &mut App| app.areas.menu = None;
    let mut menu: Menu = context_menu("areas-menu", el(), Some(*at)).label(texts.areas).on_close(close);
    if let Some(name) = of {
        let own = name.clone();
        let rename = menu_item(look, &icons::PENCIL, texts.rename, "rename-area");
        menu = menu.item(rename.on_select_tx(move |app: &mut App, tx| {
            app.areas.menu = None;
            app.name_area(Some(own.clone()), None, tx);
        }));
        let own = name.clone();
        let remove = menu_item(look, &icons::TRASH, texts.remove_area, "remove-area");
        menu = menu.item(remove.on_select(move |app: &mut App| {
            app.areas.menu = None;
            app.remove_area(&own);
        }));
    }
    let new = menu_item(look, &icons::PLUS, texts.new_area, "new-area");
    menu.item(new.on_select_tx(|app: &mut App, tx| {
        app.areas.menu = None;
        app.name_area(None, None, tx);
    }))
    .build_overlay(&look.theme.kit, layer);
}

fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(naming) = &app.areas.naming else { return };
    let (t, texts) = (&look.theme.t, look.texts);
    let wrong = app.areas.wrong();
    let field = TextInput::new(&naming.name)
        .plain()
        .label(texts.area_name)
        .placeholder(texts.area_example)
        .text_style(font::UI)
        .width(None)
        .on_edit(|app: &mut App| {
            let empty = || Naming { of: None, project: None, name: TextEdit::default() };
            &mut app.areas.naming.get_or_insert_with(empty).name
        })
        .on_submit(|app: &mut App, _| app.save_area())
        .build(&look.theme.kit)
        .key(FIELD);
    let words = wrong.as_ref().filter(|_| !naming.name.text.is_empty()).map(|it| match it {
        Wrong::Empty => texts.view_unnamed.to_owned(),
        Wrong::Long => texts.view_too_long.replacen("{}", &LONGEST.to_string(), 1),
        Wrong::Taken => texts.area_taken.to_owned(),
    });
    let words = words.map(|it| {
        let said = text(it).key("wrong").font(font::UI).color(t.destructive_foreground).wrap();
        said.live_region(rune::LiveRegion::Assertive)
    });
    let field = row().grow(1.0).min_w(0.0).child(field);
    let body = col()
        .gap(8.0)
        .child(text(texts.area_name).key("label").font(font::UI_MEDIUM).color(t.foreground))
        .child(well(look).key("field").w_full().h(28.0).px(8.0).child(field))
        .children(words);
    let back = |app: &mut App| app.areas.naming = None;
    let buttons = vec![
        Button::new(texts.cancel).kind(Kind::Outline).size(Size::Usual).build(look, back).key("cancel"),
        Button::new(texts.save)
            .kind(Kind::Main)
            .size(Size::Usual)
            .enabled(wrong.is_none())
            .build(look, App::save_area)
            .key("act"),
    ];
    let title = if naming.of.is_some() { texts.rename_area } else { texts.new_area };
    Sheet { key: "area", title, why: texts.area_detail, width: WIDTH, body: Some(body), buttons, back }.fill(
        |_, _, _| false,
        look,
        layer,
    );
}
