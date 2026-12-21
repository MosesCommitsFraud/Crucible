//! The files of a thread: all of them as a tree, and one to look at and change a little.

mod contents;
mod find;
mod manage;
mod view;

use std::collections::{BTreeMap, BTreeSet};

use crucible_proto::{Content, Failure, Files};
use rune::{TextEdit, Tx};
use rune_kit::{FileNode, FileTree, MenuState, TreeModel};
use serde::{Deserialize, Serialize};

pub use manage::Change;
pub use view::{Access, browser};

const CODE: &str = "file-text";

/// Something typed into a file and not saved.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edit {
    pub text: String,
    /// What the file was like when it was read.
    pub version: String,
}

/// A file that the daemon should write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Save {
    pub path: String,
    pub text: String,
    pub version: String,
}

/// A part of a file that the user wants to say something about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quote {
    pub path: String,
    /// The first and the last one, counted from 1.
    pub lines: (usize, usize),
    pub text: String,
}

/// The files of the open thread and what the user did with them.
#[derive(Default)]
pub struct Browser {
    files: Option<Files>,
    tree: TreeModel<FileNode<()>>,
    search: TextEdit,
    open: Option<String>,
    /// The open one, and all others with something that is not saved.
    texts: BTreeMap<String, Text>,
    /// Why the open one is not shown.
    other: Option<Other>,
    /// The line to go to as soon as the file is there.
    line: Option<usize>,
    menu: MenuState,
    /// What the user looks for in the open file.
    finding: Option<find::Finding>,
    /// Escape was pressed in the text, so the next Tab leaves it and indents nothing.
    leaving: bool,
    contents: contents::Contents,
    managing: manage::Menu,
    /// Markdown is shown as it reads, and not as text.
    pub rendered: bool,
}

enum Other {
    /// With its version, in case it is an image.
    Binary(String),
    Large(String),
    Failed(Failure),
}

#[derive(Default)]
struct Text {
    edit: TextEdit,
    /// As it is in the file. `None` until that is known.
    saved: Option<String>,
    version: String,
    /// Lines end like on Windows.
    crlf: bool,
    /// Someone else changed the file while something here was not saved.
    newer: Option<(String, String)>,
    /// What is on its way to the file.
    saving: Option<String>,
}

impl Text {
    fn changed(&self) -> bool {
        self.saved.as_ref() != Some(&self.edit.text)
    }
}

impl Browser {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Folders that are open stay open.
    pub fn list(&mut self, files: Files) {
        if self.files.as_ref() != Some(&files) {
            self.files = Some(files);
            // A name that is being written would be lost.
            if self.tree.editing().is_none() {
                self.plant();
            }
        }
    }

    fn plant(&mut self) {
        let Some(files) = &self.files else { return };
        let words: Vec<_> = self.search.text.split_whitespace().map(str::to_lowercase).collect();
        let found: Vec<_> = files
            .paths
            .iter()
            .filter(|path| {
                let path = path.to_lowercase();
                words.iter().all(|word| path.contains(word))
            })
            .collect();
        let mut tree = FileTree::new().build(found.iter().map(|it| (it.as_str(), ())));
        let folders: BTreeSet<&str> =
            found.iter().flat_map(|path| path.match_indices('/').map(|(at, _)| &path[..at])).collect();
        for folder in folders {
            if !words.is_empty() || self.tree.is_expanded(folder) {
                tree.set_expanded(folder, true);
            }
        }
        if let Some(open) = self.open.as_deref().filter(|it| tree.contains(it)) {
            tree.select(open);
        }
        self.tree = tree;
    }

    /// The only file whose path ends like this, if it is not one itself.
    pub fn named(&self, end: &str) -> Option<&str> {
        let paths = || self.files.iter().flat_map(|it| &it.paths);
        if paths().any(|it| it == end) {
            return None;
        }
        let mut found = paths().filter(|it| it.strip_suffix(end).is_some_and(|it| it.ends_with('/')));
        found.next().filter(|_| found.next().is_none()).map(String::as_str)
    }

