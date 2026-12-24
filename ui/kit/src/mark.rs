//! Keys, signs of work under way, lines, notes and pages with nothing on them, after T3 Code's own, see
//! tools/licenses.toml.

use crucible_theme::{font, icons, size};
use rune::{Color, El, Icon, LoopSpec, Shadow, TextStyle, col, el, icon, row, text};

use crate::control::Tone;
use crate::{Button, Kind, Look, Size};

/// One key, or keys that are pressed together, each as a cap of its own.
pub fn keycaps(look: &Look, keys: &[String]) -> El {
    let t = &look.theme.t;
    let caps = keys.iter().enumerate().map(|(at, name)| {
        row()
            .key(at.to_string())
            .h(20.0)
            .min_w(20.0)
            .px(4.0)
            .center()
            .radius(size::SMALL_RADIUS)
            .fill(t.foreground.alpha(0.07))
            .child(text(name.clone()).font(font::SMALL_MEDIUM).color(t.muted_foreground))
    });
    row().gap(4.0).center_y().children(caps)
}

/// A ring that turns while something loads. It stands still under reduced motion.
pub fn spinner(look: &Look, side: f32, color: Color) -> El {
    icon(&icons::SPINNER, side)
        .key("spinner")
        .color(color)
        .looping(LoopSpec::rotation(1.0))
        .role("progressbar")
        .label(look.texts.loading)
}

/// Any sign, of which the ring for work under way turns as a [`spinner`] does. What it means is said beside it.
pub fn glyph(sign: &'static Icon, side: f32, color: Color) -> El {
    let shown = icon(sign, side).color(color).a11y_hidden();
    if std::ptr::eq(sign, &icons::SPINNER) { shown.looping(LoopSpec::rotation(1.0)) } else { shown }
}

/// Stands in for a line or a card that is still to come.
pub fn skeleton(look: &Look, high: f32) -> El {
    let ground = look.theme.t.muted_foreground.alpha(0.15);
    el().h(high)
        .radius(size::SMALL_RADIUS)
        .fill(ground)
        .looping(LoopSpec::opacity(2.0, 0.0, 0.5, 1.0))
        .a11y_hidden()
}

pub fn separator(look: &Look) -> El {
    el().w_full().h(1.0).fill(look.theme.t.border).a11y_hidden()
}

/// A note in a box of its own: what is the matter, in a line or two, and what may be done about it.
pub fn alert(
    look: &Look,
    tone: Tone,
    shown: &'static Icon,
    title: &str,
    words: &str,
    actions: impl IntoIterator<Item = El>,
) -> El {
    let theme = &look.theme;
    let t = &theme.t;
    let share = |c: Color, share: f32| c.alpha(c.a * share);
    let (fill, edge, sign, ink, dim) = match tone {
        Tone::Error | Tone::Destructive => (
            t.destructive_surface,
            share(t.destructive, 0.32),
            t.destructive,
            t.destructive_foreground,
            share(t.destructive_foreground, 0.80),
        ),
        Tone::Warning => (
            t.warning_surface,
            share(t.warning, 0.32),
            t.warning,
            t.warning_foreground,
            share(t.warning_foreground, 0.80),
        ),
        Tone::Info => (share(t.info, 0.04), share(t.info, 0.32), t.info, t.foreground, t.muted_foreground),
        Tone::Success => {
            (share(t.success, 0.04), share(t.success, 0.32), t.success, t.foreground, t.muted_foreground)
        }
        _ => {
            let fill = if theme.dark { share(t.input, 0.32) } else { Color::TRANSPARENT };
            (fill, t.border, t.muted_foreground, t.foreground, t.muted_foreground)
        }
    };
    let line = |key: &str, said: &str, style, color| {
        (!said.is_empty()).then(|| text(said.to_owned()).key(key.to_owned()).font(style).color(color).wrap())
    };
    row()
        .w_full()
        .px(14.0)
        .py(12.0)
        .gap(8.0)
        .center_y()
        .radius(size::CARD_RADIUS)
        .fill(fill)
        .border(1.0, edge)
        .role("alert")
        .child(glyph(shown, size::ICON, sign).key("sign"))
        .child(
            col()
                .key("words")
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .children(line("title", title, font::UI_MEDIUM, ink))
                .children(line("said", words, font::UI, dim)),
        )
        .children(actions)
}

