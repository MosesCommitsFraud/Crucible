//! How a file and what changed in it are named.

use crucible_theme::{file_icon, font};
use rune::{El, icon, row, text};

use crate::Look;

/// The folder and the name.
pub fn split_path(path: &str) -> (&str, &str) {
    path.rfind(['/', '\\']).map_or(("", path), |at| (&path[..at], &path[at + 1..]))
}

/// What kind of file it is, as a sign in its own colour.
pub fn file_sign(look: &Look, path: &str, size: f32) -> El {
    let sign = file_icon(path);
    icon(&sign.icon, size).key("sign").color(sign.color(look.theme.dark)).a11y_hidden()
}

/// The name first, because it says the most, then the folder as far as there is room.
pub fn file_name(look: &Look, path: &str) -> [El; 2] {
    let (folder, name) = split_path(path);
    [
        text(name.to_owned()).key("name").font(font::UI_MEDIUM).color(look.theme.text),
        text(folder.to_owned()).key("folder").font(font::SMALL).color(look.theme.muted).truncate().shrink(),
    ]
}

/// The same as plain text.
pub fn said_counts(added: usize, removed: usize) -> String {
    let said = [("+", added), ("−", removed)].into_iter().filter(|it| it.1 > 0);
    said.map(|(sign, count)| format!("{sign}{count}")).collect::<Vec<_>>().join(" ")
}

/// Lines added and removed, without the zeros.
pub fn counts(look: &Look, added: usize, removed: usize) -> impl Iterator<Item = El> {
    let theme = &look.theme;
    [("+", added, theme.added), ("−", removed, theme.removed)]
        .into_iter()
        .filter(|it| it.1 > 0)
        .map(|(sign, count, color)| text(format!("{sign}{count}")).key(sign).font(font::SMALL).color(color))
}

/// How much changed at a glance: a bar for the lines added and a thinner one for those removed. While the pointer is
/// on the [`hover_group`](El::hover_group) around them, the numbers stand there instead.
pub fn change_bars(look: &Look, added: usize, removed: usize) -> El {
    let theme = &look.theme;
    let bar = |key: &str, count: usize, high: f32, color| {
        rune::el().key(key.to_owned()).size(bar_length(count), high).radius(high / 2.0).fill(color)
    };
    let bars = [("added", added, 4.0, theme.added), ("removed", removed, 2.0, theme.removed)];
    let bars =
        bars.into_iter().filter(|it| it.1 > 0).map(|(key, count, high, ink)| bar(key, count, high, ink));
    let bars = row().key("bars").w_full().h_full().gap(3.0).center_y().group_opacity(1.0, 0.0).children(bars);
    let numbers = row().key("numbers").absolute(0.0, 0.0).w_full().h_full().gap(6.0).center_y().justify_end();
    let numbers = numbers.group_opacity(0.0, 1.0).children(counts(look, added, removed));
    // Two bars at their longest, which also has room for the numbers.
    row().key("change").w(84.0).h(18.0).a11y_hidden().child(bars).child(numbers)
}

/// Grows ever more slowly, so that a small change can still be seen beside a large one.
fn bar_length(count: usize) -> f32 {
    ((1.0 + count as f32).ln() * 5.5).clamp(4.0, 40.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_has_a_folder_and_a_name() {
        assert_eq!(split_path("src/a/b.rs"), ("src/a", "b.rs"));
        assert_eq!(split_path("src\\b.rs"), ("src", "b.rs"));
        assert_eq!(split_path("b.rs"), ("", "b.rs"));
        assert!(bar_length(1) < bar_length(20) && bar_length(20) < bar_length(800));
        assert_eq!(bar_length(1_000_000), 40.0);
        assert_eq!((said_counts(3, 2), said_counts(0, 1)), ("+3 −2".into(), "−1".into()));
    }
}
