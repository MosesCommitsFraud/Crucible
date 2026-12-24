//! How the window looks: light or dark, its theme, its type and how it moves.

use crucible_kit::Look;
use rune::{El, col, row};

use super::group;
use super::lines::{heading, rule};
use crate::app::App;

mod amount;
mod details;
pub mod fold;
mod interface;
mod library;
mod preview;
pub mod rows;
mod schemes;
pub mod shape;
mod typography;
mod variants;

pub use fold::Folds;
pub use preview::{small_balls, tiny_balls};

pub fn page(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> Vec<El> {
    vec![
        colors(app, look, room),
        group(look, "interface", Some(look.texts.interface), interface::rows(app, look, layer)),
        group(look, "type", Some(look.texts.typography), typography::rows(app, look, layer)),
    ]
}

/// Light and dark, and all themes.
fn colors(app: &App, look: &Look, room: f32) -> El {
    let head = row().key("scheme-head").w_full().h(28.0).px(16.0).gap(8.0).center_y();
    col()
        .key("looks")
        .w_full()
        .pb(32.0)
        .gap(8.0)
        .child(head.child(heading(look, look.texts.color_scheme)).child(rule(look)))
        .child(schemes::tiles(app, look, room))
        .child(library::head(look))
        .child(library::cards(app, look, room))
}
