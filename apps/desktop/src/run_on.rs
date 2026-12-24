//! On which computer a new thread starts, for a project that is on several of them. The words and the order are those of
//! DevBench, see THIRD_PARTY_NOTICES.md.

use crucible_kit::{Look, Texts};
use crucible_proto::ProjectId;
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, FocusGroupAxis, Icon, Key, KeyEvent, Tx, col, icon, row, text};
use rune_kit::{Placement, Popover};

use crate::app::App;
use crate::environments::balance::Spread;
use crate::others::Thing;
use crate::strip::quiet;

const MENU: &str = "run-on";

/// The project on each of the computers, if there is a choice or it could go to one more.
pub fn places(app: &App) -> Vec<ProjectId> {
    let Some(project) = app.project().filter(|_| app.open.is_none()) else { return Vec::new() };
    let mut places = app.places_of(project);
    if places.len() < 2 && app.could_place(project).is_empty() {
        places.clear();
    }
    places
}

/// What the user chose: a computer, or that it is left to Crucible.
pub fn chosen(app: &App, texts: &Texts) -> Option<(&'static Icon, String)> {
    let project = app.project().filter(|_| !places(app).is_empty())?;
    let spread = match app.environments.spread {
        Spread::No => {
            let home = app.home_of(Thing::Project(project));
            return Some((app.picture_of(&home), app.name_of(&home)));
        }
        _ if app.is_weighing() => texts.balance_looking,
        Spread::Yes => texts.balance_auto,
        Spread::Nowhere => texts.balance_nowhere,
    };
    Some((&icons::SCALE, spread.to_owned()))
}

const AUTO: &str = "run-on-auto";

fn line_key(project: ProjectId) -> String {
    format!("run-on-{project}")
}

impl App {
    /// The list of computers below the field.
    pub fn open_places(&mut self, tx: &mut Tx) {
        let Some(project) = self.project() else { return };
        self.choosing_place = (self.choosing_place != Some(MENU)).then_some(MENU);
        let begins = if self.environments.spread == Spread::No { line_key(project) } else { AUTO.to_owned() };
        tx.focus_when_shown(begins, tx.focus_visible());
    }

    /// The next computer that has the project.
    pub fn next_place_to_run(&mut self) {
        let all = places(self);
        let at = all.iter().position(|it| self.project() == Some(*it));
        if let Some(next) = at.and_then(|at| all.get((at + 1) % all.len())) {
            self.run_on(*next);
        }
    }

    fn run_on(&mut self, project: ProjectId) {
        self.choosing_place = None;
        self.environments.spread = Spread::No;
        if self.project() != Some(project) {
            self.choose_project(Some(project));
        }
        // Whoever chose a computer is not sent to another one.
        self.wished = true;
    }
}

/// The button below the field, with the list it opens.
pub fn button(app: &App, look: &Look, short: bool, layer: &mut Vec<El>) -> Option<El> {
    let texts = look.texts;
    let (glyph, name) = chosen(app, texts)?;
    let open = app.choosing_place == Some(MENU);
    let trigger = quiet(glyph, &name, short, look)
        .key(MENU)
        .label(texts.run_on)
        .description(name.clone())
        .help(name)
        .expanded(open)
        .on_press(App::open_places);
    let mut popover = Popover::new("run-on-menu")
        .trigger(trigger)
        .label(texts.run_on)
        .open(open)
        .placement(Placement::BottomStart)
        .boundary(crate::view::BELOW_BAR)
        .gutter(4.0)
        .padding(4.0)
        .on_key(|app: &mut App, key: &KeyEvent, _: &mut Tx| {
            key.key == Key::Escape && app.choosing_place.take().is_some()
        })
        .on_close(|app: &mut App| app.choosing_place = None);
    if open {
        popover = popover.child(col().w_full().children(list(app, look)));
    }
    Some(popover.build(&look.theme.kit, layer))
}

/// The computers to choose from, below their title.
pub fn list(app: &App, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let places = places(app);
    if places.is_empty() {
        return None;
    }
    let spread = app.environments.spread != Spread::No;
    let line = |key: String, glyph: &'static Icon, name: String, on: bool| {
        let lit = t.foreground.alpha(0.08);
        row()
            .key(key)
            .w_full()
            .h(29.0)
            .px(8.0)
            .gap(6.0)
            .center_y()
            .radius(size::SMALL_RADIUS)
            .fill(if on { lit } else { Color::TRANSPARENT })
            .hover(lit)
            .cursor(Cursor::Pointer)
            .role("menuitemradio")
            .checked(on)
            .label(name.clone())
            .focusable(true)
            .focus_ring(2.0, -2.0, t.ring)
            .child(icon(glyph, 12.0).color(t.muted_foreground).a11y_hidden())
            .child(text(name).key("said").font(font::UI).color(t.foreground).truncate().shrink())
    };
    let auto = (app.environments.kept.balanced && places.len() > 1).then(|| {
        let name = chosen(app, texts).filter(|_| spread).map_or(texts.balance_auto.to_owned(), |it| it.1);
        line(AUTO.into(), &icons::SCALE, name, spread).on_press(|app: &mut App, tx: &mut Tx| {
            app.details.folders = false;
            app.balance_again();
            app.write(tx);
        })
    });
    let lines = places.into_iter().map(|project| {
        let home = app.home_of(Thing::Project(project));
        let on = !spread && app.project() == Some(project);
        line(line_key(project), app.picture_of(&home), app.name_of(&home), on).on_press(
            move |app: &mut App, tx: &mut Tx| {
                app.details.folders = false;
                app.run_on(project);
                app.write(tx);
            },
        )
    });
    let more = app.project().filter(|it| !app.could_place(*it).is_empty()).map(|project| {
        let name = text(texts.place_title).key("said").font(font::UI).color(t.muted_foreground);
        row()
            .key("run-on-more")
            .w_full()
            .h(29.0)
            .px(8.0)
            .gap(6.0)
            .center_y()
            .radius(size::SMALL_RADIUS)
            .hover(t.foreground.alpha(0.08))
            .cursor(Cursor::Pointer)
            .role("menuitem")
            .label(texts.place_title)
            .focusable(true)
            .focus_ring(2.0, -2.0, t.ring)
            .child(icon(&icons::PLUS, 12.0).color(t.muted_foreground).a11y_hidden())
            .child(name.truncate().shrink())
            .on_press(move |app: &mut App, tx: &mut Tx| app.ask_to_place(project, tx))
    });
    let title = text(texts.run_on).font(font::SMALL_MEDIUM).color(t.muted_foreground);
    let lines = col()
        .key("computers")
        .w_full()
        .role("menu")
        .label(texts.run_on)
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Both)
        .children(auto)
        .children(lines)
        .children(more);
    let title = row().key("title").h(28.0).px(8.0).center_y().child(title);
    Some(col().key("run-on-list").w_full().child(title).child(lines))
}