/// The button of an [`alert`].
pub fn alert_button(words: &str) -> Button<'_> {
    Button::new(words).kind(Kind::Outline).size(Size::Xs)
}

/// How wide the words get where there is nothing to show.
pub const EMPTY: f32 = 384.0;

/// Words of which each line stands in the middle, in up to `room` points.
pub fn centered(words: &str, style: TextStyle, color: Color, room: f32) -> El {
    let fits = |it: &str| rune::text::measure(it, &[], style, None).0 <= room;
    let line = |it: &str| text(it.to_owned()).font(style).color(color).wrap();
    if fits(words) {
        return line(words);
    }
    let mut lines: Vec<String> = Vec::new();
    for word in words.split_whitespace() {
        match lines.last_mut() {
            Some(line) if fits(&format!("{line} {word}")) => line.extend([" ", word]),
            _ => lines.push(word.to_owned()),
        }
    }
    let lines = lines.iter().enumerate().map(|(at, it)| line(it).key(format!("line-{at}")).a11y_hidden());
    col().center().role("group").label(words.to_owned()).children(lines)
}

/// A sign on three cards.
fn media(look: &Look, glyph: &'static Icon) -> El {
    let t = &look.theme.t;
    let card = |key: &str| {
        row().key(key.to_owned()).size(36.0, 36.0).center().radius(6.0).fill(t.card).border(1.0, t.border)
    };
    let behind = |key: &str, x: f32, turn: f32| {
        card(key).absolute(x, -1.0).scale(0.84).rotate(turn.to_radians()).a11y_hidden()
    };
    let soft = Shadow { y: 1.0, blur: 3.0, color: Color::BLACK.alpha(0.05), ..Shadow::default() };
    let front = card("front").box_shadow(soft).child(icon(glyph, 18.0).color(t.foreground).a11y_hidden());
    row()
        .key("media")
        .size(36.0, 36.0)
        .child(behind("left", -5.0, -10.0))
        .child(behind("right", 5.0, 10.0))
        .child(front)
}

/// What a whole page shows that has nothing in it, and what can be done about that.
pub fn empty_page(look: &Look, glyph: &'static Icon, title: &str, words: &str, more: Option<El>) -> El {
    const WIDE: f32 = 480.0;
    let t = &look.theme.t;
    let words = col()
        .key("words")
        .max_w(WIDE)
        .center()
        .gap(6.0)
        .child(centered(title, font::HEADING, t.foreground, WIDE).key("title"))
        .child(centered(words, font::UI, t.muted_foreground, WIDE).key("said"));
    let empty = col().key("empty").w_full().center().gap(28.0).child(media(look, glyph));
    empty.child(words).children(more)
}

/// What a region shows that has nothing in it: a sign on three cards, what is missing and what may come.
pub fn empty(look: &Look, glyph: &'static Icon, title: &str, words: &str, more: Option<El>) -> El {
    let t = &look.theme.t;
    let words = (!words.is_empty()).then(|| centered(words, font::UI, t.muted_foreground, EMPTY).key("said"));
    col()
        .key("empty")
        .w_full()
        .grow(1.0)
        .center()
        .gap(24.0)
        .padding(48.0)
        .child(media(look, glyph))
        .child(
            col()
                .key("words")
                .max_w(EMPTY)
                .center()
                .gap(4.0)
                .child(centered(title, font::TITLE, t.foreground, EMPTY).key("title"))
                .children(words),
        )
        .children(more)
}
