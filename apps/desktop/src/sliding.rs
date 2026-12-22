//! How the sidebar, the panel beside the chat and the terminals below it open and close: at once, or as fast as the
//! user wants it.

use crucible_kit::Look;
use rune::{Cursor, Edge, El, Spring, SpringPair, Transition, col, el, row};

use crate::app::App;

/// The most of it, in milliseconds.
pub const LONGEST: u16 = 400;

/// What the window was last drawn with. Only what opens or closes moves, and nothing does while the user drags an
/// edge, resizes the window or goes elsewhere.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drawn {
    pub open: [bool; 3],
    pub sizes: [f32; 5],
    pub thread: Option<crucible_proto::ThreadId>,
    /// Whether what it was last drawn with was on its way.
    pub moves: bool,
}

/// How things open in the window that is drawn now.
#[derive(Clone, Copy)]
pub struct Slide {
    /// The one for now, and the one for what leaves later. Without them, what is closed is not there at all.
    springs: Option<SpringPair>,
}

impl App {
    /// Compares with what was there before. `now` is what is there.
    pub fn slide(&self, now: Drawn) -> Slide {
        let before = self.slid.get();
        let elsewhere = before.thread != now.thread || before.sizes != now.sizes;
        let moves = !elsewhere && (before.moves || before.open != now.open);
        self.slid.set(Drawn { moves, ..now });
        // What leaves does so as was said when it was last drawn.
        let springs = |slow| SpringPair::new(if moves { slow } else { Spring::NONE }, slow);
        Slide { springs: spring(self.settings.slides).map(springs) }
    }
}

impl Slide {
    /// Something at a side of the window that is `wide` while it is there.
    pub fn beside(self, key: &'static str, from: Edge, wide: f32, inside: Option<El>) -> Option<El> {
        let Some(springs) = self.springs else { return inside };
        let wide = if inside.is_some() { wide } else { 0.0 };
        let inside = inside.map(|it| comes(it, from, springs));
        Some(row().key(key).h_full().clip_x().animated_width(wide, springs.enter).children(inside))
    }

    /// Something below that is `high` while it is there.
    pub fn below(self, key: &'static str, high: f32, inside: Option<El>) -> Option<El> {
        let Some(springs) = self.springs else { return inside };
        let high = if inside.is_some() { high } else { 0.0 };
        let inside = inside.map(|it| comes(it, Edge::Bottom, springs));
        Some(col().key(key).w_full().clip_y().animated_height(high, springs.enter).children(inside))
    }

    /// What makes room for the others.
    pub fn beside_it(self, it: El, wide: f32) -> El {
        match self.springs {
            Some(springs) => it.animated_width(wide, springs.enter),
            None => it,
        }
    }
}

/// What opens at the start of the window comes from beyond it. At the other sides, making room shows it already.
fn comes(it: El, from: Edge, springs: SpringPair) -> El {
    let way = if from == Edge::Leading { Transition::move_edge(from) } else { Transition::identity() };
    it.transition(way.fade_last(0.01).springs(springs))
}

/// As long as the user wants it to take, unless that is no time at all.
fn spring(long: u16) -> Option<Spring> {
    (long > 0).then(|| Spring::new(f32::from(long.min(LONGEST)) / 1000.0, 0.0))
}

/// A small window whose sides open and close, to see how fast that is.
pub fn sample(app: &App, look: &Look) -> El {
    let t = &look.theme.t;
    let open = !app.sample_shut;
    let spring = spring(app.settings.slides).unwrap_or(Spring::NONE);
    let part = |whole: f32| if open { whole } else { 0.0 };
    let side =
        |key: &'static str, wide: f32| el().key(key).h_full().radius(6.0).animated_width(part(wide), spring);
    let soft = |share: f32| t.muted_foreground.alpha(t.muted_foreground.a * share);
    let line = |key: &'static str, wide: f32, high: f32, share: f32| {
        let part = |share: f32| el().h(high).grow(share).flex_basis(0.0);
        let line = part(wide).key("line").radius(high / 2.0).fill(soft(share));
        row().key(key).w_full().child(line).child(part(100.0 - wide).key("rest"))
    };
    let words = col()
        .key("words")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .pt(4.0)
        .gap(4.0)
        .child(line("first", 100.0, 2.0, 0.25))
        .child(line("second", 80.0, 2.0, 0.20))
        .child(line("third", 60.0, 2.0, 0.15));
    let below = col()
        .key("below")
        .w_full()
        .clip_y()
        .px(8.0)
        .justify_center()
        .fill(t.foreground.alpha(0.05))
        .animated_height(part(8.0), spring)
        .child(line("line", 66.0, 1.0, 0.25));
    let middle = col().key("middle").grow(1.0).min_w(0.0).h_full().px(4.0).child(words).child(below);
    row()
        .key("sample")
        .size(112.0, 40.0)
        .mr(4.0)
        .padding(4.0)
        .radius(8.0)
        .border(1.0, t.border)
        .fill(t.background)
        .shadow(1.0, 2.0, rune::Color::BLACK.alpha(0.05))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(look.texts.slides_again)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .child(side("start", 16.0).fill(t.sidebar))
        .child(middle)
        .child(side("end", 20.0).fill(t.muted))
        .on_press(|app: &mut App| app.sample_shut = !app.sample_shut)
}
