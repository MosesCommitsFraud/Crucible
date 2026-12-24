//! What a text names, such as a file or a skill, as a quiet pill among the words. Only its sign tells the kind.

use rune::{Cursor, El, Icon, InlineBox, TextStyle, icon, row, text};

use crate::Look;

/// How much of the colour of the words is behind a name in a field.
pub const FILL: f32 = 0.05;
pub const RADIUS: f32 = 6.0;
/// A sent message has a ground of its own, so there it takes a little more.
const SENT: f32 = 0.07;
const SENT_OVER: f32 = 0.10;
const HIGH: f32 = 20.0;
const SIGN: f32 = 14.0;
const BEFORE: f32 = 5.0;
const AFTER: f32 = 6.0;
const GAP: f32 = 4.0;
/// Between the pill and the words around it.
const APART: f32 = 1.0;
/// Where the words stand in it, from its top.
const BASE: f32 = 14.75;

/// One in a sent message, and the room it takes in a line that is `widest`. `found` says that the user looks for it.
pub fn chip(
    look: &Look,
    sign: &'static Icon,
    name: &str,
    font: TextStyle,
    widest: f32,
    found: bool,
) -> (InlineBox, El) {
    let t = &look.theme.t;
    let around = BEFORE + SIGN + GAP + AFTER;
    let words = rune::text::measure(name, &[], font, None).0.ceil();
    let wide = (words + around).min((widest - 2.0 * APART).max(around));
    let name = text(name.to_owned()).font(font.lh(HIGH)).color(t.foreground).truncate().shrink();
    let fill = if found { look.theme.found.bg } else { t.foreground.alpha(SENT) };
    let face = row()
        .size(wide, HIGH)
        .pl(BEFORE)
        .pr(AFTER)
        .gap(GAP)
        .center_y()
        .radius(RADIUS)
        .fill(fill)
        .child(icon(sign, SIGN).color(t.muted_foreground).a11y_hidden())
        .child(name);
    (InlineBox::new(wide + 2.0 * APART, HIGH).baseline(BASE), face)
}

/// The same where a press leads somewhere.
pub fn leads(look: &Look, face: El) -> El {
    face.hover_fill(look.theme.t.foreground.alpha(SENT_OVER))
        .cursor(Cursor::Pointer)
        .role("link")
        .focusable(true)
        .focus_ring(1.0, 0.0, look.focus)
}
