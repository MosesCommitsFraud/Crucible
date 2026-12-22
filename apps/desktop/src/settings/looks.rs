//! How the window looks: light or dark, its theme, its type and how it moves.

use crucible_kit::Look;
use crucible_theme::font;
use rune::{El, col, row, text};

use super::group;
use crate::app::App;

mod amount;
mod fold;
mod interface;
mod library;
mod preview;
mod schemes;
mod typography;

pub use fold::Folds;

pub fn page(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> Vec<El> {
    vec![
        colors(app, look, room),
        group(look, "interface", Some(look.texts.interface), interface::rows(app, look, layer)),
        group(look, "type", Some(look.texts.typography), typography::rows(app, look, layer)),
    ]
}

/// Light and dark, and all themes.
fn colors(app: &App, look: &Look, room: f32) -> El {
    let title = text(look.texts.color_scheme).key("title").font(font::SECTION).color(look.theme.t.foreground);
    let fault = app.themes.fault(look.texts).map(|it| {
        let words = text(it).key("fault").font(font::SMALL).color(look.theme.error).wrap();
        row().w_full().px(16.0).child(words)
    });
    col()
        .key("looks")
        .w_full()
        .pb(32.0)
        .gap(12.0)
        .child(row().key("scheme-head").w_full().h(28.0).px(16.0).center_y().child(title))
        .child(schemes::tiles(app, look, room))
        .child(library::head(look))
        .children(fault)
        .child(library::cards(app, look, room))
}
