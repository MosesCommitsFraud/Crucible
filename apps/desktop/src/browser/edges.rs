//! What a page of its own size is dragged larger or smaller by, at its edges and lower corners. After T3 Code, see
//! THIRD_PARTY_NOTICES.md.

use crucible_kit::{Look, Texts};
use rune::{Cursor, Drag, El, Icon, Key, KeyEvent, Phase, Tx, col, el, icon, row};

use super::size::Size;
use super::{Browsing, View};
use crate::app::App;

/// How much of the page's place they take beside and below the page.
pub(super) const RAIL: f32 = 10.0;
/// So far they can be taken beyond that.
const AROUND: f32 = 4.0;
/// How long the lines in the middle of an edge are.
const GRIP: f32 = 24.0;
/// So many points one press of an arrow is worth, and one with Shift.
const STEP: (f32, f32) = (10.0, 50.0);

/// Two short lines across the corner.
static CORNER: Icon = Icon {
    name: "page-corner",
    view: 20.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-linecap="round" d="M5.8 16.7 14.2 8.3M10.2 18.3 15.8 12.7"/>"#,
};
static CORNER_LEFT: Icon = Icon {
    name: "page-corner-left",
    view: 20.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-linecap="round" d="M14.2 16.7 5.8 8.3M9.8 18.3 4.2 12.7"/>"#,
};

/// Which way it leads to the side, and whether it leads down.
#[derive(Clone, Copy, PartialEq)]
struct Grip(i8, bool);

const GRIPS: [Grip; 5] = [Grip(-1, false), Grip(1, false), Grip(0, true), Grip(-1, true), Grip(1, true)];

impl Grip {
    fn key(self) -> &'static str {
        match self {
            Self(-1, false) => "edge-left",
            Self(_, false) => "edge-right",
            Self(0, true) => "edge-below",
            Self(-1, true) => "corner-left",
            Self(..) => "corner-right",
        }
    }

    fn name(self, texts: &Texts) -> &'static str {
        match self {
            Self(-1, false) => texts.browser_edge_left,
            Self(_, false) => texts.browser_edge_right,
            Self(0, true) => texts.browser_edge_below,
            Self(-1, true) => texts.browser_corner_left,
            Self(..) => texts.browser_corner_right,
        }
    }

    fn cursor(self) -> Cursor {
        match self {
            Self(_, false) => Cursor::ResizeEw,
            Self(0, true) => Cursor::ResizeNs,
            Self(-1, true) => Cursor::ResizeNesw,
            Self(..) => Cursor::ResizeNwse,
        }
    }

    /// How much more of the page this is in each direction, for a way of the pointer.
    fn grows(self, (dx, dy): (f32, f32)) -> (f32, f32) {
        (dx * f32::from(self.0), if self.1 { dy } else { 0.0 })
    }
}

/// How long a side is on the screen once its edge went `by` further out. It stands in the middle of its `room`, so
/// that both edges move, until it is larger than that.
fn stretched(long: f32, by: f32, room: f32) -> f32 {
    let edge = if long < room { (room + long) / 2.0 } else { long } + by;
    if edge <= room { edge * 2.0 - room } else { edge }
}

impl App {
    fn grow_page(&mut self, from: Size, by: (f32, f32)) {
        let size = from.grown(by, self.browser.keeps_shape);
        if self.browser.view.size != Some(size) {
            self.view_browser(View { size: Some(size), ..self.browser.view });
        }
    }