    fn page(&self) -> Option<&Text> {
        self.texts.get(self.open.as_ref()?)
    }

    fn page_mut(&mut self) -> Option<&mut Text> {
        self.texts.get_mut(self.open.as_ref()?)
    }

    /// What is marked in the open file.
    fn quote(&self) -> Option<Quote> {
        let (path, page) = (self.open.as_ref()?, self.page()?);
        let marked = page.edit.selected();
        // Whoever marks whole lines does not mean the one after them.
        let text = marked.trim_end();
        if text.trim().is_empty() {
            return None;
        }
        let breaks = |it: &str| it.matches('\n').count();
        let blank = &text[..text.len() - text.trim_start().len()];
        let start = page.edit.anchor.min(page.edit.focus);
        let first = 1 + breaks(&page.edit.text[..start]) + breaks(blank);
        let text = &text[blank.rfind('\n').map_or(0, |it| it + 1)..];
        Some(Quote { path: path.clone(), lines: (first, first + breaks(text)), text: text.to_owned() })
    }

    /// The path of the open file.
    pub fn opened(&self) -> Option<&str> {
        self.open.as_deref()
    }

    /// The text of the open file, once it was read.
    pub fn opened_text(&self) -> Option<&str> {
        Some(self.texts.get(self.open.as_ref()?)?.edit.text.as_str())
    }

    /// Shows a file, at this line counted from 1. It has to be read after this.
    pub fn open(&mut self, path: &str, line: Option<usize>, tx: &mut Tx) {
        self.close();
        self.open = Some(path.to_owned());
        self.line = line;
        self.tree.reveal(path, tx);
        self.go_to_line();
        self.look();
        if line.is_some() {
            tx.focus_when_shown(CODE, false);
        }
    }

    /// Back to the tree. What is not saved is kept.
    pub fn close(&mut self) {
        (self.open, self.other, self.line) = (None, None, None);
        self.finding = None;
        self.texts.retain(|_, it| it.changed() || it.saving.is_some());
        self.tree.clear_selection();
    }

    /// What is in a file now.
    pub fn read(&mut self, path: &str, content: Result<Content, Failure>) {
        let open = self.open.as_deref() == Some(path);
        let known = self.texts.get_mut(path);
        if known.as_ref().is_some_and(|it| it.saving.is_some()) {
            // It may be older than what is being written.
            return;
        }
        let other = match content {
            Ok(Content::Text { text, version }) => {
                let (text, crlf) = unix(text);
                let page = match known {
                    Some(page) => page,
                    None if open => self.texts.entry(path.to_owned()).or_insert_with(|| Text {
                        edit: TextEdit::new(text.clone()),
                        saved: Some(text.clone()),
                        ..Text::default()
                    }),
                    None => return,
                };
                page.take(text, version, crlf);
                if open {
                    self.other = None;
                    self.go_to_line();
                    self.look();
                } else {
                    self.texts.retain(|_, it| it.changed() || it.saving.is_some());
                }
                return;
            }
            Ok(Content::Binary { version, .. }) => Other::Binary(version),
            Ok(Content::Large { version, .. }) => Other::Large(version),
            Err(failure) => Other::Failed(failure),
        };
        if known.is_some_and(|it| it.changed()) {
            // The user still needs what they wrote.
            return;
        }
        self.texts.remove(path);
        if open {
            self.other = Some(other);
        }
    }

    fn go_to_line(&mut self) {
        let Some(page) = self.open.as_ref().and_then(|it| self.texts.get_mut(it)) else { return };
        if let Some(line) = self.line.take() {
            let breaks = page.edit.text.match_indices('\n').map(|it| it.0 + 1);
            let start = std::iter::once(0).chain(breaks).take(line.max(1)).last().unwrap_or_default();
            page.edit.set_caret(start);
        }
    }

