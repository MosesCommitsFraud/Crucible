//! Texts and building blocks shared by the parts of the interface.

mod attached;
mod file;
mod link;
mod step;
mod texts;

use std::rc::Rc;

use crucible_theme::Theme;
use rune::{
    Color, Cursor, Easing, El, Icon, IntoPressHandler, LoopSpec, TextStyle, col, el, icon, row, text,
};
use rune_kit::Loader;

pub use attached::{file, full, picture};
pub use file::{counts, file_name, said_counts, split_path};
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

/// A block with its own header, such as a change to a file.
pub fn block(look: &Look, header: El, body: Option<El>) -> El {
    let theme = &look.theme;
    let header = header
        .key("header")
        .w_full()
        .h(crucible_theme::size::BLOCK_HEADER)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .fill(theme.code);
    col()
        .w_full()
        .radius(crucible_theme::size::CONTROL_RADIUS)
        .clip_rounded(crucible_theme::size::CONTROL_RADIUS)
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
    let (fill, ink) = if main { (theme.primary, theme.on_primary) } else { (theme.card, theme.text) };
    let button = row()
        .h(crucible_theme::size::ROW)
        .px(14.0)
        .center()
        .radius(crucible_theme::size::CONTROL_RADIUS)
        .fill(fill)
        .role("button")
        .label(label)
        .child(text(label.to_owned()).font(crucible_theme::font::UI_MEDIUM).color(ink));
    if !enabled {
        return button.opacity(0.4).disabled(true);
    }
    let button = button.focusable(true).cursor(Cursor::Pointer).on_press(on_press);
    if main { button.hover(theme.on_primary.alpha(0.12)) } else { button.hover_fill(theme.raised) }
}

/// A button with only a picture on it, on the card.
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
        .focusable(true)
        .child(icon(glyph, crucible_theme::size::ICON).color(look.theme.muted).a11y_hidden())
}

/// A turning circle for work under way.
pub fn working(look: &Look, color: Color) -> El {
    Loader::new().size(14.0).color(color).build(&look.theme.kit).label(look.texts.thinking)
}
