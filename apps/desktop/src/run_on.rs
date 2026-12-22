//! On which computer a new thread starts, for a project that is on several of them. The words and the order are those of
//! DevBench, see THIRD_PARTY_NOTICES.md.

use crucible_kit::Look;
use crucible_proto::ProjectId;
use crucible_theme::{font, size};
use rune::{Color, Cursor, El, FocusGroupAxis, Key, KeyEvent, Tx, col, icon, row, text};
use rune_kit::{Placement, Popover};

use crate::app::App;
use crate::others::Thing;
use crate::strip::quiet;

const MENU: &str = "run-on";

/// The project on each of the computers, if there is a choice.
pub fn places(app: &App) -> Vec<ProjectId> {
    let Some(project) = app.project().filter(|_| app.open.is_none()) else { return Vec::new() };
    let mut places = app.places_of(project);
    if places.len() < 2 {
        places.clear();
    }
    places
}

fn line_key(project: ProjectId) -> String {
    format!("run-on-{project}")
}

impl App {
    fn run_on(&mut self, project: ProjectId) {
        self.choosing_place = None;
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
    let project = app.project().filter(|_| !places(app).is_empty())?;
    let home = app.home_of(Thing::Project(project));
    let (name, open) = (app.name_of(&home), app.choosing_place == Some(MENU));
    let trigger = quiet(app.picture_of(&home), &name, short, look)
        .key(MENU)
        .label(texts.run_on)
        .description(name.clone())
        .help(name)
        .expanded(open)
        .on_press(move |app: &mut App, tx: &mut Tx| {
            app.choosing_place = (!open).then_some(MENU);
            tx.focus_when_shown(line_key(project), true);
        });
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
    let lines = places.into_iter().map(|project| {
        let home = app.home_of(Thing::Project(project));
        let (name, on) = (app.name_of(&home), app.project() == Some(project));
        let lit = t.foreground.alpha(0.08);
        row()
            .key(line_key(project))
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
            .child(icon(app.picture_of(&home), 12.0).color(t.muted_foreground).a11y_hidden())
            .child(text(name).font(font::UI).color(t.foreground).truncate().shrink())
            .on_press(move |app: &mut App, tx: &mut Tx| {
                app.details.folders = false;
                app.run_on(project);
                app.write(tx);
            })
    });
    let title = text(texts.run_on).font(font::SMALL_MEDIUM).color(t.muted_foreground);
    let lines = col()
        .key("computers")
        .w_full()
        .role("menu")
        .label(texts.run_on)
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Both)
        .children(lines);
    let title = row().key("title").h(28.0).px(8.0).center_y().child(title);
    Some(col().key("run-on-list").w_full().child(title).child(lines))
}
