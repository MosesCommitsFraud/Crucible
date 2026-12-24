//! A colour of the theme that is being changed: what it is called, a dot that opens a picker, and its code.

use crucible_kit::{Look, Sunk};
use crucible_theme::{Role, Tone, font, size};
use rune::{Color, Cursor, El, Shadow, TextStyle, Tx, col, el, row, text};
use rune_kit::headless::{ColorPicker, ColorPickerLabel};
use rune_kit::{Hsv, Placement, Popover, TextInput};

use super::draft::{Draft, Mixing};
use super::families::name;
use super::panel::low;
use crate::app::App;

const WIDE: f32 = 288.0;
/// The square and the bar in it.
const INNER: f32 = WIDE - 24.0;
const SQUARE: f32 = 128.0;
const BAR: f32 = 24.0;
/// The marks on them.
const DOT: f32 = 12.0;
const KNOB: f32 = 16.0;

pub fn line(draft: &Draft, role: Role, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (tone, words) = (draft.color(role), name(role, texts));
    let chosen = draft.at == Some(role);
    let said = texts.choose_named_color.replace("{}", words);
    let dot = lifted(row())
        .key("dot")
        .size(24.0, 24.0)
        .radius(12.0)
        .fill(tone.color())
        .border(1.0, t.foreground.alpha(0.3))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(said.clone())
        .help(said)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .hover_scale(1.05)
        .on_press(move |app: &mut App| app.mix(role));
    let mixing = draft.mixing.as_ref().filter(|it| it.role == role);
    let mut popover = Popover::new(format!("mix-{}", role.name()))
        .trigger(dot)
        .label(words)
        .open(mixing.is_some())
        .placement(Placement::BottomEnd)
        .gutter(10.0)
        .width(WIDE + 2.0)
        .padding(0.0)
        .close_on_escape(false)
        .on_close(App::stop_mixing);
    if let Some(mixing) = mixing {
        popover = popover.child(picker(mixing, words, look));
    }
    let typed = draft.typed.as_ref().filter(|it| it.0 == role).map(|it| it.1.clone());
    let code = typed.unwrap_or_else(|| rune::TextEdit::new(tone.to_string()));
    let field = TextInput::new(&code)
        .label(texts.named_hex.replace("{}", words))
        .width(Some(112.0))
        .text_style(TextStyle { size: 12.0, ..font::CODE })
        .invalid(code.text.trim().parse::<Tone>().is_err())
        .on_edit(move |app: &mut App| app.typed_color(role))
        .on_change(move |app: &mut App, _| app.take_color(role, false))
        .on_focus_change(move |app: &mut App, focused, _| {
            if !focused {
                app.take_color(role, true);
            }
        })
        .height(30.0)
        .build(&low(look, 9.0, size::SMALL_RADIUS))
        .sunk_line(look)
        .key("code");
    let (does, help) =
        if chosen { (texts.hide_uses, texts.hide_uses_why) } else { (texts.show_uses, texts.show_uses_why) };
    let words = row()
        .key("uses")
        .grow(1.0)
        .min_w(0.0)
        .min_h(size::TARGET)
        .center_y()
        .radius(size::SMALL_RADIUS)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(does.replacen("{}", words, 1))
        .help(help.replacen("{}", words, 1))
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .on_press(move |app: &mut App| app.show_uses(role))
        .child(text(words).font(font::UI).color(t.muted_foreground).truncate());
    let line = row()
        .key(role.name())
        .w_full()
        .min_h(44.0)
        .px(8.0)
        .py(6.0)
        .gap(8.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .child(words)
        .child(popover.build(&look.theme.kit, layer))
        .child(field);
    if chosen { line.fill(t.accent.alpha(t.accent.a * 0.6)).border(1.0, t.ring) } else { line }
}

/// With a little shadow below it.
pub fn lifted(it: El) -> El {
    let shade = |blur: f32, spread: f32| Shadow {
        y: 1.0,
        blur,
        spread,
        color: Color::BLACK.alpha(0.1),
        ..Shadow::default()
    };
    it.box_shadow(shade(3.0, 0.0)).box_shadow(shade(2.0, -1.0))
}

fn picker(mixing: &Mixing, words: &'static str, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let color = mixing.hsv.to_color();
    let round = |side: f32| el().size(side, side).radius(side / 2.0).fill(color).a11y_hidden();
    let head = row()
        .key("head")
        .w_full()
        .px(16.0)
        .py(12.0)
        .center_y()
        .justify_between()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border.alpha(t.border.a * 0.7))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(words).font(TextStyle::new(12.0, 600.0).lh(16.0)).color(t.foreground).truncate())
                .child(text(texts.choose_color).font(font::TINY.lh(16.0)).color(t.muted_foreground)),
        )
        .child(lifted(round(28.0)));
    let labels = [texts.picker_square, texts.picker_hue];
    let wired = ColorPicker::new(mixing.hsv)
        .labels(move |it| match it {
            ColorPickerLabel::Square => Some(labels[0].replace("{}", words)),
            ColorPickerLabel::Hue => Some(labels[1].replace("{}", words)),
            _ => None,
        })
        .on_change(|app: &mut App, hsv, _| app.mixed(hsv));
    let fields = row()
        .key("fields")
        .w_full()
        .gap(8.0)
        .child(field(mixing, true, words, look).w(0.0).grow(1.0))
        .child(field(mixing, false, words, look).w(0.0).grow(1.2));
    let parts = col()
        .key("parts")
        .w_full()
        .padding(12.0)
        .gap(12.0)
        .child(wired.wire_plane(square(mixing.hsv, (INNER, SQUARE), size::CONTROL_RADIUS, look)))
        .child(wired.wire_hue(hues(mixing.hsv, INNER, look)))
        .child(fields);
    let undo = |app: &mut App, _: &mut Tx| app.undo_mixing();
    col().key("picker").w_full().child(head).child(parts).on_escape(undo)
}

