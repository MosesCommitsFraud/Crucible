//! The files of a thread: all of them as a tree, and one to look at and change a little.

mod bar;
mod browse;
mod contents;
mod crumbs;
mod find;
mod habits;
mod image;
mod manage;
mod notebook;
mod page;
mod prose;
mod saving;
mod table;
mod view;

use std::collections::{BTreeMap, BTreeSet};

use crucible_proto::{Content, Failure, FileQuote, Files};
use rune::{TextEdit, Tx};
use rune_kit::{FileNode, FileTree, MenuState, TreeModel};
use serde::{Deserialize, Serialize};

pub use browse::Dragged;
pub use crumbs::is_outside;
pub use habits::Habits;
pub use manage::Change;
pub use page::place;
pub use prose::unescaped;
pub use view::{Access, Programs, browser};

/// The text of the open file.
pub const CODE: &str = "file-text";

/// Something typed into a file and not saved.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edit {
    pub text: String,
    /// What the file was like when it was read.
    pub version: String,
    /// What is on its way to the file. Whoever starts again does not get an answer to that any more.
    #[serde(skip)]
    pub saving: Option<String>,
}

/// A file that the daemon should write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Save {
    pub path: String,
    pub text: String,
    pub version: String,
}

/// The files of the open thread and what the user did with them.
#[derive(Default)]
pub struct Browser {
    files: Option<Files>,
    /// Why they could not be listed the last time.
    unlisted: Option<Failure>,
    tree: TreeModel<FileNode<()>>,
    search: TextEdit,
    open: Option<String>,
    /// The folder that is gone to, while no file is open.
    folder: Option<String>,
    /// The way in the bar, which may go further in than what is shown.
    trail: String,
    menus: crumbs::Menus,
    /// The open one, and all others with something that is not saved.
    texts: BTreeMap<String, Text>,
    /// Why the open one is not shown.
    other: Option<Other>,
    /// The file was opened at one of its lines.
    at_line: bool,
    /// How the open one is looked at, if it is an image.
    sight: image::Sight,
    /// The open one as a table.
    table: table::Kept,
    /// The open one as a notebook.
    notebook: notebook::Kept,
    /// The line to go to as soon as the file is there.
    line: Option<usize>,
    menu: MenuState,
    /// What the user looks for in the open file.
    finding: Option<find::Finding>,
    /// Escape was pressed in the text, so the next Tab leaves it and indents nothing.
    leaving: bool,
    contents: contents::Contents,
    managing: manage::Menu,
    habits: Habits,
    /// Whether lines are wrapped here, once the user said so.
    wrap: Option<bool>,
    /// Until when a sign says that something was copied.
    copied: Option<f64>,
    marking: Marking,
    /// When something was typed last that is not on its way to its file.
    typed: Option<f64>,
}

/// Whether something can be done with what is marked.
#[derive(Clone, Copy, Default, PartialEq)]
enum Marking {
    #[default]
    Done,
    /// It may go on until then.
    Going(f64),
    /// The user does not want to.
    Dismissed,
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

    /// Another one whenever the words are others. A text that was read anew counts its revisions from the
    /// beginning, so they alone do not tell.
    fn mark(&self) -> String {
        format!("{}-{}", self.version, self.edit.content_revision())
    }
}

impl Browser {
    /// Forgets the files, but not how the user likes to see them.
    pub fn clear(&mut self) {
        *self = Self { habits: self.habits, ..Self::default() };
    }

    /// Folders that are open stay open.
    pub fn list(&mut self, files: Files) {
        self.unlisted = None;
        if self.files.as_ref() != Some(&files) {
            self.files = Some(files);
            // A name that is being written would be lost.
            if self.tree.editing().is_none() {
                self.plant();
            }
        }
    }

