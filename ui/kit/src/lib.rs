//! Texts and building blocks shared by the parts of the interface.

mod attached;
mod file;
mod link;
mod step;
mod texts;

use std::rc::Rc;

use crucible_theme::{Theme, font};
use rune::{
    Color, Cursor, Easing, El, Icon, IntoPressHandler, LoopSpec, TextStyle, col, el, icon, row, text,
};

pub use attached::{file, full, picture};
pub use file::{change_bars, counts, file_name, said_counts, split_path};
pub use link::{Link, Place, is_web, link_at};
pub use step::Step;
pub use texts::{ENGLISH, GERMAN, Texts};

/// What every part of the interface is drawn with.
#[derive(Clone)]
pub struct Look {
    pub theme: Rc<Theme>,
    pub texts: &'static Texts,
    /// How wide the text of a conversation may get.
    pub chat: f32,
    /// What the system rings the place of the keyboard with.
    pub focus: Color,
}

const SHIMMER: f64 = 1.8;

/// One line whose light wanders from left to right, for work under way. It stands still under reduced
/// motion.
pub fn shimmer(look: &Look, label: &str, font: TextStyle) -> El {
    let theme = &look.theme;
    let width = rune::text::measure(label, &[], font, None).0.ceil();
    let slide = |from: f32, to: f32| LoopSpec::slide(SHIMMER, [from, 0.0], [to, 0.0]).easing(Easing::LINEAR);
    let bright = el()
        .key("bright")
        .absolute(0.0, 0.0)
        .w(width)
        .h_full()
        .looping(slide(1.0, -1.0))
        .child(text(label.to_owned()).font(font).color(theme.text).absolute(0.0, 0.0).a11y_hidden());
    let light = el()
        .key("light")
        .absolute(0.0, 0.0)
        .w(width)
        .h_full()
        .clip_fade(width / 2.0, 0.0, width / 2.0, 0.0)
        .looping(slide(-1.0, 1.0))
        .child(bright);
    row().child(text(label.to_owned()).key("label").font(font).color(theme.muted)).child(light)
}

/// Makes a tile of the rail stand out from the one below it. It keeps its own shape and what is on it.
pub fn raised(look: &Look, surface: El) -> El {
    let relief = &look.theme.relief;
    surface
        .gradient(relief.top, relief.bottom)
        .border_gradient(1.0, relief.rim_top, relief.rim_bottom)
        .shadow(1.0, 3.0, relief.shade)
}

/// A surface of a strong colour of its own, lit from above like a raised one: a little lighter at the top, a rim
/// that is light above and dark below, and a short shadow.
pub fn lit(look: &Look, surface: El, color: Color) -> El {
    let relief = &look.theme.relief;
    surface
        .gradient(color.mix(Color::WHITE, relief.sheen), color)
        .border_gradient(1.0, relief.glint, relief.edge)
        .shadow(1.0, 3.0, relief.shade)
}

/// A button that opens something stands out like a pressed one while that is open, and is only seen on hover
/// otherwise.
pub fn toggled(look: &Look, surface: El, on: bool) -> El {
    if on { raised(look, surface) } else { surface.hover_fill(look.theme.raised) }
}

/// A surface that is only told apart by its colour and an edge, such as a button or the chosen tab. It keeps its own
/// shape and what is on it.
pub fn flat(look: &Look, surface: El) -> El {
    surface.fill(look.theme.raised).border(1.0, look.theme.line)
}

/// What a region shows while it has nothing else to show: before it is loaded, when it is empty and when it cannot
/// be read. It fills the region and stands in its middle, at every size of the window. Rows that stand in for content
/// still to come are no placeholder: they stand in the content's own column.
pub fn placeholder(look: &Look, words: &str) -> El {
    col()
        .key("placeholder")
        .w_full()
        .grow(1.0)
        .center()
        .padding(24.0)
        .child(text(words.to_owned()).font(font::UI).color(look.theme.muted).wrap())
}

/// A block with its own header, such as a change to a file.
pub fn block(look: &Look, header: El, body: Option<El>) -> El {
    let theme = &look.theme;
    let header = header
        .key("header")
        .w_full()
        .h(crucible_theme::size::BLOCK_HEADER)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .fill(theme.panel);
    col()
        .w_full()
        .radius(crucible_theme::size::CARD_RADIUS)
        .clip_rounded(crucible_theme::size::CARD_RADIUS)
        .border(1.0, theme.line)
        .child(header)
        .children(body.map(|body| body.key("body")))
}

/// A button with a word on it. `main` is for the one thing most people want here.
pub fn button<M>(
    look: &Look,
    label: &str,
    main: bool,
    enabled: bool,
    on_press: impl IntoPressHandler<M>,
) -> El {
    let theme = &look.theme;
    let ink = if main { theme.on_primary } else { theme.text };
    let button = row()
        .h(crucible_theme::size::ROW)
        .px(12.0)
        .center()
        .radius(crucible_theme::size::CONTROL_RADIUS)
        .role("button")
        .label(label)
        .child(text(label.to_owned()).font(crucible_theme::font::UI_MEDIUM).color(ink));
    let button = if main { lit(look, button, theme.primary) } else { raised(look, button) };
    if !enabled {
        return button.opacity(0.4).disabled(true);
    }
    button
        .keeps_focus()
        .cursor(Cursor::Pointer)
        .hover(ink.alpha(if main { 0.10 } else { 0.05 }))
        .press(Color::BLACK.alpha(0.10))
        .press_scale(0.98)
        .on_press(on_press)
}

