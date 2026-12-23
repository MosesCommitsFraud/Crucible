//! How large the page is drawn, said for a moment after it changed. After T3 Code, see THIRD_PARTY_NOTICES.md.

use std::time::Duration;

use crucible_kit::Look;
use crucible_proto::Time;
use crucible_theme::font;
use rune::{Color, Curve, Easing, El, Shadow, Transition, Tx, col, row, text};

use super::View;
use crate::app::App;

/// So long it is seen.
const SEEN: Time = 1500;

impl App {
    /// Larger or smaller, or as large as it is by itself.
    pub fn zoom_page(&mut self, larger: Option<bool>) {
        let view = self.browser.view;
        let next = match larger {
            Some(larger) => view.zoomed(larger),
            None => View { zoom: 100, ..view },
        };
        if next != view {
            self.browser.zoomed = Some((self.clock)());
        }
        self.view_browser(next);
    }

    /// Whether it is no longer said.
    pub fn keep_zoom(&mut self, tx: &mut Tx) -> bool {
        let Some(since) = self.browser.zoomed else { return false };
        let rest = (since + SEEN).saturating_sub((self.clock)());
        if rest > 0 {
            tx.wake_after(Duration::from_millis(rest));
        } else {
            self.browser.zoomed = None;
        }
        rest == 0
    }
}

#[cfg(test)]
impl super::Browsing {
    pub fn zoomed(&self) -> Option<Time> {
        self.zoomed
    }
}

/// In the corner of the page.
pub(super) fn said(app: &App, look: &Look) -> Option<El> {
    app.browser.zoomed?;
    let t = &look.theme.t;
    let soft = Curve::tween(0.2, Easing::cubic(0.0, 0.0, 0.2, 1.0));
    let there = Transition::offset(0.0, -4.0).combined(Transition::opacity());
    let shade =
        Shadow { y: 4.0, blur: 6.0, spread: -1.0, color: Color::BLACK.alpha(0.1), ..Shadow::default() };
    let sign = row()
        .key("zoom")
        .role("status")
        .px(10.0)
        .py(4.0)
        .radius(12.0)
        .fill(t.popover.alpha(0.95 * t.popover.a))
        .border(1.0, t.border.alpha(0.7 * t.border.a))
        .box_shadow(shade)
        .transition(there)
        .transition_motion(soft, soft)
        .child(text(format!("{}%", app.browser.view.zoom)).font(font::SMALL_MEDIUM).color(t.foreground));
    let place = col().key("zoom-place").absolute(0.0, 12.0).w_full().pr(12.0).items_end().inert();
    Some(place.child(sign))
}