    /// The open file as it should be written, if there is anything to write.
    pub fn save(&mut self) -> Option<Save> {
        let path = self.open.clone()?;
        let page = self.texts.get_mut(&path)?;
        if !page.changed() || page.saved.is_none() || page.newer.is_some() || page.saving.is_some() {
            return None;
        }
        let text = page.edit.text.clone();
        page.saving = Some(text.clone());
        let text = if page.crlf { text.replace('\n', "\r\n") } else { text };
        Some(Save { path, text, version: page.version.clone() })
    }

    /// The daemon wrote a file and knows its version now, or could not. Either way, it has to be read again.
    pub fn saved(&mut self, path: &str, version: Option<&String>) {
        let Some(page) = self.texts.get_mut(path) else { return };
        let sent = page.saving.take();
        if let Some(version) = version {
            (page.saved, page.version) = (sent, version.clone());
        }
    }

    /// Decides between what is in the file and what is written here.
    fn settle(&mut self, mine: bool) {
        let Some(page) = self.open.as_ref().and_then(|it| self.texts.get_mut(it)) else { return };
        if let Some((text, version)) = page.newer.take() {
            if !mine {
                page.edit = TextEdit::new(text.clone());
            }
            (page.saved, page.version) = (Some(text), version);
        }
        self.look();
    }

    /// Everything that is not saved.
    pub fn edits(&self) -> BTreeMap<String, Edit> {
        let changed = self.texts.iter().filter(|it| it.1.changed());
        let edit = |it: &Text| Edit { text: it.edit.text.clone(), version: it.version.clone() };
        changed.map(|(path, it)| (path.clone(), edit(it))).collect()
    }

    /// Takes up what was not saved before.
    pub fn set_edits(&mut self, edits: BTreeMap<String, Edit>) {
        let text = |it: Edit| Text { edit: TextEdit::new(it.text), version: it.version, ..Text::default() };
        self.texts = edits.into_iter().map(|(path, it)| (path, text(it))).collect();
    }
}

impl Text {
    fn take(&mut self, text: String, version: String, crlf: bool) {
        self.crlf = crlf;
        if text == self.edit.text || version == self.version {
            self.newer = None;
        } else if self.changed() {
            self.newer = Some((text, version));
            return;
        } else {
            let caret = self.edit.focus;
            self.edit = TextEdit::new(text.clone());
            self.edit.set_caret(caret);
        }
        (self.saved, self.version) = (Some(text), version);
    }
}

/// Lines that end like on Unix, and whether all of them ended like on Windows. A mix stays as it is.
fn unix(text: String) -> (String, bool) {
    let windows = text.matches("\r\n").count();
    if windows > 0 && windows == text.matches('\n').count() {
        (text.replace("\r\n", "\n"), true)
    } else {
        (text, false)
    }
}

#[cfg(test)]
mod tests {
    use crucible_proto::Reason;

    use super::*;

    fn text(text: &str, version: &str) -> Result<Content, Failure> {
        Ok(Content::Text { text: text.into(), version: version.into() })
    }

    fn opened(words: &str) -> Browser {
        let mut browser = Browser::default();
        browser.open("a", None, &mut Tx::default());
        browser.read("a", text(words, "1"));
        browser
    }

    #[test]
    fn a_quote_knows_its_lines() {
        let mut browser = opened("one\n\n  two\nthree\n\nfour");
        let mut quote = |anchor, focus| {
            browser.page_mut().unwrap().edit.set_selection(anchor, focus);
            browser.quote().map(|it| (it.lines, it.text))
        };
        assert_eq!(quote(1, 2), Some(((1, 1), "n".to_owned())));
        // From either side, and without the empty lines around it.
        assert_eq!(quote(17, 3), Some(((3, 4), "  two\nthree".to_owned())));
        assert_eq!(quote(2, 2), None);
        assert_eq!(quote(3, 5), None);
    }

    fn shown(browser: &Browser) -> &str {
        &browser.texts["a"].edit.text
    }

    fn write(browser: &mut Browser, words: &str) {
        browser.texts.get_mut("a").unwrap().edit = TextEdit::new(words);
    }

