//! Threads as the sidebar would show them.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_theme::{icons, size};
use rune::{Cursor, Drag, El, Key, KeyEvent, Phase, ScrollSpec, Tx, col, el, row};

use super::{Arranging, heading, sample};
use crate::app::App;
use crate::sidebar::facts::Facts;
use crate::sidebar::state::Slot;
use crate::sidebar::{self, parts, row as line};

const LEAST: f32 = 208.0;
const HIGH: f32 = 384.0;
/// What is around the samples in the dialog.
const AROUND: f32 = 2.0 * (24.0 + 16.0 + 1.0);
/// What the width is dragged by, and how much of it lies on the samples.
const EDGE: f32 = 24.0;
const INSIDE: f32 = 4.0;

pub fn preview(app: &App, look: &Look) -> El {
    let (t, texts, arranging) = (&look.theme.t, look.texts, &app.arranging);
    let several = arranging.several.unwrap_or(!app.others.all.is_empty());
    let choice = |key, said, wanted: bool| {
        let kind = if several == wanted { Kind::Secondary } else { Kind::GhostMuted };
        let button = Button::new(said).kind(kind).size(Size::Xs).on(several == wanted);
        button.build(look, move |app: &mut App| app.arranging.several = Some(wanted)).key(key)
    };
    let mix = Button::new(texts.row_mix).kind(Kind::GhostMuted).size(Size::Xs).glyph(&icons::SHUFFLE).build(
        look,
        |app: &mut App| {
            // Any other number is another mix.
            let seed = app.arranging.seed.unwrap_or(app.now as u32);
            app.arranging.seed = Some(seed.wrapping_mul(0x9e37_79b1).wrapping_add(1));
        },
    );
    let head = heading(texts.row_preview, look)
        .child(choice("one", texts.row_one_machine, false))
        .child(choice("several", texts.row_several_machines, true))
        .child(mix.key("mix"));
    let projects = sample::projects();
    let wide = arranging.wide.unwrap_or_else(|| sidebar::wide(app)).min(super::WIDTH - AROUND);
    let rows = sample::samples(arranging.seed).into_iter().enumerate().map(|(at, it)| {
        let chosen = arranging.chosen == Some(at);
        row_of(app, at, &it.facts(app, &projects, (several, chosen), texts), wide - 8.0, look)
    });
    let list = col().key("samples").w_full().px(4.0).py(4.0).children(rows);
    let list = row()
        .key("sidebar")
        .w(wide)
        .max_w_full()
        .radius(size::SMALL_ROW_RADIUS)
        .fill(t.sidebar)
        .child(list)
        .child(edge(wide, look));
    let place = col()
        .key("box")
        .w_full()
        .max_h(HIGH)
        .px(16.0)
        .py(12.0)
        .items_center()
        .radius(size::CONTROL_RADIUS)
        .fill(t.muted.alpha(t.muted.a * 0.6))
        .border(1.0, t.border.alpha(t.border.a * 0.6))
        .scroll(ScrollSpec::default())
        .child(list);
    col().key("preview").w_full().gap(8.0).child(head).child(place)
}

/// It looks as in the sidebar, but a press only chooses it.
fn row_of(app: &App, at: usize, facts: &Facts, wide: f32, look: &Look) -> El {
    let choose = move |app: &mut App| {
        let Arranging { chosen, .. } = &mut app.arranging;
        *chosen = if *chosen == Some(at) { None } else { Some(at) };
    };
    let settle = || line::aside(&icons::CHECK, look.texts.settle).sign_size(12.0).build(look, choose);
    let end = |it: Option<Slot>| line::swaps(it.map_or_else(el, |it| it.shown), Some(settle()));
    let face = parts::card(app, facts, wide, None, end, look)
        .key(format!("sample-{at}"))
        .w_full()
        .radius(size::SMALL_ROW_RADIUS)
        .cursor(Cursor::Pointer)
        .hover_group()
        .role("button")
        .label(facts.title.to_owned())
        .on_press(choose);
    col().w_full().py(2.0).child(line::lit(face, facts, facts.lit, true, look))
}

/// The samples stay in the middle, so they get wider by twice as much as the pointer goes.
fn edge(wide: f32, look: &Look) -> El {
    let t = &look.theme.t;
    let bar = el().key("bar").w(2.0).h_full().radius(1.0).fill(t.border).group_color(t.primary);
    let fit = |app: &mut App, wide: f32| {
        app.arranging.wide = Some(wide.round().clamp(LEAST, super::WIDTH - AROUND));
    };
    row()
        .key("edge")
        .absolute(wide - INSIDE, 0.0)
        .w(EDGE)
        .h_full()
        .py(8.0)
        .pl(INSIDE + 1.0)
        .cursor(Cursor::ResizeColumn)
        .hover_group()
        .role("separator")
        .label(look.texts.row_preview_width)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .child(bar)
        .on_drag(move |app: &mut App, drag: &mut Drag, _: &mut Tx| match drag.phase {
            Phase::Down => drag.data = wide,
            Phase::Move => fit(app, drag.data + drag.dx * 2.0),
            Phase::Up => {}
        })
        .on_double_press(|app: &mut App| app.arranging.wide = None)
        .on_key(move |app: &mut App, key: &KeyEvent, _: &mut Tx| {
            let by = match key.key {
                Key::Left => -16.0,
                Key::Right => 16.0,
                _ => return false,
            };
            fit(app, wide + by);
            true
        })
}
