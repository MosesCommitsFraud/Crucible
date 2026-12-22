//! Rows that few need, behind a word that opens them.

use std::f32::consts::FRAC_PI_2;

use crucible_kit::Look;
use crucible_theme::{font, icons};
use rune::{Cursor, El, col, el, icon, row, text};

use crate::app::App;

/// Which of them are open.
#[derive(Clone, Copy, Default)]
pub struct Folds {
    pub fonts: bool,
    pub composer: bool,
    pub writing: bool,
    pub commits: bool,
}

/// The last row of a group. `place` says where it is kept whether it is open.
pub fn fold(app: &App, look: &Look, rows: Vec<El>, place: fn(&mut Folds) -> &mut bool) -> El {
    let open = *place(&mut { app.folds });
    let t = &look.theme.t;
    let line = |at: usize| {
        el().key(format!("line-{at}")).w_full().h(1.0).fill(t.border.alpha(t.border.a * 0.5)).a11y_hidden()
    };
    let arrow = icon(&icons::CHEVRON_RIGHT, 14.0).key("arrow").color(t.muted_foreground);
    let arrow = if open { arrow.rotate(FRAC_PI_2) } else { arrow };
    let words = text(look.texts.advanced)
        .key("words")
        .font(font::SMALL_MEDIUM)
        .color(t.muted_foreground)
        .group_color(t.foreground);
    let head = row()
        .key("head")
        .w_full()
        .h(40.0)
        .px(16.0)
        .gap(6.0)
        .center_y()
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(look.texts.advanced)
        .expanded(open)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .child(arrow.a11y_hidden())
        .child(words)
        .on_press(move |app: &mut App| {
            let open = place(&mut app.folds);
            *open = !*open;
        });
    let rows = open.then_some(rows).into_iter().flatten().enumerate();
    let rows = rows.flat_map(|(at, it)| [line(at), it]);
    col().key("more").w_full().child(head).children(rows)
}
