//! The top of the sidebar: the name of the program, and the way back and on again.

use crucible_kit::{Button, Kind, Look};
use crucible_theme::{font, icons, size};
use rune::{El, PointerPress, Tx, icon, row, text};

use super::rail;
use crate::app::App;

const SIDE: f32 = 28.0;

/// Where the button that hides the sidebar stands, right of the lights of macOS. It is
/// measured from the end of the bar with the projects.
fn start(app: &App, lights: f32) -> f32 {
    let rail = rail::width(app);
    if lights > 0.0 { ((lights + 12.0).max(91.0) - rail).max(13.0) } else { 13.0 }
}

/// What that button and the window's own ones take at the left where there is no sidebar.
pub fn signs(app: &App, lights: f32) -> f32 {
    start(app, lights) + SIDE + 12.0
}

pub fn head(app: &App, look: &Look, lights: f32) -> El {
    let t = &look.theme.t;
    if rail::width(app) > 0.0 {
        let name = place(app, look);
        let name = row().key("brand").grow(1.0).min_w(0.0).pl(6.0).pr(4.0).child(name);
        return line(app, look, lights, name);
    }
    let brand = row()
        .key("home")
        .h(28.0)
        .gap(5.0)
        .center_y()
        .radius(size::SMALL_ROW_RADIUS)
        .role("button")
        .label("Crucible")
        .focusable(true)
        .cursor(rune::Cursor::Pointer)
        .child(icon(&icons::CRUCIBLE, 14.0).color(t.sidebar_foreground).a11y_hidden())
        .child(text("Crucible").key("name").font(font::UI_MEDIUM).color(t.muted_foreground).a11y_hidden())
        .on_press(|app: &mut App| app.new_thread(None));
    let brand = row().key("brand").grow(1.0).min_w(0.0).justify_center().child(brand);
    line(app, look, lights, brand)
}

fn line(app: &App, look: &Look, lights: f32, name: El) -> El {
    let texts = look.texts;
    let step = |glyph, label, key: &'static str, can: bool, go: fn(&mut App)| {
        let button = Button::sign(glyph, label).kind(Kind::Ghost).sign_size(14.0).enabled(can);
        button.build(look, move |app: &mut App| go(app)).key(key)
    };
    row()
        .key("head")
        .w_full()
        .h(look.bar)
        .pl(start(app, lights) + SIDE)
        .pr(12.0)
        .center_y()
        .window_drag()
        .child(name)
        .child(step(&icons::ARROW_LEFT, texts.go_back, "back", app.can_go_to_last(), App::go_to_last))
        .child(step(&icons::ARROW_RIGHT, texts.go_forward, "on", app.can_go_to_next(), App::go_to_next))
}

/// Beside the bar of the projects, the name of the one that is chosen, which opens what can be done with it.
fn place(app: &App, look: &Look) -> El {
    let t = &look.theme.t;
    let project = app.railed().and_then(|it| app.state.projects.get(&it));
    let title = project.map_or_else(|| look.texts.all_projects.to_owned(), |it| app.title_of(it));
    let name = text(title.clone()).key("name").font(font::UI_MEDIUM).color(t.sidebar_foreground);
    let line = row().key("place").h(SIDE).min_w(0.0).px(6.0).gap(4.0).center_y();
    let line = line.radius(size::SMALL_ROW_RADIUS).child(name.truncate().shrink());
    let Some(id) = project.map(|it| it.id) else { return line };
    let more = icon(&icons::CHEVRON_DOWN, 12.0).color(t.sidebar_muted).a11y_hidden();
    line.child(more)
        .role("button")
        .label(title)
        .focusable(true)
        .cursor(rune::Cursor::Pointer)
        .hover(t.row_hover)
        .on_press(move |app: &mut App, tx: &mut Tx| {
            let at = tx.press_point().map_or(PointerPress { x: 80.0, y: 40.0 }, |it| it.window());
            app.list.project_menu = Some((id, at));
        })
}

/// Hides the sidebar and brings it back. It stands at the same place either way.
pub fn toggle(app: &App, look: &Look, lights: f32) -> El {
    let glyph = if super::shown(app) { &icons::PANEL_LEFT_CLOSE } else { &icons::PANEL_LEFT };
    let button = Button::sign(glyph, look.texts.toggle_sidebar).kind(Kind::Ghost).sign_size(14.0);
    row()
        .key("toggle-place")
        .absolute(rail::width(app) + start(app, lights), (look.bar - SIDE) / 2.0)
        .child(button.build(look, |app: &mut App| app.sidebar = !app.sidebar).key("toggle"))
}
