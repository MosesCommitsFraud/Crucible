//! Texts and building blocks shared by the parts of the interface.

mod attached;
mod cells;
pub mod chip;
mod control;
mod diagram;
mod dither;
mod dots;
mod dropdown;
mod explorer;
mod file;
mod link;
mod mark;
mod mosaic;
mod segments;
mod sources;
mod stairs;
mod step;
pub mod tex;
mod texts;
mod time;
mod zoom;

use std::rc::Rc;

use crucible_theme::{Theme, font, icons, size};
use rune::{
    Color, Cursor, Easing, El, Icon, IntoPressHandler, LoopSpec, TextStyle, col, el, icon, row, text,
};

pub use attached::{file, framed, full, picture};
pub use cells::{cells, parted, track};
pub use control::{
    Button, Kind, Size, Sunk, ToggleKind, Tone, badge, choice, chosen_sign, field, field_after, ground,
    label_ink, sign_toggle, toggle, well,
};
pub use diagram::diagram;
pub use dither::{Area, dithered, speckled};
pub use dots::Dots;
pub use dropdown::{dropdown, pictured};
pub use explorer::{explorer, left_for_files, tree_item, tree_style};
pub use file::{change_bars, counts, file_name, file_sign, said_counts, split_path};
pub use link::{Link, Place, is_web, link_at};
pub use mark::{
    EMPTY, alert, alert_button, centered, empty, empty_page, glyph, keycaps, separator, skeleton, spinner,
};
pub use mosaic::mosaic;
pub use segments::Segments;
pub use sources::image_sources;
pub use stairs::{bend, pixel_dot, stairs, through};
pub use step::Step;
pub use texts::{ENGLISH, GERMAN, Texts};
pub use time::{clock, duration, on_the_clock, so_far};
pub use zoom::{zoom_button, zoom_scale, zoom_strip};

/// What every part of the interface is drawn with.
#[derive(Clone)]
pub struct Look {
    pub theme: Rc<Theme>,
    pub texts: &'static Texts,
    /// How wide the text of a conversation may get.
    pub chat: f32,
    /// How wide the card with the details of a thread is.
    pub info: f32,
    /// Long lines of code go on in the next one, unless the user wants it otherwise for a block.
    pub wrap: bool,
    /// Formulas are drawn, and do not stay as they were written.
    pub math: bool,
    /// What the system rings the place of the keyboard with.
    pub focus: Color,
    /// How high the row at the top of the window is.
    pub bar: f32,
    /// Settings can only be read, and this says why.
    pub fixed: Option<&'static str>,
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

/// Makes a button, a chosen tab or a tile of the rail stand out from what is below it: a flat fill a little
/// lighter than the card and a fine edge, without light or shadow. It keeps its own shape and what is on it.
pub fn raised(look: &Look, surface: El) -> El {
    let relief = &look.theme.relief;
    surface.fill(relief.top).border(1.0, relief.rim_top)
}

/// A surface of a strong colour of its own, flat like every other.
pub fn lit(_look: &Look, surface: El, color: Color) -> El {
    surface.fill(color)
}

/// A button that opens something stands out like a pressed one while that is open, and is only seen on hover
/// otherwise.
pub fn toggled(look: &Look, surface: El, on: bool) -> El {
    let calm = &look.theme.calm;
    if on { surface.fill(calm.held).border(1.0, calm.edge) } else { surface.hover_fill(calm.rest) }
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

/// What cannot be shown here, and what to do instead.
pub fn no_preview(look: &Look, words: &str) -> El {
    let t = &look.theme.t;
    let style = rune::TextStyle::new(12.0, 400.0).lh(20.0);
    let said = text(words.to_owned()).font(style).color(t.muted_foreground).wrap();
    col()
        .key("placeholder")
        .w_full()
        .grow(1.0)
        .center()
        .px(24.0)
        .gap(4.0)
        .role("alert")
        .child(text(look.texts.no_preview).font(font::UI_MEDIUM).color(t.foreground))
        .child(col().max_w(384.0).child(said))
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
    let kind = if main { Kind::Main } else { Kind::Outline };
    Button::new(label).kind(kind).enabled(enabled).build(look, on_press)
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

/// Filters in a row, such as „Offen“ and „Geschlossen“: the chosen one is stronger.
/// Behind each stands its count in grey, where it is known. A press on one calls `pick` with where it stands.
pub fn chips<H: IntoPressHandler<M>, M>(
    look: &Look,
    label: &str,
    options: &[(&str, Option<usize>)],
    chosen: usize,
    pick: impl Fn(usize) -> H,
) -> El {
    let (theme, calm) = (&look.theme, &look.theme.calm);
    let chip = |(at, (name, count)): (usize, &(&str, Option<usize>))| {
        let on = at == chosen;
        let said = match count {
            Some(count) => format!("{name}, {count}"),
            None => (*name).to_owned(),
        };
        let face = row()
            .key(format!("chip-{at}"))
            .h(28.0)
            .px(10.0)
            .gap(6.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .cursor(Cursor::Pointer)
            .role("radio")
            .label(said)
            .a11y_selected(on)
            .keeps_focus()
            .child(
                text((*name).to_owned())
                    .font(font::LINE_MEDIUM)
                    .color(if on { theme.text } else { theme.muted })
                    .a11y_hidden(),
            )
            .children(count.map(|it| {
                text(it.to_string())
                    .key("count")
                    .font(font::even(font::LINE))
                    .color(theme.muted)
                    .a11y_hidden()
            }));
        let face = if on { face.fill(calm.held) } else { face.hover_fill(calm.rest) };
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

/// The magnifier in front of every field that searches.
pub fn glass(look: &Look) -> El {
    icon(&icons::SEARCH, size::ICON).color(look.theme.t.muted_foreground).a11y_hidden()
}

/// A quiet word that does something. Like [`button`], a click leaves the keyboard where it was.
pub fn word(look: &Look, said: &str) -> El {
    Button::new(said).kind(Kind::GhostMuted).size(Size::Xs).face(look)
}

/// A button with only a picture on it, on the card. Like [`button`], a click leaves the keyboard where it was.
pub fn icon_button(look: &Look, glyph: &'static Icon, label: &str) -> El {
    Button::sign(glyph, label).kind(Kind::GhostMuted).face(look)
}

/// The dots of work under way.
pub fn working(look: &Look, color: Color) -> El {
    spinner(look, 14.0, color).label(look.texts.thinking)
}

/// A bar of squares that is as full as that, on its track in the color of the words. It has no size of its own.
pub fn level(full: f32, color: Color, words: Color) -> El {
    let place = |it: El| it.absolute(0.0, 0.0).w_full().h_full();
    let track = track(full, words.alpha(words.a * 0.16));
    el().fill(words.alpha(words.a * 0.05))
        .child(place(track).key("track"))
        .child(place(cells(full, color)).key("cells"))
        .a11y_hidden()
}

/// How much of something there is, as a bar that fills up.
pub fn meter(look: &Look, full: f32, color: Color) -> El {
    let ink = look.theme.t.foreground;
    level(full, color, ink).w_full().h(6.0).clip_rounded(3.0)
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
