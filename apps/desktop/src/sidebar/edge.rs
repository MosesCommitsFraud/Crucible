//! The edge of the list. Dragged it makes the list wider or narrower, and far enough it closes and opens it.

use crucible_kit::Look;
use crucible_theme::size;
use rune::{Cursor, Drag, El, Phase, Tx, el};

use super::rail;
use crate::app::App;

const LEAST: f32 = 208.0;
/// What the rest of the window keeps.
const REST: f32 = 640.0;
/// Dragged to less than this the list closes,
const CLOSES: f32 = LEAST / 4.0;
/// and a closed one opens from here on.
const OPENS: f32 = 48.0;
/// Around the edge.
const HIT: f32 = 16.0;

#[derive(Default)]
pub struct Edge {
    /// Unless it is as wide as at first.
    pub wide: Option<f32>,
    /// How wide the pointer wants it while it drags the edge.
    dragged: Option<f32>,
}

impl App {
    /// Hides the list or shows it, which closes the settings where they had taken its room.
    pub fn toggle_sidebar(&mut self) {
        if crate::settings::takes_all(self) {
            self.close_settings();
            self.sidebar = true;
        } else {
            self.sidebar = !self.sidebar;
        }
    }
}

/// Whether the list is there. While its edge is dragged, that is what letting go would leave.
pub fn shown(app: &App) -> bool {
    if crate::start::shown(app) || crate::settings::takes_all(app) {
        return false;
    }
    match app.list.edge.dragged {
        Some(wide) => wide >= if app.sidebar { CLOSES } else { OPENS },
        None => app.sidebar,
    }
}

/// How much of the window it takes.
pub fn width(app: &App) -> f32 {
    if shown(app) { wide(app) } else { 0.0 }
}

/// What the bar of the projects takes with it.
pub fn taken(app: &App) -> f32 {
    rail::width(app) + width(app)
}

/// How much it takes while it is there.
pub fn wide(app: &App) -> f32 {
    let edge = &app.list.edge;
    let most = (app.wide.get().floor() - rail::width(app) - REST).max(LEAST);
    edge.dragged.or(edge.wide).unwrap_or(size::SIDEBAR).clamp(LEAST, most)
}

fn drag(app: &mut App, drag: &mut Drag, _: &mut Tx) {
    match drag.phase {
        Phase::Down => drag.data = width(app),
        Phase::Move => app.list.edge.dragged = Some(drag.data + drag.dx),
        Phase::Up => {
            let (shown, wide) = (shown(app), wide(app));
            let moved = app.list.edge.dragged.take().is_some();
            if moved && !drag.cancelled() {
                app.sidebar = shown;
                if shown || drag.data > 0.0 {
                    app.list.edge.wide = Some(wide);
                }
            }
        }
    }
}

/// What the edge is dragged by, or what brings the list back while there is none. It lies above what stands at the
/// edge, and `high` is how high the window is.
pub fn edge(app: &App, look: &Look, high: f32) -> El {
    let t = &look.theme.t;
    let line = |wide: f32| el().key("line").h_full().w(wide).fill(t.sidebar_border).group_opacity(0.0, 1.0);
    // The one that is dragged stays until it is let go.
    if app.sidebar {
        let at = taken(app) - HIT / 2.0;
        return el()
            .key("edge-of-list")
            .absolute(at, 0.0)
            .size(HIT, high)
            .pl(HIT / 2.0)
            .hover_group()
            .cursor(Cursor::ResizeColumn)
            .role("separator")
            .label(look.texts.resize_sidebar)
            .child(line(2.0))
            .on_drag(drag)
            .on_double_press(|app: &mut App| app.list.edge = Edge::default());
    }
    let tall = 64.0;
    el().key("bring-back")
        .absolute(rail::width(app) + 8.0, (high - tall) / 2.0)
        .size(size::TARGET, tall)
        .hover_group()
        .cursor(Cursor::ResizeColumn)
        .role("button")
        .label(look.texts.show_sidebar)
        .child(line(8.0).radius(size::SMALL_ROW_RADIUS))
        .on_drag(|app: &mut App, it: &mut Drag, tx: &mut Tx| {
            let still = it.phase == Phase::Up && app.list.edge.dragged.is_none() && !it.cancelled();
            drag(app, it, tx);
            app.sidebar |= still;
        })
}
