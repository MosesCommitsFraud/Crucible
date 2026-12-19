//! How a file and what changed in it are named.

use crucible_theme::font;
use rune::{El, text};

use crate::Look;

/// The folder and the name.
pub fn split_path(path: &str) -> (&str, &str) {
    path.rfind(['/', '\\']).map_or(("", path), |at| (&path[..at], &path[at + 1..]))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_has_a_folder_and_a_name() {
        assert_eq!(split_path("src/a/b.rs"), ("src/a", "b.rs"));
        assert_eq!(split_path("src\\b.rs"), ("src", "b.rs"));
        assert_eq!(split_path("b.rs"), ("", "b.rs"));
        assert_eq!((said_counts(3, 2), said_counts(0, 1)), ("+3 −2".into(), "−1".into()));
    }
}