    #[test]
    fn folders_stay_open_and_a_search_opens_those_it_finds() {
        let mut browser = Browser::default();
        let files =
            |paths: &[&str]| Files { paths: paths.iter().map(|it| (*it).into()).collect(), cut: false };
        browser.list(files(&["src/a/one.rs", "src/b.rs", "docs/x/two.md"]));
        browser.tree.set_expanded("src", true);
        browser.list(files(&["src/a/one.rs", "src/b.rs", "src/c.rs"]));
        assert!(browser.tree.is_expanded("src") && !browser.tree.is_expanded("src/a"));
        assert_eq!(
            (browser.named("b.rs"), browser.named("a/one.rs")),
            (Some("src/b.rs"), Some("src/a/one.rs"))
        );
        assert_eq!((browser.named("src/b.rs"), browser.named("ne.rs")), (None, None));
        browser.search = TextEdit::new("ONE src");
        browser.plant();
        assert!(browser.tree.contains("src/a/one.rs") && !browser.tree.contains("src/b.rs"));
        assert!(browser.tree.is_expanded("src/a"));
    }

    #[test]
    fn only_what_was_changed_is_saved_and_once() {
        let mut browser = opened("one\r\ntwo\r\n");
        assert_eq!(browser.save(), None);
        assert_eq!(shown(&browser), "one\ntwo\n");
        write(&mut browser, "one\n2\n");
        let save = Save { path: "a".into(), text: "one\r\n2\r\n".into(), version: "1".into() };
        assert_eq!(browser.save(), Some(save));
        assert_eq!(browser.save(), None, "it is on its way");
        browser.saved("a", Some(&"2".into()));
        assert!(browser.edits().is_empty() && browser.save().is_none());
        // Nothing is lost if it did not work.
        write(&mut browser, "3");
        browser.save();
        browser.saved("a", None);
        assert_eq!(browser.edits()["a"], Edit { text: "3".into(), version: "2".into() });
    }

    #[test]
    fn nobody_writes_over_the_other() {
        // Without changes here, the file is followed.
        let mut browser = opened("one");
        browser.read("a", text("two", "2"));
        assert_eq!((shown(&browser), browser.edits().len()), ("two", 0));

        write(&mut browser, "mine");
        browser.read("a", text("theirs", "3"));
        assert_eq!(browser.save(), None);
        assert_eq!(shown(&browser), "mine");
        browser.settle(true);
        assert_eq!(browser.save().map(|it| (it.text, it.version)), Some(("mine".into(), "3".into())));
        browser.saved("a", None);
        browser.read("a", text("theirs again", "4"));
        browser.settle(false);
        assert_eq!((shown(&browser), browser.edits().len()), ("theirs again", 0));
        // A file that is gone takes nothing with it.
        write(&mut browser, "mine");
        browser.read("a", Err(Reason::NoFile.into()));
        assert!(browser.other.is_none() && browser.edits().len() == 1);
    }

    #[test]
    fn edits_survive_another_file_and_another_window() {
        let mut browser = opened("one");
        write(&mut browser, "mine");
        browser.open("b", None, &mut Tx::default());
        browser.read("b", Ok(Content::Binary { bytes: 1, version: "1".into() }));
        assert!(matches!(browser.other, Some(Other::Binary(_))));
        let edits = browser.edits();

        for (version, newer) in [("1", false), ("2", true)] {
            let mut browser = Browser::default();
            browser.set_edits(edits.clone());
            browser.open("a", None, &mut Tx::default());
            assert_eq!(browser.save(), None, "it is not known yet what is in the file");
            browser.read("a", text("one", version));
            assert_eq!(shown(&browser), "mine");
            assert_eq!(browser.texts["a"].newer.is_some(), newer);
        }
    }

    #[test]
    fn a_line_is_where_the_caret_goes() {
        let mut browser = opened("one\ntwo\nthree");
        for (line, at) in [(1, 0), (2, 4), (3, 8), (9, 8), (0, 0)] {
            browser.open("a", Some(line), &mut Tx::default());
            browser.read("a", text("one\ntwo\nthree", "1"));
            assert_eq!(browser.texts["a"].edit.focus, at, "{line}");
        }
    }
}
