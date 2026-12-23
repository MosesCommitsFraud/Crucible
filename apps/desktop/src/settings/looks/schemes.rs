//! Light, dark, or as the system has it: each as a small window in the theme that is chosen for it.

use crucible_kit::Look;
use crucible_theme::{font, size};
use rune::{Color, Cursor, El, Tx, col, el, row, text};

use super::preview::{Sample, WINDOW, sample, window};
use crate::app::App;
use crate::settings::Brightness;

const BETWEEN: f32 = 12.0;
/// From the edge of a tile to the small window, with the line around the tile.
const AROUND: f32 = 9.0;
/// A tile with its word.
const HIGH: f32 = WINDOW + 2.0 * AROUND + 22.0;

pub fn tiles(app: &App, look: &Look, room: f32) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let wide = ((room - 2.0 * BETWEEN) / 3.0 * 64.0).floor() / 64.0;
    let of = |dark: bool| -> Option<Sample> { sample(app, app.theme_of(dark), dark) };
    let tiles = [
        (Brightness::System, "system", texts.like_system, texts.follow_system, vec![of(false), of(true)]),
        (Brightness::Light, "light", texts.light, texts.use_light, vec![of(false)]),
        (Brightness::Dark, "dark", texts.dark, texts.use_dark, vec![of(true)]),
    ];
    let tiles = tiles.map(|(brightness, key, name, said, samples)| {
        let on = app.settings.brightness == brightness;
        let samples: Vec<_> = samples.into_iter().flatten().collect();
        let ink = if on { t.foreground } else { t.muted_foreground };
        let word = text(name).key("name").font(font::SMALL_MEDIUM).color(ink).a11y_hidden();
        let tile = col()
            .key(key)
            .w(wide)
            .h(HIGH)
            .px(AROUND)
            .pt(AROUND)
            .gap(6.0)
            .radius(size::CARD_RADIUS)
            .role("radio")
            .label(said)
            .checked(on)
            .focusable(true)
            .focus_ring(2.0, -7.0, look.focus)
            .cursor(Cursor::Pointer)
            .child(window(app, look, (wide - 2.0 * AROUND, WINDOW), &samples))
            .child(row().w_full().h(16.0).center().child(word))
            .on_press(move |app: &mut App, tx: &mut Tx| {
                app.settings.brightness = brightness;
                tx.set_color_scheme(app.settings.scheme());
            });
        frame(look, tile, wide, on)
    });
    row().key("scheme").w_full().gap(BETWEEN).role("radiogroup").label(texts.color_scheme).children(tiles)
}

/// What can be chosen as a whole: a thin line around it, or a strong one if it is chosen.
fn frame(look: &Look, tile: El, wide: f32, on: bool) -> El {
    let t = &look.theme.t;
    let share = |it: Color, share: f32| it.alpha(it.a * share);
    if on {
        let ring = el().absolute(1.0, 1.0).size(wide - 2.0, HIGH - 2.0).radius(size::CARD_RADIUS - 1.0);
        return tile.fill(share(t.accent, 0.3)).child(ring.border(2.0, t.ring).a11y_hidden());
    }
    tile.fill(share(t.card, 0.6)).border(1.0, share(t.border, 0.7)).hover_fill(share(t.accent, 0.1))
}
