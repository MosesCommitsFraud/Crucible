//! Where an agent points in the page, drawn like a pointer of its own. After DevBench, see THIRD_PARTY_NOTICES.md.

use std::time::{Duration, Instant};

use crucible_kit::Look;
use crucible_proto::BrowserPointer;
use crucible_theme::icons;
use rune::{El, Icon, LoopSpec, Spring, el, icon};

use super::{Browsing, lock};

/// So long it is seen clearly after the agent moved it.
pub(super) const CLEAR: Duration = Duration::from_millis(700);
/// So long after it did something it counts as still using the page.
pub(super) const AT_WORK: Duration = Duration::from_secs(10);
const HIGH: f32 = 20.0;

/// The inside of the pointer, so that it is seen on any page.
static INSIDE: Icon = Icon {
    name: "agent-pointer",
    view: 24.0,
    body: r#"<path fill="currentColor" d="M4.037 4.688a.495.495 0 0 1 .651-.651l16 6.5a.5.5 0 0 1-.063.947l-6.124 1.58a2 2 0 0 0-1.438 1.435l-1.579 6.126a.5.5 0 0 1-.947.063z"/>"#,
};

/// The newest place, and how many there were before it.
#[derive(Clone, Copy)]
pub struct Agent {
    pub at: BrowserPointer,
    pub since: Instant,
    pub count: u64,
}

pub(super) fn pointer(browsing: &Browsing, look: &Look) -> Option<El> {
    let Agent { at, since, count } = lock(&browsing.live).agent?;
    let t = &look.theme.t;
    let (times, (left, above)) = (browsing.shown_at(), browsing.corner());
    let clear = since.elapsed() < CLEAR;
    let faint = if browsing.controlled { 0.18 } else { 0.35 };
    // Once, over a time that ends long after nobody looks at it.
    let ping = (at.click && clear).then(|| {
        el().key(format!("ping-{count}"))
            .absolute(2.0, 2.0)
            .size(16.0, 16.0)
            .radius(8.0)
            .fill(t.primary.alpha(0.25))
            .looping(LoopSpec::scale(1.0, 0.0, 1.0, 2.0))
    });
    let drawn = |glyph, ink| el().absolute(-2.0, -2.0).child(icon(glyph, HIGH).color(ink));
    Some(
        el().key("agent-pointer")
            .absolute(left + at.x * times, above + at.y * times)
            .size(HIGH, HIGH)
            .motion(Spring::new(0.15, 0.0))
            .opacity(if clear { 1.0 } else { faint })
            .inert()
            .a11y_hidden()
            .children(ping)
            .child(drawn(&INSIDE, t.background))
            .child(drawn(&icons::MOUSE_POINTER_2, t.primary)),
    )
}
