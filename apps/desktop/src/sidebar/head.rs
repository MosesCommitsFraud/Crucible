//! The top of the sidebar: the way back and on again, and what is done with the list as a whole.

use crucible_kit::{Button, Kind, Look};
use crucible_proto::Thread;
use crucible_theme::{font, icons, size};
use rune::{Color, El, PointerPress, Tx, icon, row, text};

use super::{edge, rail, scope, state};
use crate::app::App;
use crate::overview::{self, Shelf, Wants};

const SIDE: f32 = 28.0;
/// What stays free at the right.
const END: f32 = 8.0;
/// How high the number at the button is.
const COUNT: f32 = 14.0;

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

pub fn head(app: &App, look: &Look, lights: f32, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let start = start(app, lights) + SIDE;
    let step = |glyph, label, key: &'static str, can: bool, go: fn(&mut App)| {
        let button = Button::sign(glyph, label).kind(Kind::Ghost).sign_size(14.0).enabled(can);
        button.build(look, move |app: &mut App| go(app)).key(key)
    };
    // They have keys as well, so in a narrow list they give way first.
    let room = edge::wide(app) - start - END - SIDE * scope::count(app) as f32;
    let steps = (room >= 2.0 * SIDE && !scope::searches_now(app)).then(|| {
        [
            step(&icons::ARROW_LEFT, texts.go_back, "back", app.can_go_to_last(), App::go_to_last),
            step(&icons::ARROW_RIGHT, texts.go_forward, "on", app.can_go_to_next(), App::go_to_next),
        ]
    });
    row()
        .key("head")
        .w_full()
        .h(look.bar)
        .pl(start)
        .pr(END)
        .center_y()
        .window_drag()
        .children(steps.into_iter().flatten())
        .child(scope::tools(app, look, layer))
}

/// Beside the bar of the projects, the name of the one that is chosen, which opens what can be done with it. All of them
/// together open what can be done with the areas.
pub fn place(app: &App, look: &Look) -> Option<El> {
    let t = &look.theme.t;
    if rail::width(app) == 0.0 {
        return None;
    }
    let project = app.railed().and_then(|it| app.state.projects.get(&it));
    let title = project.map(|it| app.title_of(it)).or_else(|| app.areas.chosen.clone());
    let title = title.unwrap_or_else(|| look.texts.all_projects.to_owned());
    let name = text(title.clone()).key("name").font(font::UI_MEDIUM).color(t.sidebar_foreground);
    let around = |line: El| Some(row().key("brand").w_full().px(size::INSET).pb(2.0).child(line));
    let more = icon(&icons::CHEVRON_DOWN, 12.0).color(t.sidebar_muted).a11y_hidden();
    let line = row()
        .key("place")
        .h(SIDE)
        .min_w(0.0)
        .px(10.0)
        .gap(4.0)
        .center_y()
        .radius(size::SMALL_ROW_RADIUS)
        .child(name.truncate().shrink());
    let id = project.map(|it| it.id);
    let line = line
        .child(more)
        .role("button")
        .label(title)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .cursor(rune::Cursor::Pointer)
        .hover(t.row_hover)
        .on_press(move |app: &mut App, tx: &mut Tx| {
            let at = tx.press_point().map_or(PointerPress { x: 80.0, y: 40.0 }, |it| it.window());
            match id {
                Some(id) => app.list.project_menu = Some((id, at)),
                None => app.open_areas(None, at),
            }
        });
    around(line)
}

/// Hides the sidebar and brings it back. It stands at the same place either way.
pub fn toggle(app: &App, look: &Look, lights: f32) -> El {
    let glyph = if super::shown(app) { &icons::PANEL_LEFT_CLOSE } else { &icons::PANEL_LEFT };
    let button = Button::sign(glyph, look.texts.toggle_sidebar).kind(Kind::Ghost).sign_size(14.0);
    let waiting = if super::shown(app) { Vec::new() } else { waiting(app) };
    let badge = state::dot(app, &waiting, look).map(|it| count(waiting.len(), it.0, look));
    let said = (!waiting.is_empty()).then(|| (look.texts.threads_want_you)(waiting.len()));
    row()
        .key("toggle-place")
        .absolute(rail::width(app) + start(app, lights), (look.bar - SIDE) / 2.0)
        .child(button.build(look, App::toggle_sidebar).key("toggle"))
        .children(badge.zip(said).map(|(badge, said)| badge.role("status").label(said)))
}

/// The threads that need the user or have news for them, which nobody sees while the list is hidden.
fn waiting(app: &App) -> Vec<&Thread> {
    let all = overview::threads(app, Shelf::Active).into_iter();
    all.filter(|it| Some(it.id) != app.open && overview::wants(app, it) != Wants::Nothing).collect()
}

/// How many there are, at the corner of the button.
fn count(many: usize, color: Color, look: &Look) -> El {
    let said = if many > 9 { "9+".to_owned() } else { many.to_string() };
    let ink = look.theme.t.background.alpha(1.0);
    row()
        .key("count")
        .absolute(SIDE - 11.0, -2.0)
        .min_w(COUNT)
        .h(COUNT)
        .px(3.0)
        .center()
        .radius(COUNT / 2.0)
        .fill(color)
        .child(text(said).font(font::even(font::TINY_MEDIUM.lh(COUNT))).color(ink).a11y_hidden())
}