fn mark(side: f32, (x, y): (f32, f32), color: Color) -> El {
    el().key("mark")
        .absolute(x, y)
        .size(side, side)
        .radius(side / 2.0)
        .fill(color)
        .border(2.0, Color::WHITE)
        .box_shadow(Shadow { spread: 1.0, color: Color::BLACK.alpha(0.4), ..Shadow::default() })
        .a11y_hidden()
}

/// How strong the colour is from left to right, and how bright from the bottom up.
pub fn square(now: Hsv, (wide, high): (f32, f32), round: f32, look: &Look) -> El {
    let pure = Hsv { s: 1.0, v: 1.0, ..now }.to_color();
    let layer =
        |key: &str| el().key(key.to_owned()).absolute(0.0, 0.0).size(wide, high).radius(round).a11y_hidden();
    let white = [(0.0, Color::WHITE), (1.0, Color::WHITE.alpha(0.0))];
    let at = (now.s * (wide - DOT), (1.0 - now.v) * (high - DOT));
    el().key("square")
        .size(wide, high)
        .radius(round)
        .fill(pure)
        .cursor(Cursor::Crosshair)
        .focus_ring(2.0, 2.0, look.focus)
        .child(layer("white").linear_gradient(std::f32::consts::FRAC_PI_2, white))
        .child(layer("black").gradient(Color::BLACK.alpha(0.0), Color::BLACK))
        .child(mark(DOT, at, Color::TRANSPARENT))
}

pub fn hues(now: Hsv, wide: f32, look: &Look) -> El {
    let hue = |h: f32| Hsv { h, s: 1.0, v: 1.0 }.to_color();
    let stops: [(f32, Color); 7] = std::array::from_fn(|it| (it as f32 / 6.0, hue(it as f32 * 60.0)));
    let bar = el()
        .key("bar")
        .absolute(0.0, 7.0)
        .size(wide, 10.0)
        .radius(5.0)
        .linear_gradient(std::f32::consts::FRAC_PI_2, stops)
        .border(1.0, Color::BLACK.alpha(0.12))
        .a11y_hidden();
    let at = (now.h / 360.0 * (wide - KNOB), (BAR - KNOB) / 2.0);
    el().key("hue")
        .size(wide, BAR)
        .radius(BAR / 2.0)
        .cursor(Cursor::Pointer)
        .focus_ring(2.0, 2.0, look.focus)
        .child(bar)
        .child(mark(KNOB, at, hue(now.h)))
}

fn field(mixing: &Mixing, as_hex: bool, words: &str, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (title, said) = if as_hex { ("HEX", texts.picker_hex) } else { ("RGB", texts.picker_rgb) };
    let dot = as_hex.then(|| el().size(14.0, 14.0).radius(7.0).fill(mixing.hsv.to_color()).a11y_hidden());
    let edit = if as_hex { &mixing.hex } else { &mixing.rgb };
    let input = TextInput::new(edit)
        .plain()
        .label(said.replace("{}", words))
        .width(None)
        .text_style(TextStyle { size: 12.0, ..font::CODE })
        .on_edit(move |app: &mut App| match app.themes.draft.as_mut().and_then(|it| it.mixing.as_mut()) {
            Some(it) if as_hex => &mut it.hex,
            Some(it) => &mut it.rgb,
            None => &mut app.page_search,
        })
        .on_change(move |app: &mut App, _| app.mixed_words(as_hex))
        .on_focus_change(|app: &mut App, focused, _| {
            if !focused {
                app.settle_mixing();
            }
        })
        .height(32.0)
        .build(&low(look, 0.0, size::CONTROL_RADIUS))
        .key(if as_hex { "hex" } else { "rgb" });
    let well = row()
        .w_full()
        .h(34.0)
        .pl(if as_hex { 9.0 } else { 3.0 })
        .pr(9.0)
        .gap(2.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .fill(t.background)
        .border(1.0, if edit.focused { t.ring } else { t.input })
        .children(dot)
        .child(row().grow(1.0).min_w(0.0).child(input.w_full()));
    let title =
        text(title).font(TextStyle::new(10.0, 600.0).lh(14.0).tracking(1.0)).color(t.muted_foreground);
    col().gap(4.0).child(row().px(4.0).child(title)).child(well)
}
