//! Whether rows are only as high as what they show, or all of them the same.

use crucible_kit::Look;
use crucible_theme::{font, size};
use rune::{Cursor, El, col, el, row, text};

use crate::app::App;

/// The lines that the threads of a sketch have: all of them, only a title, and no last one.
const SKETCH: [[bool; 3]; 3] = [[true, true, true], [false, true, false], [true, true, false]];
/// How much of the width each of the lines takes.
const LINES: [f32; 3] = [0.6, 1.0, 0.8];
const SKETCH_WIDE: f32 = 96.0;

pub fn choice(app: &App, look: &Look) -> El {
    let (texts, level) = (look.texts, app.list.layout.level);
    let label = text(texts.row_height).key("label").font(font::SMALL).color(look.theme.t.muted_foreground);
    let cards = [("fits", false, texts.row_fits), ("level", true, texts.row_level)]
        .map(|(key, same, said)| card(same, same == level, said, look).key(key));
    let cards =
        row().key("choices").w_full().gap(12.0).role("radiogroup").label(texts.row_height).children(cards);
    col().key("height").w_full().gap(8.0).child(label).child(cards)
}

fn card(same: bool, chosen: bool, said: &'static str, look: &Look) -> El {
    let t = &look.theme.t;
    let ring = if chosen { t.primary } else { t.input };
    let dot = chosen.then(|| el().key("dot").size(8.0, 8.0).radius(4.0).fill(t.primary_foreground));
    let knob = row().key("knob").size(16.0, 16.0).center().radius(8.0).border(1.0, ring).children(dot);
    let knob = if chosen { knob.fill(t.primary) } else { knob };
    let face = row()
        .w(0.0)
        .grow(1.0)
        .px(10.0)
        .py(10.0)
        .gap(12.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .cursor(Cursor::Pointer)
        .role("radio")
        .label(said)
        .checked(chosen)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .on_press(move |app: &mut App| app.list.layout.level = same)
        .child(sketch(same, look))
        .child(knob)
        .child(text(said).font(font::UI).color(t.foreground));
    if chosen {
        return face.fill(t.accent.alpha(t.accent.a * 0.4)).border(1.0, look.focus.alpha(look.focus.a * 0.6));
    }
    face.border(1.0, t.border)
}

/// Three rows: those without all lines are lower, or keep room for them.
fn sketch(same: bool, look: &Look) -> El {
    let t = &look.theme.t;
    let room = SKETCH_WIDE - 2.0 * (6.0 + 8.0);
    let rows = SKETCH.map(|has| {
        let lines = has.into_iter().zip(LINES).enumerate().filter(|(_, (has, _))| *has || same);
        let lines = lines.map(|(at, (has, wide))| {
            let line = el().h(4.0).w(room * wide).radius(2.0);
            match (has, at) {
                (false, _) => line,
                (true, 1) => line.fill(t.foreground.alpha(t.foreground.a * 0.7)),
                (true, _) => line.fill(t.muted_foreground.alpha(t.muted_foreground.a * 0.5)),
            }
        });
        let face = col().w_full().px(8.0).py(6.0).gap(4.0).radius(size::SMALL_RADIUS).fill(t.background);
        face.border(1.0, t.border.alpha(t.border.a * 0.7)).children(lines)
    });
    col()
        .key("sketch")
        .w(SKETCH_WIDE)
        .px(6.0)
        .py(6.0)
        .gap(4.0)
        .radius(size::SMALL_ROW_RADIUS)
        .fill(t.muted)
        .border(1.0, t.border)
        .a11y_hidden()
        .children(rows)
}
