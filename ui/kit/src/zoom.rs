//! The strip above something that is looked at larger or smaller.

use crucible_theme::font;
use rune::{El, Icon, TextStyle, row, spacer, text};

use crate::{Button, Kind, Look, Size};

/// What is said at the left, and the buttons at the right.
pub fn zoom_strip(look: &Look, said: &str, buttons: Vec<El>) -> El {
    let t = &look.theme.t;
    row()
        .key("strip")
        .w_full()
        .min_h(40.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border.alpha(t.border.a * 0.6))
        .child(strip_words(look, said).key("said").min_w(0.0).shrink())
        .child(spacer())
        .child(row().key("buttons").gap(4.0).center_y().children(buttons))
}

/// The scale, between the buttons that change it.
pub fn zoom_scale(look: &Look, said: &str, least: f32) -> El {
    row().key("scale").min_w(least).justify_center().child(strip_words(look, said))
}

fn strip_words(look: &Look, said: &str) -> El {
    let style = font::even(TextStyle::new(12.0, 400.0).lh(16.0));
    text(said.to_owned()).font(style).color(look.theme.t.muted_foreground)
}

/// One that does nothing more once it is not enabled.
pub fn zoom_button<S: 'static>(
    look: &Look,
    key: &'static str,
    glyph: &'static Icon,
    said: &str,
    enabled: bool,
    act: impl Fn(&mut S, &mut rune::Tx) + 'static,
) -> El {
    Button::sign(glyph, said)
        .kind(Kind::Ghost)
        .size(Size::Sm)
        .sign_size(14.0)
        .help(said)
        .enabled(enabled)
        .build(look, act)
        .key(key)
}
