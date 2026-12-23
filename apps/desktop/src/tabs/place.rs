//! Where the panel stands: beside the chat, over it, or in its place.

use crucible_diff::review;
use crucible_kit::Look;
use rune::{Cursor, Drag, El, Phase, Tx, col, el};
use rune_kit::headless::Dialog;

use super::{Tab, page, strip};
use crate::app::App;
use crate::terminals::{self, Spot};
use crate::{
    aside, browser, context, files, header, issue_list, issue_page, links, pull_list, pull_page, sidebar,
};

const WIDE: f32 = 540.0;
/// Neither the chat nor the panel gets narrower.
const LEAST: f32 = 360.0;
/// How much of the window it gets at most.
const PART: f32 = 0.7;
/// In a window up to this wide it lies over the chat, and up to `SMALL` it takes most of it.
const NARROW: f32 = 980.0;
const SMALL: f32 = 760.0;
/// At its left edge, to make it wider.
const EDGE: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Nowhere,
    /// This wide.
    Beside(f32),
    Over(f32),
    Alone,
}

/// `window` is how wide the window is, and `room` what the sidebar leaves of it.
pub fn place(app: &App, window: f32, room: f32) -> Place {
    let left = beside_rail(app, window);
    if !app.beside() {
        Place::Nowhere
    } else if app.panel.maximized {
        Place::Alone
    } else if left <= SMALL {
        Place::Over((left * 0.88).min(384.0))
    } else if left <= NARROW {
        Place::Over((left * 0.42).clamp(320.0, 448.0))
    } else {
        Place::Beside(app.panel_wide().unwrap_or(WIDE).clamp(LEAST, widest(window, room)))
    }
}

/// What the bar of the projects leaves of the window. It is always there, so only this counts.
fn beside_rail(app: &App, window: f32) -> f32 {
    window - (sidebar::taken(app) - sidebar::width(app))
}

impl App {
    /// Whether the panel lies over the chat, as there is no room for both.
    pub(super) fn panel_covers(&self) -> bool {
        beside_rail(self, self.wide.get()) <= NARROW
    }

    /// How wide the user made it, here or in every thread.
    pub fn panel_wide(&self) -> Option<f32> {
        if self.settings.same_panel { self.panels_wide } else { self.panel.wide }
    }

    fn widen_panel(&mut self, wide: Option<f32>) {
        *if self.settings.same_panel { &mut self.panels_wide } else { &mut self.panel.wide } = wide;
    }

    pub fn panel_width(&self) -> f32 {
        let room = self.wide.get() - sidebar::taken(self);
        match place(self, self.wide.get(), room) {
            Place::Nowhere | Place::Alone => room,
            Place::Beside(wide) | Place::Over(wide) => wide,
        }
    }
}

fn widest(window: f32, room: f32) -> f32 {
    (window * PART).floor().min(room.floor() - LEAST).max(LEAST)
}

/// How much of `room` the chat keeps.
pub fn width(place: Place, room: f32) -> f32 {
    match place {
        Place::Beside(wide) => room - wide,
        _ => room,
    }
}

/// The tabs, and below them what the shown one holds. `lights` and `buttons` is what the window's own buttons take.
fn content(app: &App, look: &Look, lights: f32, buttons: f32, end: Option<El>, layer: &mut Vec<El>) -> El {
    let shown = match app.panel.shown {
        Tab::New => page::page(app, look, layer),
        Tab::Changes => {
            let access =
                if app.beyond.looks() { crate::beyond::changes::REVIEW } else { crate::view::REVIEW };
            let changes = review(app, look, access, layer).grow(1.0).shrink().min_h(0.0);
            col().w_full().grow(1.0).min_h(0.0).child(changes)
        }
        Tab::Files | Tab::File(_) => files::files(app, look, layer),
        Tab::Context => context::context(app, look),
        Tab::Browser | Tab::Page(_) => browser::browser(app, look, layer),
        Tab::Terminal(_) => terminals::panes(app, look, Spot::Beside),
        Tab::Thread(_) => aside::pane(app, look),
        Tab::Helper(item) => crate::helper::pane(app, item, look),
        Tab::Subagents => crate::subagents::pane(app, look),
        Tab::Pulls => pull_list::beside(app, look, app.panel_width() - 1.0, layer),
        Tab::Issues => issue_list::beside(app, look, app.panel_width() - 1.0, layer),
        Tab::Links => links::panel(app, look, app.panel_width() - 1.0),
        Tab::Pull(..) => {
            let size = [app.panel_width() - 1.0, app.tall.get() - look.bar];
            pull_page::page(app, look, size, layer)
        }
        Tab::Issue(..) => issue_page::page(app, look, app.panel_width() - 1.0, layer),
    };
    let tabs = strip::strip(app, look, lights, buttons, end, layer);
    col().key("beside").w_full().h_full().min_w(0.0).child(tabs).child(shown)
}

