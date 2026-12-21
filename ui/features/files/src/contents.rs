//! Looks for words in all files. The daemon reads them, so the hits arrive a little later.

use crucible_kit::{Look, file_name, icon_button, placeholder};
use crucible_proto::{Found, FoundLine};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, ScrollSpec, Tx, col, row, text};
use rune_kit::search::{Fold, FoldScratch, FoldSearcher};

use crate::Browser;
use crate::view::{Access, BOTH_FROM, NAMES, more};

#[derive(Default)]
pub(crate) struct Contents {
    /// Looks for words in the files and not in their names.
    pub on: bool,
    /// Whether an answer is on its way.
    asked: bool,
    /// For which words, and where they are.
    found: Option<(String, Found)>,
    /// The files may be others since then.
    moved: bool,
}

impl Browser {
    /// Goes to the field that looks for words in all files. Without much room, it takes the place of the file.
    pub fn find_contents(&mut self, room: f32, tx: &mut Tx) {
        self.contents.on = true;
        if room < BOTH_FROM {
            self.close();
        }
        tx.focus_when_shown(NAMES, true);
    }

    /// As if the user had typed this.
    pub fn look_everywhere(&mut self, words: &str) {
        self.contents.on = true;
        self.search = rune::TextEdit::new(words);
    }

    /// The words to look for now. After this, nothing is wanted until they were [found](Self::found).
    pub fn wanted(&mut self) -> Option<String> {
        let contents = &mut self.contents;
        let words = self.search.text.trim();
        if !contents.on || contents.asked {
            return None;
        }
        if words.is_empty() {
            contents.found = None;
            return None;
        }
        let known = contents.found.as_ref().is_some_and(|it| it.0 == words);
        if known && !contents.moved {
            return None;
        }
        (contents.asked, contents.moved) = (true, false);
        Some(words.to_owned())
    }

    pub fn found(&mut self, words: String, found: Found) {
        self.contents.asked = false;
        self.contents.found = Some((words, found));
    }

    /// The answer will not come any more.
    pub fn contents_lost(&mut self) {
        (self.contents.asked, self.contents.moved) = (false, true);
    }

    /// Files were changed, so the words may be elsewhere now.
    pub fn contents_moved(&mut self) {
        self.contents.moved = true;
    }
}

/// Turns from the names of the files to what is in them and back.
pub(crate) fn switch<S: 'static>(on: bool, look: &Look, access: Access<S>) -> El {
    let button = icon_button(look, &icons::FILE_TEXT, look.texts.find_contents).key("contents").checked(on);
    let button = if on { button.fill(look.theme.raised) } else { button };
    button.on_press(move |state: &mut S, tx: &mut Tx| {
        let browser = (access.write)(state);
        browser.contents.on = !on;
        browser.plant();
        (access.search)(state);
        tx.focus(NAMES, true);
    })
}

pub(crate) fn found<S: 'static>(browser: &Browser, look: &Look, access: Access<S>) -> El {
    let Some((words, found)) = &browser.contents.found else { return col().key("hits").w_full().grow(1.0) };
    if found.lines.is_empty() {
        return placeholder(look, look.texts.nothing_found);
    }
    let words = FoldSearcher::new(Fold::default(), words);
    let files = found.lines.chunk_by(|a, b| a.path == b.path).map(|lines| {
        let name = row()
            .key("file-name")
            .w_full()
            .h(size::ROW)
            .px(6.0)
            .gap(8.0)
            .center_y()
            .children(file_name(look, &lines[0].path));
        // A slash would look like two keys.
        let key = format!("in-{}", lines[0].path.replace('/', ":"));
        col().key(key).w_full().child(name).children(lines.iter().map(|it| line(it, &words, look, access)))
    });
    let hits = col()
        .key("hits")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(6.0)
        .pb(8.0)
        .gap(4.0)
        .scroll(ScrollSpec::default())
        .children(files);
    let more = found.cut.then(|| more(look, look.texts.found_cut));
    col().key("list").w_full().grow(1.0).min_h(0.0).child(hits).children(more)
}

/// A line of a file, which leads there.
fn line<S: 'static>(hit: &FoundLine, words: &FoldSearcher, look: &Look, access: Access<S>) -> El {
    let theme = &look.theme;
    let marks = words.find(&hit.text, &mut FoldScratch::default());
    let code = text(hit.text.clone())
        .key("code")
        .font(theme.fonts.code)
        .color(theme.text)
        .truncate()
        .shrink()
        .text_highlights(marks.into_iter().map(|it| theme.kit.find_highlight(it, false)));
    let (path, number) = (hit.path.clone(), hit.line);
    row()
        .key(format!("line-{number}"))
        .w_full()
        .h(size::ROW)
        .px(6.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover(theme.raised)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{path}:{number}"))
        .focusable(true)
        .child(
            row()
                .w(34.0)
                .justify_end()
                .child(text(number.to_string()).key("number").font(font::CODE).color(theme.muted)),
        )
        .child(code)
        .on_press(move |state: &mut S, tx: &mut Tx| (access.open)(state, &path, Some(number), tx))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_search_runs_at_a_time_and_the_last_words_count() {
        let mut browser = Browser { search: rune::TextEdit::new("one"), ..Browser::default() };
        assert_eq!(browser.wanted(), None, "only names are looked for");
        browser.look_everywhere(" one ");
        assert_eq!(browser.wanted().as_deref(), Some("one"));
        browser.look_everywhere("one two");
        assert_eq!(browser.wanted(), None);
        browser.found("one".into(), Found::default());
        assert_eq!(browser.wanted().as_deref(), Some("one two"));
        browser.found("one two".into(), Found::default());
        assert_eq!(browser.wanted(), None);
        browser.contents_moved();
        assert_eq!(browser.wanted().as_deref(), Some("one two"));
        browser.found("one two".into(), Found::default());
        browser.look_everywhere("");
        assert_eq!(browser.wanted(), None);
        assert!(browser.contents.found.is_none());
    }
}