    /// They could not be listed. What was known before stays in sight.
    pub fn not_listed(&mut self, failure: Failure) {
        self.unlisted = Some(failure);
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

    /// The lines of the open file in which something is marked, once the user is done with that.
    pub fn marked(&self) -> Option<FileQuote> {
        let done = self.marking == Marking::Done;
        self.quote().filter(|_| done && self.finding.is_none() && !self.is_rendered())
    }

    fn quote(&self) -> Option<FileQuote> {
        let (path, page) = (self.open.as_ref()?, self.page()?);
        let (written, marked) = (&page.edit.text, page.edit.selected());
        // Whoever marks whole lines does not mean the empty ones around them.
        let text = marked.trim();
        if text.is_empty() {
            return None;
        }
        let start = page.edit.anchor.min(page.edit.focus) + marked.len() - marked.trim_start().len();
        let from = written[..start].rfind('\n').map_or(0, |it| it + 1);
        let end = start + text.len();
        let to = written[end..].find('\n').map_or(written.len(), |it| end + it);
        let first = 1 + written[..from].matches('\n').count();
        let text = written[from..to].trim_end();
        let lines = (first, first + text.matches('\n').count());
        Some(FileQuote { path: path.clone(), lines, text: text.to_owned() })
    }

    /// Nothing is marked any more.
    pub fn unmark(&mut self) {
        if let Some(page) = self.page_mut() {
            let at = page.edit.focus;
            page.edit.set_selection(at, at);
        }
    }

    /// The path of the open file.
    pub fn opened(&self) -> Option<&str> {
        self.open.as_deref()
    }

    /// Whether the open file may be changed here.
    pub(crate) fn may_write(&self) -> bool {
        !self.open.as_deref().is_some_and(is_outside)
    }

    /// The text of the open file, once it was read.
    pub fn opened_text(&self) -> Option<&str> {
        Some(self.texts.get(self.open.as_ref()?)?.edit.text.as_str())
    }

    /// Shows a file, at this line counted from 1. It has to be read after this.
    pub fn open(&mut self, path: &str, line: Option<usize>, tx: &mut Tx) {
        self.close();
        (self.open, self.folder) = (Some(path.to_owned()), None);
        self.trail = path.to_owned();
        self.close_menus();
        (self.line, self.at_line) = (line, line.is_some());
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
        (self.folder, self.copied) = (None, None);
        self.finding = None;
        self.sight.forget();
        self.notebook.forget();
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
                    None if open => self.texts.entry(path.to_owned()).or_insert_with(|| {
                        let mut edit = TextEdit::new(text.clone());
                        edit.set_caret(0);
                        Text { edit, saved: Some(text.clone()), ..Text::default() }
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

    #[test]
    fn a_table_that_was_changed_on_disk_shows_the_new_one() {
        let mut browser = opened("a\n1");
        let shown = |browser: &Browser| {
            let page = &browser.texts["a"];
            browser.table.of("a", &page.mark(), &page.edit.text, ',')
        };
        let first = shown(&browser);
        assert!(std::rc::Rc::ptr_eq(&first, &shown(&browser)));
        browser.read("a", text("a\n2", "2"));
        assert_eq!(*shown(&browser), *table::Kept::default().of("a", "", "a\n2", ','));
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
        assert_eq!(quote(1, 2), Some(((1, 1), "one".to_owned())));
        // Whole lines, from either side, and without the empty ones around them.
        assert_eq!(quote(17, 3), Some(((3, 4), "  two\nthree".to_owned())));
        assert_eq!(quote(9, 13), Some(((3, 4), "  two\nthree".to_owned())));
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
        assert_eq!(browser.save(), []);
        assert_eq!(shown(&browser), "one\ntwo\n");
        write(&mut browser, "one\n2\n");
        let save = Save { path: "a".into(), text: "one\r\n2\r\n".into(), version: "1".into() };
        assert_eq!(browser.save(), [save]);
        assert_eq!(browser.save(), [], "it is on its way");
        browser.saved("a", Some(&"2".into()));
        assert!(browser.edits().is_empty() && browser.save().is_empty());
        // Nothing is lost if it did not work.
        write(&mut browser, "3");
        browser.save();
        browser.saved("a", None);
        assert_eq!(browser.edits()["a"], Edit { text: "3".into(), version: "2".into(), saving: None });
    }

    #[test]
    fn an_answer_that_comes_after_the_user_left_takes_only_what_was_written() {
        let left = |words: &str| {
            let mut browser = opened("one");
            write(&mut browser, "two");
            assert_eq!(browser.save().len(), 1);
            write(&mut browser, words);
            browser.edits()
        };
        let version = String::from("2");
        assert!(left("two").get_mut("a").unwrap().written(Some(&version)));
        // Typed since then, or not written at all.
        for (words, answer, known) in
            [("three", Some(&version), "2"), ("one", Some(&version), "2"), ("two", None, "1")]
        {
            let mut edits = left(words);
            let edit = edits.get_mut("a").unwrap();
            assert!(!edit.written(answer));
            assert_eq!((edit.text.as_str(), edit.version.as_str(), &edit.saving), (words, known, &None));
        }
        // Whoever is back before the answer is not told that somebody else changed the file.
        for (words, unsaved) in [("two", 0), ("three", 1)] {
            let mut browser = Browser::default();
            browser.set_edits(left(words));
            browser.open("a", None, &mut Tx::default());
            browser.read("a", text("two", "2"));
            browser.saved("a", Some(&version));
            browser.read("a", text("two", "2"));
            assert!(browser.texts["a"].newer.is_none());
            assert_eq!((shown(&browser), browser.edits().len()), (words, unsaved));
        }
    }

    #[test]
    fn nobody_writes_over_the_other() {
        // Without changes here, the file is followed.
        let mut browser = opened("one");
        browser.read("a", text("two", "2"));
        assert_eq!((shown(&browser), browser.edits().len()), ("two", 0));

        write(&mut browser, "mine");
        browser.read("a", text("theirs", "3"));
        assert_eq!(browser.save(), []);
        assert_eq!(shown(&browser), "mine");
        browser.settle(true, &mut Tx::default());
        assert_eq!(browser.save().pop().map(|it| (it.text, it.version)), Some(("mine".into(), "3".into())));
        browser.saved("a", None);
        browser.read("a", text("theirs again", "4"));
        browser.settle(false, &mut Tx::default());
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
            assert_eq!(browser.save(), [], "it is not known yet what is in the file");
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
