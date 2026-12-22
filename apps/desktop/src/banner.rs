//! What is to know before the next message, on a card that reaches out from behind the field it is written in.

use crucible_kit::Look;
use crucible_theme::{font, icons, size};
use rune::{Color, El, Icon, col, icon, row, text};

use crate::app::App;
use crate::{bringing_back, clear, drifted, handing, held, limited, reply, rewind, stash, used_up};

/// How far the card stands in from the sides of the field.
const INSET: f32 = 22.0;
/// How much of it lies behind the field, whose upper corners are round.
const BEHIND: f32 = size::MESSAGE_RADIUS + 1.0;

/// The field with what stands above it. `asks` comes last, right at the field.
pub fn above(app: &App, look: &Look, asks: Option<El>, field: El) -> El {
    let t = &look.theme.t;
    let missing = crate::hero::missing(app, look);
    let notes = [
        missing,
        limited::bar(app, look).or_else(|| used_up::bar(app, look)),
        rewind::bar(app, look),
        handing::bar(app, look),
        clear::bar(app, look),
        bringing_back::bar(app, look),
        reply::bar(app, look),
        held::bar(app, look),
        drifted::bar(app, look),
        asks,
    ];
    let mut notes = notes.into_iter().flatten().peekable();
    let stash = stash::badge(app, look).map(|it| {
        col()
            .key("stash-place")
            .px(4.0)
            .pt(5.0)
            .pb(5.0 + BEHIND)
            .radius(size::MESSAGE_RADIUS)
            .fill(look.theme.composer)
            .border(1.0, t.composer_edge)
            .child(it)
    });
    if notes.peek().is_none() && stash.is_none() {
        return field;
    }
    let any = notes.peek().is_some();
    let notes = notes.enumerate().map(|(at, it)| {
        let edge = if at == 0 { 0.0 } else { 1.0 };
        col()
            .key(format!("note-{at}"))
            .w_full()
            .padding(4.0)
            .border_sides([edge, 0.0, 0.0, 0.0], t.composer_edge)
            .child(it)
    });
    let card = col()
        .key("notes")
        .w(0.0)
        .grow(1.0)
        .pb(BEHIND)
        .radius(size::MESSAGE_RADIUS)
        .fill(look.theme.composer)
        .border(1.0, t.composer_edge)
        .children(notes);
    let place = row().key("notes-place").w_full().px(INSET).mb(-BEHIND).gap(4.0).items_end().justify_end();
    let card = place.children(any.then_some(card)).children(stash);
    col().key("field-place").w_full().child(card).child(field)
}

/// One line on that card: a sign, what is said and what can be done about it.
pub fn note(look: &Look, sign: (&'static Icon, Color), said: String, acts: Vec<El>) -> El {
    let said = text(said).key("said").font(font::SMALL_MEDIUM).color(look.theme.t.foreground).wrap();
    line(sign, vec![said.w(0.0).grow(1.0)], acts)
}

/// The same with something about it behind what is said. What can be done goes below both where there is no room.
pub fn told(look: &Look, sign: (&'static Icon, Color), said: String, detail: String, acts: Vec<El>) -> El {
    /// Less of the detail than this says nothing.
    const LEAST: f32 = 120.0;
    let t = &look.theme.t;
    let need = rune::text::measure(&said, &[], font::SMALL_MEDIUM, None).0.ceil();
    let said = text(said).key("said").font(font::SMALL_MEDIUM).color(t.foreground).truncate().shrink();
    let detail = text(detail).key("detail").font(font::SMALL).color(t.muted_foreground).truncate();
    let words = row()
        .key("words")
        .min_w(need + LEAST)
        .w(0.0)
        .grow(1.0)
        .gap(8.0)
        .child(said)
        .child(detail.w(0.0).grow(1.0));
    let acts = row().key("acts").gap(12.0).px(4.0).center_y().flex_wrap().children(acts);
    line(
        sign,
        vec![row().key("both").w(0.0).grow(1.0).gap(4.0).center_y().flex_wrap().child(words).child(acts)],
        vec![],
    )
}

pub fn line((glyph, ink): (&'static Icon, Color), said: Vec<El>, acts: Vec<El>) -> El {
    row()
        .w_full()
        .min_h(size::TARGET)
        .py(1.0)
        .gap(4.0)
        .center_y()
        .child(
            row()
                .key("sign")
                .size(size::TARGET, size::TARGET)
                .center()
                .child(icon(glyph, 12.0).color(ink).a11y_hidden()),
        )
        .children(said)
        .children(acts)
}

/// What only informs.
pub fn plain(look: &Look, glyph: &'static Icon) -> (&'static Icon, Color) {
    (glyph, look.theme.t.muted_foreground)
}

pub fn warning(look: &Look) -> (&'static Icon, Color) {
    (&icons::TRIANGLE_ALERT, look.theme.t.warning_foreground)
}
