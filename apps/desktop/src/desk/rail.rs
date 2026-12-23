//! What stands at the right of such a page once there is room: how it stands, who has to do with it, and what
//! belongs to it. It stays where it is while the talk beside it scrolls.

use crucible_kit::Look;
use crucible_theme::{font, size};
use rune::{El, ScrollSpec, col, row, spacer};

use super::panel::{SIDE, small, who};
use crate::pull_list::filters::face;

/// From how wide a page on there is room for it, and from where on it gets wider.
pub const FROM: f32 = 672.0;
const WIDER: f32 = 896.0;
/// How high one of its rows is.
pub const ROW: f32 = 28.0;

/// How wide it is on a page this wide, if there is room for it.
pub fn width(page: f32) -> Option<f32> {
    (page >= FROM).then_some(if page >= WIDER { 304.0 } else { 256.0 })
}

/// The page with it at the right.
pub fn beside(main: impl IntoIterator<Item = El>, wide: f32, parts: impl IntoIterator<Item = El>) -> El {
    let rail = col()
        .key("rail")
        .w(wide)
        .h_full()
        .px(SIDE)
        .pt(8.0)
        .pb(64.0)
        .gap(24.0)
        .scroll(ScrollSpec::default())
        .children(parts);
    let main = col().key("main").w(0.0).grow(1.0).h_full().min_h(0.0).children(main);
    row().key("sides").w_full().grow(1.0).min_h(0.0).child(main).child(rail)
}

/// Something it says, under its name. `end` stands at the right of the name.
pub fn part(key: &'static str, name: &str, end: Option<El>, look: &Look, rows: Vec<El>) -> El {
    let name = small(name.to_owned(), look.theme.t.muted_foreground).key("name").role("heading");
    let head = row().key("head").w_full().min_h(size::TARGET).gap(8.0).center_y();
    let head = head.child(name).child(spacer()).children(end);
    col().key(key).w_full().gap(4.0).child(head).child(col().w_full().children(rows))
}

/// A row with a sign before its words. What follows goes to its end.
pub fn fact(key: impl Into<String>, sign: El, words: El) -> El {
    let sign = row().size(size::ICON, size::ICON).center().child(sign);
    let words = row().key("words").w(0.0).grow(1.0).gap(10.0).center_y().child(words);
    row().key(key.into()).w_full().min_h(ROW).gap(8.0).center_y().child(sign).child(words)
}

/// Somebody with their name.
pub fn person(login: &str, look: &Look) -> El {
    let login = who(login);
    fact(format!("person-{login}"), face(look, login, size::ICON), words(login, look))
}

/// Words of such a row.
pub fn words(said: impl Into<String>, look: &Look) -> El {
    rune::text(said.into()).key("said").font(font::SMALL).color(look.theme.t.foreground).truncate().shrink()
}