    fn drag_page(&mut self, grip: Grip, drag: &Drag) {
        match drag.phase {
            Phase::Down => {
                let fit = self.browser.shown_at() / self.browser.view.times();
                self.browser.dragged = self.browser.view.size.map(|it| (it, fit));
            }
            Phase::Move => {
                let Some((from, fit)) = self.browser.dragged else { return };
                let room = self.browser.room_of_page();
                let (wide, high) = (f32::from(from.width) * fit, f32::from(from.height) * fit);
                let (x, y) = grip.grows((drag.dx, drag.dy));
                // A side that this one does not move stays as it is.
                let wider = if grip.0 == 0 { 0.0 } else { stretched(wide, x, room.0) - wide };
                let higher = if grip.1 { stretched(high, y, room.1) - high } else { 0.0 };
                self.grow_page(from, (wider / fit, higher / fit));
            }
            Phase::Up => {
                if let Some((from, _)) = self.browser.dragged.take()
                    && drag.cancelled()
                {
                    self.view_browser(View { size: Some(from), ..self.browser.view });
                }
            }
        }
    }

    fn nudge_page(&mut self, grip: Grip, key: &KeyEvent) -> bool {
        let step = if key.mods.shift { STEP.1 } else { STEP.0 };
        let by = match key.key {
            Key::Left => (-step, 0.0),
            Key::Right => (step, 0.0),
            Key::Up => (0.0, -step),
            Key::Down => (0.0, step),
            _ => return false,
        };
        let by = grip.grows(by);
        let Some(size) = self.browser.view.size.filter(|_| by != (0.0, 0.0)) else { return false };
        self.grow_page(size, by);
        true
    }
}

pub(super) fn edges(browsing: &Browsing, look: &Look) -> Vec<El> {
    let Some(size) = browsing.view.size.filter(|_| browsing.floats.is_none()) else { return Vec::new() };
    let fit = browsing.shown_at() / browsing.view.times();
    let (left, top) = browsing.corner();
    let (wide, high) = (f32::from(size.width) * fit, f32::from(size.height) * fit);
    GRIPS.into_iter().map(|grip| edge(grip, (left, top, wide, high), look)).collect()
}

fn edge(grip: Grip, (left, top, wide, high): (f32, f32, f32, f32), look: &Look) -> El {
    let t = &look.theme.t;
    let deep = RAIL + 2.0 * AROUND;
    let (x, wide) = match grip.0 {
        -1 => (left - RAIL - AROUND, deep),
        0 => (left, wide),
        _ => (left + wide - AROUND, deep),
    };
    let (y, high) = if grip.1 { (top + high - AROUND, deep) } else { (top, high) };
    let ink = t.muted_foreground.alpha(t.muted_foreground.a * 0.55);
    let line = |at: usize| {
        let line = el().key(format!("line-{at}")).radius(1.0).fill(ink).a11y_hidden();
        if grip.1 { line.size(GRIP, 1.0) } else { line.size(1.0, GRIP) }
    };
    let sign = match grip {
        Grip(0, _) => col().key("grip").gap(1.0).children([line(0), line(1)]),
        Grip(_, false) => row().key("grip").gap(1.0).children([line(0), line(1)]),
        Grip(-1, _) => icon(&CORNER_LEFT, 20.0).color(ink).a11y_hidden(),
        Grip(..) => icon(&CORNER, 20.0).color(ink).a11y_hidden(),
    };
    el().key(grip.key())
        .absolute(x, y)
        .size(wide, high)
        .center()
        .hover_fill(t.foreground.alpha(0.04))
        .cursor(grip.cursor())
        .role("button")
        .label(look.texts.browser_edge_keys.replacen("{}", grip.name(look.texts), 1))
        .focusable(true)
        .on_drag(move |app: &mut App, drag: &mut Drag, _: &mut Tx| app.drag_page(grip, drag))
        .on_key(move |app: &mut App, key: &KeyEvent, _: &mut Tx| app.nudge_page(grip, key))
        .child(sign)
}

#[cfg(test)]
mod tests {
    use super::stretched;

    #[test]
    fn both_edges_move_until_the_room_is_full() {
        assert_eq!(stretched(200.0, 10.0, 400.0), 220.0);
        assert_eq!(stretched(200.0, 130.0, 400.0), 430.0);
        assert_eq!(stretched(400.0, 30.0, 400.0), 430.0);
        assert_eq!(stretched(400.0, -30.0, 400.0), 340.0);
    }
}
