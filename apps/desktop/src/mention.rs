//! Naming files in a message: an at sign offers those of the folder the message is about.

use std::cmp::Reverse;

use crucible_kit::{Look, file_name};
use crucible_proto::TerminalPlace;
use crucible_theme::{icons, size};
use rune::{Cursor, El, Key, KeyEvent, ScrollSpec, Tx, col, icon, row};

use crate::app::App;

/// More than these are found by writing on.
const MOST: usize = 50;
/// Lines that are visible without scrolling.
const LINES: usize = 8;

/// The files that can be named, and where the keyboard is among them.
#[derive(Default)]
pub struct Mentions {
    /// Whose files these are. They are asked for again with every at sign.
    of: Option<TerminalPlace>,
    paths: Vec<String>,
    line: usize,
    /// The word when the line was chosen. Another one starts at the first line.
    word: String,
    /// Where the at sign was when the list was closed.
    closed: Option<usize>,
}

/// The word with an at sign that the caret is in: where it starts, and what follows the sign.
fn word_at(written: &str, caret: usize) -> Option<(usize, &str)> {
    let before = written.get(..caret)?;
    let start = before
        .rfind(char::is_whitespace)
        .map_or(0, |at| at + before[at..].chars().next().map_or(0, char::len_utf8));
    Some((start, before[start..].strip_prefix('@')?))
}

/// Names before folders, and starts before what is in between.
fn fits(path: &str, word: &str) -> Option<(u8, Reverse<usize>)> {
    let path = path.to_lowercase();
    let name = path.rsplit('/').next().unwrap_or(&path);
    let rank = if name.starts_with(word) {
        3
    } else if name.contains(word) {
        2
    } else if path.contains(word) {
        1
    } else {
        return None;
    };
    Some((rank, Reverse(path.len())))
}

impl App {
    fn mentioned(&self) -> Option<(usize, &str)> {
        let draft = self.draft();
        let found = word_at(&draft.text, draft.focus).filter(|_| draft.anchor == draft.focus)?;
        (self.mentions.closed != Some(found.0)).then_some(found)
    }

    fn mention_place(&self) -> Option<TerminalPlace> {
        match self.open {
            Some(thread) => Some(TerminalPlace::Thread { thread }),
            None => self.project().map(|project| TerminalPlace::Project { project }),
        }
    }

    pub fn can_mention(&self) -> bool {
        self.mention_place().is_some()
    }

    pub fn mentionable(&mut self, place: TerminalPlace, paths: Vec<String>) {
        if self.mention_place() == Some(place) {
            self.mentions.of = Some(place);
            self.mentions.paths = paths;
        }
    }

    fn named_files(&self) -> Vec<&str> {
        let Some((_, word)) = self.mentioned() else { return Vec::new() };
        if self.mentions.of.is_none() || self.mentions.of != self.mention_place() {
            return Vec::new();
        }
        let word = word.to_lowercase();
        let paths = self.mentions.paths.iter().map(String::as_str);
        let mut found: Vec<_> = paths.filter_map(|it| Some((fits(it, &word)?, it))).collect();
        found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
        found.into_iter().take(MOST).map(|it| it.1).collect()
    }

    fn mention_line(&self) -> usize {
        let word = self.mentioned().map_or("", |it| it.1);
        if self.mentions.word == word { self.mentions.line } else { 0 }
    }

    /// While files are offered, the arrows, Enter and Tab belong to them.
    pub fn mention_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        if let Key::Text(typed) = &key.key
            && typed.as_str() == "@"
        {
            self.mentions.closed = None;
            if let (Some(place), Some(link)) = (self.mention_place(), &self.link) {
                link.mentionable(place);
            }
        }
        let files = self.named_files();
        let Some(last) = files.len().checked_sub(1) else { return false };
        let line = self.mention_line().min(last);
        match key.key {
            Key::Up | Key::Down => {
                let line = if key.key == Key::Up { line.saturating_sub(1) } else { (line + 1).min(last) };
                self.mentions.word = self.mentioned().map(|it| it.1.to_owned()).unwrap_or_default();
                self.mentions.line = line;
                tx.scroll_into_view(line_key(line));
            }
            Key::Enter | Key::Tab if !key.mods.shift => {
                let path = files[line].to_owned();
                self.mention(&path);
            }
            Key::Escape => self.mentions.closed = self.mentioned().map(|it| it.0),
            _ => return false,
        }
        true
    }

    /// Puts the path where the word was. With a space in it, it needs quotes.
    fn mention(&mut self, path: &str) {
        let Some(start) = self.mentioned().map(|it| it.0) else { return };
        let named = if path.contains(' ') { format!("@\"{path}\" ") } else { format!("@{path} ") };
        let draft = self.draft_mut();
        draft.anchor = start;
        draft.insert(&named);
        self.mentions.line = 0;
    }
}

fn line_key(line: usize) -> String {
    format!("mention-{line}")
}

/// The list, for above the text in the same frame. `None` if nothing fits.
pub fn list(app: &App, look: &Look) -> Option<El> {
    let theme = &look.theme;
    let files = app.named_files();
    let pointed = app.mention_line().min(files.len().checked_sub(1)?);
    let height = size::ROW * files.len().min(LINES) as f32;
    let lines = files.into_iter().enumerate().map(|(at, path)| {
        let taken = path.to_owned();
        let line = row()
            .key(line_key(at))
            .w_full()
            .h(size::ROW)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .radius(6.0)
            .hover(theme.pointed)
            .cursor(Cursor::Pointer)
            .role("option")
            .label(path.to_owned())
            .a11y_selected(at == pointed)
            .child(icon(&icons::FILE_TEXT, 14.0).key("sign").color(theme.muted).a11y_hidden())
            .children(file_name(look, path))
            .on_press(move |app: &mut App| app.mention(&taken));
        if at == pointed { line.fill(theme.pointed) } else { line }
    });
    let lines = col()
        .key("lines")
        .w_full()
        .h(height)
        .role("listbox")
        .label(look.texts.files_to_name)
        .scroll(ScrollSpec::default())
        .children(lines);
    Some(col().key("mentions").w_full().px(4.0).py(4.0).child(lines))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_word_at_the_caret_starts_at_its_sign() {
        assert_eq!(word_at("look at @src/ma", 15), Some((8, "src/ma")));
        assert_eq!(word_at("look at @src/ma now", 12), Some((8, "src")));
        assert_eq!(word_at("grüße\u{a0}@a", 10), Some((9, "")));
        assert_eq!(word_at("someone@example.org", 10), None);
        assert_eq!(word_at("@a b", 4), None);
    }

    #[test]
    fn a_name_fits_better_than_a_folder() {
        let best = |word: &str| {
            let paths = ["main/readme.md", "src/domain.rs", "src/log/main.rs", "src/main.rs"];
            let mut found: Vec<_> = paths.iter().filter_map(|it| Some((fits(it, word)?, *it))).collect();
            found.sort_by_key(|it| Reverse(it.0));
            found.into_iter().map(|it| it.1).collect::<Vec<_>>()
        };
        assert_eq!(best("main"), ["src/main.rs", "src/log/main.rs", "src/domain.rs", "main/readme.md"]);
        assert!(best("other").is_empty());
    }
}