/// What every button has instead of plain `focusable(true)`.
pub trait KeepsFocus {
    /// Tab reaches it, but a click leaves the keyboard in the list or field the user works in. Only something whose
    /// press is meant to move the keyboard to it, such as a row of a list, takes plain `focusable(true)`.
    fn keeps_focus(self) -> Self;
}

impl KeepsFocus for El {
    fn keeps_focus(self) -> Self {
        self.focusable(true).keyboard_focus_only().preserve_focus_on_press(true)
    }
}

/// Filters as a row of chips, such as „Offen“ and „Geschlossen“: the chosen one raised, the others with an edge.
/// Behind each stands its count in grey, where it is known. A press on one calls `pick` with where it stands.
pub fn chips<H: IntoPressHandler<M>, M>(
    look: &Look,
    label: &str,
    options: &[(&str, Option<usize>)],
    chosen: usize,
    pick: impl Fn(usize) -> H,
) -> El {
    let theme = &look.theme;
    let chip = |(at, (name, count)): (usize, &(&str, Option<usize>))| {
        let on = at == chosen;
        let said = match count {
            Some(count) => format!("{name}, {count}"),
            None => (*name).to_owned(),
        };
        let face = row()
            .key(format!("chip-{at}"))
            .h(28.0)
            .px(12.0)
            .gap(6.0)
            .center_y()
            .radius(14.0)
            .cursor(Cursor::Pointer)
            .role("radio")
            .label(said)
            .a11y_selected(on)
            .keeps_focus()
            .child(
                text((*name).to_owned())
                    .font(font::UI_MEDIUM)
                    .color(if on { theme.text } else { theme.muted })
                    .a11y_hidden(),
            )
            .children(count.map(|it| {
                text(it.to_string()).key("count").font(font::SMALL).color(theme.muted).a11y_hidden()
            }));
        let face =
            if on { raised(look, face) } else { face.border(1.0, theme.line).hover_fill(theme.raised) };
        face.on_press(pick(at))
    };
    row()
        .role("radiogroup")
        .label(label)
        .gap(6.0)
        .center_y()
        .flex_wrap()
        .children(options.iter().enumerate().map(chip))
}

/// A quiet word that does something. Like [`button`], a click leaves the keyboard where it was.
pub fn word(look: &Look, said: &str) -> El {
    row()
        .h(crucible_theme::size::TARGET)
        .px(6.0)
        .center_y()
        .radius(4.0)
        .hover_fill(look.theme.raised)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(said.to_owned())
        .keeps_focus()
        .child(text(said.to_owned()).font(font::UI).color(look.theme.muted))
}

/// A button with only a picture on it, on the card. Like [`button`], a click leaves the keyboard where it was.
pub fn icon_button(look: &Look, glyph: &'static Icon, label: &str) -> El {
    row()
        .size(crucible_theme::size::ROW, crucible_theme::size::ROW)
        .center()
        .radius(crucible_theme::size::CONTROL_RADIUS)
        .hover_fill(look.theme.raised)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label)
        .help(label)
        .keeps_focus()
        .child(icon(glyph, crucible_theme::size::ICON).color(look.theme.muted).a11y_hidden())
}

/// A field of sparks that light up one after another, for work under way. They stand still under reduced motion.
pub fn working(look: &Look, color: Color) -> El {
    const SPARK: f32 = 3.0;
    let spark = |line: usize, column: usize| {
        let delay = (line + column) as f64 * 0.14;
        el().key(column.to_string())
            .size(SPARK, SPARK)
            .radius(1.0)
            .fill(color)
            .looping(LoopSpec::opacity(1.2, delay, 0.35, 1.0))
    };
    let lines = (0..3).map(|line| {
        row().key(line.to_string()).gap(1.5).children((0..3).map(move |column| spark(line, column)))
    });
    col().gap(1.5).role("progressbar").label(look.texts.thinking).children(lines)
}

/// How much of something there is, as a bar that fills up.
pub fn meter(look: &Look, full: f32, color: Color) -> El {
    let part = |share: f32| el().h(4.0).grow(share);
    row()
        .w_full()
        .h(4.0)
        .radius(2.0)
        .fill(look.theme.raised)
        .child(part(full).key("used").radius(2.0).fill(color))
        .child(part(1.0 - full).key("free"))
        .a11y_hidden()
}

/// Keys that are pressed together, each as a cap of its own.
pub fn keycaps(look: &Look, keys: &[String]) -> El {
    let theme = &look.theme;
    let caps = keys.iter().enumerate().map(|(at, name)| {
        let name = text(name.clone()).font(font::SMALL).color(theme.on_pointed);
        row()
            .key(at.to_string())
            .h(20.0)
            .min_w(20.0)
            .px(5.0)
            .center()
            .radius(5.0)
            .fill(theme.pointed)
            .border(1.0, theme.line)
            .child(name)
    });
    row().gap(3.0).center_y().children(caps)
}

/// Rows that belong together, on a surface of their own.
pub fn panel(look: &Look, rows: impl IntoIterator<Item = El>) -> El {
    let theme = &look.theme;
    col()
        .w_full()
        .radius(crucible_theme::size::CARD_RADIUS)
        .clip_rounded(crucible_theme::size::CARD_RADIUS)
        .fill(theme.panel)
        .border(1.0, theme.line)
        .children(rows)
}
