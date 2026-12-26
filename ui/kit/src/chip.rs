//! What a text names, such as a file or a skill, as a pill among the words. Its colour tells the kind, and its sign
//! what exactly it is.

use rune::{Color, Cursor, El, Icon, InlineBox, TextStyle, icon, row, text};

use crate::Look;

/// How much of its own colour is behind a name.
pub const FILL: f32 = 0.10;
pub const RADIUS: f32 = 6.0;
const OVER: f32 = 0.18;
const HIGH: f32 = 20.0;
const SIGN: f32 = 14.0;
const BEFORE: f32 = 5.0;
const AFTER: f32 = 6.0;
const GAP: f32 = 4.0;
/// Between the pill and the words around it.
const APART: f32 = 1.0;
/// Where the words stand in it, from its top.
const BASE: f32 = 14.75;

/// What kind of thing is named. There are three, so that they can be told apart without being learned.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Refers {
    /// Files, folders and lines in them.
    File,
    /// Threads and parts of answers.
    Talk,
    /// Skills, models, computers and keys.
    Tool,
}

impl Refers {
    pub fn ink(self, look: &Look) -> Color {
        let t = &look.theme.t;
        match self {
            Self::File => t.mention,
            Self::Talk => t.talk,
            Self::Tool => t.skill,
        }
    }
}

/// One in a sent message, and the room it takes in a line that is `widest`. `found` says that the user looks for it.
pub fn chip(
    look: &Look,
    (refers, sign): (Refers, &'static Icon),
    name: &str,
    font: TextStyle,
    widest: f32,
    found: bool,
) -> (InlineBox, El) {
    let ink = refers.ink(look);
    let around = BEFORE + SIGN + GAP + AFTER;
    let words = rune::text::measure(name, &[], font, None).0.ceil();
    let wide = (words + around).min((widest - 2.0 * APART).max(around));
    let name = text(name.to_owned()).font(font.lh(HIGH)).color(ink).truncate().shrink();
    let fill = if found { look.theme.found.bg } else { ink.alpha(FILL) };
    let face = row()
        .size(wide, HIGH)
        .pl(BEFORE)
        .pr(AFTER)
        .gap(GAP)
        .center_y()
        .radius(RADIUS)
        .fill(fill)
        .child(icon(sign, SIGN).color(ink).a11y_hidden())
        .child(name);
    (InlineBox::new(wide + 2.0 * APART, HIGH).baseline(BASE), face)
}

/// The same where a press leads somewhere. For the keyboard and a screen reader the words behind it are the link.
pub fn leads(look: &Look, refers: Refers, face: El) -> El {
    face.hover_fill(refers.ink(look).alpha(OVER)).cursor(Cursor::Pointer)
}
