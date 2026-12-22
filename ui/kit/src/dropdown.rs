//! The list below a field that one of several things is chosen with.

use crucible_theme::{font, size};
use rune::{Color, El, ScrollSpec, Transition, col, row, text};
use rune_kit::headless::{Select, SelectOptionState};

use crate::Look;

const LINE: f32 = 28.0;
/// About eleven lines, and the half of one shows that there are more.
const HIGH: f32 = 11.5 * LINE + 2.0 * PAD;
/// With the edge around it.
const PAD: f32 = 5.0;
const WIDEST: f32 = 368.0;

/// Shows `field`, which is `wide`, and below it the list while that is open.
pub fn dropdown(look: &Look, select: Select, field: El, wide: f32, layer: &mut Vec<El>) -> El {
    pictured(look, select, field, wide, |_| None, layer)
}

/// The same with a picture in front of each choice.
pub fn pictured(
    look: &Look,
    select: Select,
    field: El,
    wide: f32,
    picture: impl Fn(usize) -> Option<El> + 'static,
    layer: &mut Vec<El>,
) -> El {
    let (kit, t) = (&look.theme.kit, &look.theme.t);
    let glass = kit.metrics.popup_backdrop.unwrap_or(rune_kit::PopupBackdrop::NONE);
    let ground = glass.fill.unwrap_or(t.popover.alpha(t.popover.a * glass.fill_alpha));
    let surface = col()
        .min_w(wide)
        .max_w(wide.max(WIDEST))
        .max_h(HIGH)
        .min_h(0.0)
        .shrink()
        .radius(size::CONTROL_RADIUS)
        .border(1.0, t.foreground.alpha(0.10))
        .fill(ground);
    let surface = if glass.sigma > 0.0 { surface.backdrop_blur(glass.sigma) } else { surface };
    let (on, near, ink) = (t.foreground.alpha(0.08), t.accent, t.foreground);
    select
        .trigger(field)
        .surface(kit.elevate(surface, &kit.elevation.floating))
        .rows_container(col().key("rows").w_full().padding(PAD).items_stretch())
        .render_option(move |it| line(&it, picture(it.index), on, near, ink))
        .transition(Transition::opacity())
        .build_with(layer, |rows| {
            col().key("scrolled").w_full().shrink().min_h(0.0).scroll(ScrollSpec::default()).child(rows)
        })
}

fn line(it: &SelectOptionState<'_>, picture: Option<El>, on: Color, near: Color, ink: Color) -> El {
    let words = text(it.label.to_owned()).key("label").font(font::UI).color(ink).truncate().shrink();
    let line =
        row().h(LINE).px(8.0).center_y().radius(4.0).gap(6.0).children(picture).child(words.a11y_hidden());
    if it.disabled {
        return line.opacity(0.64);
    }
    let line = if it.highlighted {
        line.fill(near)
    } else if it.selected {
        line.fill(on)
    } else {
        line
    };
    line.no_focus_ring().focus_highlight(near).hover(near)
}
