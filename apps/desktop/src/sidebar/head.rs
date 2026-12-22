//! The top of the sidebar: the name of the program, and the way back and on again.

use crucible_kit::{Button, Kind, Look};
use crucible_theme::{font, icons, size};
use rune::{El, icon, row, text};

use crate::app::App;

const SIDE: f32 = 28.0;

/// Where the button that hides the sidebar stands, right of the lights of macOS.
fn start(lights: f32) -> f32 {
    if lights > 0.0 { (lights + 12.0).max(91.0) } else { 13.0 }
}

/// What that button and the window's own ones take at the left where there is no sidebar.
pub fn signs(lights: f32) -> f32 {
    start(lights) + SIDE + 12.0
}

pub fn head(app: &App, look: &Look, lights: f32) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let step = |glyph, label, key: &'static str, can: bool, go: fn(&mut App)| {
        let button = Button::sign(glyph, label).kind(Kind::Ghost).sign_size(14.0).enabled(can);
        button.build(look, move |app: &mut App| go(app)).key(key)
    };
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
    row()
        .key("head")
        .w_full()
        .h(look.bar)
        .pl(start(lights) + SIDE)
        .pr(12.0)
        .center_y()
        .window_drag()
        .child(row().key("brand").grow(1.0).min_w(0.0).justify_center().child(brand))
        .child(step(&icons::ARROW_LEFT, texts.go_back, "back", app.can_go_to_last(), App::go_to_last))
        .child(step(&icons::ARROW_RIGHT, texts.go_forward, "on", app.can_go_to_next(), App::go_to_next))
}

/// Hides the sidebar and brings it back. It stands at the same place either way.
pub fn toggle(app: &App, look: &Look, lights: f32) -> El {
    let glyph = if super::shown(app) { &icons::PANEL_LEFT_CLOSE } else { &icons::PANEL_LEFT };
    let button = Button::sign(glyph, look.texts.toggle_sidebar).kind(Kind::Ghost).sign_size(14.0);
    row()
        .key("toggle-place")
        .absolute(start(lights), (look.bar - SIDE) / 2.0)
        .child(button.build(look, |app: &mut App| app.sidebar = !app.sidebar).key("toggle"))
}