/// The panel beside the chat or in its place. `room` is as for [`place`].
pub fn body(
    app: &App,
    look: &Look,
    place: Place,
    (window, room): (f32, f32),
    (lights, buttons): (f32, f32),
    layer: &mut Vec<El>,
) -> Option<El> {
    let t = &look.theme.t;
    let panel = |lights, layer: &mut Vec<El>| {
        let content = content(app, look, lights, buttons, None, layer);
        let named = col().key("panel").h_full().role("region").label(look.texts.workspace_panel);
        look.theme.beside.under(named).child(content)
    };
    match place {
        Place::Nowhere | Place::Over(_) => None,
        Place::Alone => Some(panel(lights, layer).w_full()),
        Place::Beside(wide) => {
            let line = el().key("line").absolute(0.0, 0.0).w(1.0).h_full().fill(t.border);
            let edge = edge(look, wide, widest(window, room));
            Some(panel(0.0, layer).w(wide).pl(1.0).child(line).child(edge))
        }
    }
}

fn edge(look: &Look, wide: f32, widest: f32) -> El {
    let t = &look.theme.t;
    let drag = move |app: &mut App, drag: &mut Drag, _: &mut Tx| match drag.phase {
        Phase::Down => drag.data = wide,
        Phase::Move => app.widen_panel(Some((drag.data - drag.dx).clamp(LEAST, widest))),
        Phase::Up => {}
    };
    el().key("edge")
        .absolute(0.0, 0.0)
        .w(EDGE)
        .h_full()
        .hover_group()
        .cursor(Cursor::ResizeColumn)
        .role("separator")
        .label(look.texts.resize)
        .child(
            el().key("lit").w(1.0).h_full().fill(t.primary.alpha(t.primary.a * 0.6)).group_opacity(0.0, 1.0),
        )
        .on_drag(drag)
        .on_double_press(|app: &mut App| app.widen_panel(None))
}

/// The panel over a window with no room for both. `bar` is how high the window's own buttons reach, if it has any.
pub fn sheet(app: &App, look: &Look, place: Place, bar: f32, layer: &mut Vec<El>) {
    let Place::Over(wide) = place else { return };
    let t = &look.theme.t;
    let mut above = Vec::new();
    let details = header::details(app, look, &mut above);
    let content = content(app, look, 0.0, 0.0, Some(details), &mut above);
    let line = el().key("line").absolute(0.0, 0.0).w(1.0).h_full().fill(t.border);
    let surface = col().w(wide).h_full().pl(1.0).fill(t.popover).child(content).child(line);
    Dialog::new("panel-sheet")
        .open(true)
        .content_key("panel")
        .label(look.texts.workspace_panel)
        .on_close(App::close_beside)
        .on_key(|app: &mut App, key, tx: &mut Tx| app.shortcut_key(key, tx) || app.surface_letter(key, tx))
        // The chat beside it stays as it is.
        .scrim(el())
        .layer_box(col().pt(bar).items_end())
        .content(surface)
        .build(layer);
    layer.append(&mut above);
}

#[cfg(test)]
mod tests {
    use super::widest;

    #[test]
    fn the_chat_keeps_its_room() {
        assert_eq!(widest(1280.0, 1023.4), 663.0);
        assert_eq!(widest(1280.0, 1280.0), 896.0, "no more than its part of the window");
        assert_eq!(widest(1000.0, 700.0), 360.0, "the panel keeps its own as well");
    }
}
