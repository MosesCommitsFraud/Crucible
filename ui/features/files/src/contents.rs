//! Looks for words in all files. The daemon reads them, so the hits arrive a little later.

use crucible_kit::{Look, file_name, placeholder};
use crucible_proto::{Found, FoundLine, Strictly};
use crucible_theme::{font, size};
use rune::{Cursor, El, ScrollSpec, TextDecoration, TextStyle, Tx, col, row, text};
use rune_kit::search::{Fold, FoldScratch, FoldSearcher};

use crate::Browser;
use crate::view::{Access, NAMES};

#[derive(Default)]
pub(crate) struct Contents {
    /// Looks for words in the files and not in their names.
    pub on: bool,
    /// Whether an answer is on its way.
    asked: bool,
    /// What counts as the same words.
    pub how: Strictly,
    /// For which words, and where they are.
    found: Option<(String, Strictly, Found)>,
    /// The files may be others since then.
    moved: bool,
}

impl Browser {
    /// Goes to the field that looks for words in all files.
    pub fn find_contents(&mut self, tx: &mut Tx) {
        (self.contents.on, self.habits.alone) = (true, false);
        tx.focus_when_shown(NAMES, tx.focus_visible());
    }

    /// As if the user had typed this.
    pub fn look_everywhere(&mut self, words: &str) {
        self.contents.on = true;
        self.search = rune::TextEdit::new(words);
    }

    /// The words to look for now, and how. After this, nothing is wanted until they were [found](Self::found).
    pub fn wanted(&mut self) -> Option<(String, Strictly)> {
        let contents = &mut self.contents;
        let words = self.search.text.trim();
        if !contents.on || contents.asked {
            return None;
        }
        if words.is_empty() {
            contents.found = None;
            return None;
        }
        let known = contents.found.as_ref().is_some_and(|it| it.0 == words && it.1 == contents.how);
        if known && !contents.moved {
            return None;
        }
        (contents.asked, contents.moved) = (true, false);
        Some((words.to_owned(), contents.how))
    }

    pub fn found(&mut self, words: String, how: Strictly, found: Found) {
        self.contents.asked = false;
        self.contents.found = Some((words, how, found));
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

/// The buttons in the field that say what counts as the same words.
pub(crate) fn options<S: 'static>(browser: &Browser, look: &Look, access: Access<S>) -> El {
    let (t, texts, paint) = (&look.theme.t, look.texts, look.theme.segmented());
    let mono = TextStyle { size: 12.0, line_height: 16.0, ..look.theme.fonts.code };
    let option =
        |key: &'static str, sign: &'static str, name: &'static str, of: fn(&mut Strictly) -> &mut bool| {
            let on = *of(&mut browser.contents.how.clone());
            let ink = if on { paint.active_ink } else { paint.inactive_ink };
            let sign = text(sign).key("sign").font(mono).color(ink).group_color(t.foreground);
            let lined = key == "whole";
            let sign = if lined { sign.text_decoration(TextDecoration::underline(0..2)) } else { sign };
            let button = row()
                .key(key)
                .h(size::TARGET)
                .min_w(size::TARGET)
                .px(4.0)
                .center()
                .radius(6.0)
                .cursor(Cursor::Pointer)
                .role("switch")
                .label(name)
                .help(name)
                .checked(on)
                .focusable(true)
                .focus_ring(2.0, -2.0, look.focus)
                .hover_group()
                .child(sign)
                .on_press(move |state: &mut S, _: &mut Tx| {
                    let how = of(&mut (access.write)(state).contents.how);
                    *how = !*how;
                    (access.search)(state);
                });
            if on { button.fill(paint.indicator_fill) } else { button.hover(t.input.alpha(t.input.a * 0.32)) }
        };
    row()
        .key("options")
        .padding(1.0)
        .gap(2.0)
        .radius(8.0)
        .fill(t.muted.alpha(t.muted.a * 0.3))
        .border(1.0, t.border)
        .child(option("case", "Aa", texts.match_case, |it| &mut it.case))
        .child(option("whole", "ab", texts.match_whole, |it| &mut it.whole))
        .child(option("pattern", ".*", texts.match_pattern, |it| &mut it.pattern))
}

/// How much was found, or why nothing.
fn status(found: &Found, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (said, ink) = if found.invalid {
        (texts.invalid_pattern.to_owned(), t.destructive)
    } else {
        let (lines, files) = (found.lines.len(), found.lines.chunk_by(|a, b| a.path == b.path).count());
        let mut results = (texts.results_count)(lines);
        if found.cut {
            results = results.replacen(&lines.to_string(), &format!("{lines}+"), 1);
        }
        let said = texts.results_in.replacen("{}", &results, 1);
        (said.replacen("{}", &(texts.files_changed_in)(files), 1), t.muted_foreground)
    };
    row()
        .key("status")
        .w_full()
        .h(36.0)
        .px(12.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .role("status")
        .child(text(said).key("said").font(font::SMALL).color(ink).truncate())
}

pub(crate) fn found<S: 'static>(browser: &Browser, look: &Look, access: Access<S>) -> El {
    let Some((words, _, found)) = &browser.contents.found else {
        return placeholder(look, look.texts.type_to_search);
    };
    let all = col().key("list").w_full().grow(1.0).min_h(0.0).child(status(found, look));
    if found.lines.is_empty() {
        return all.child(placeholder(look, look.texts.no_results));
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
    all.child(hits)
}

/// A line of a file, which leads there.
fn line<S: 'static>(hit: &FoundLine, words: &FoldSearcher, look: &Look, access: Access<S>) -> El {
    let theme = &look.theme;
    // An older daemon does not say where they are.
    let marks = if hit.marks.is_empty() {
        words.find(&hit.text, &mut FoldScratch::default())
    } else {
        hit.marks.iter().filter(|it| hit.text.get((*it).clone()).is_some()).cloned().collect()
    };
    let code = text(hit.text.clone())
        .key("code")
        .font(theme.fonts.code)
        .color(theme.text)
        .truncate()
        .shrink()
        .text_highlights(marks.into_iter().map(|it| theme.found.highlight(it, false)));
    let (path, number) = (hit.path.clone(), hit.line);
    row()
        .key(format!("line-{number}"))
        .w_full()
        .h(size::ROW)
        .px(6.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover(theme.calm.rest)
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
        let any = Strictly::default();
        let words = |browser: &mut Browser| browser.wanted().map(|it| it.0);
        let mut browser = Browser { search: rune::TextEdit::new("one"), ..Browser::default() };
        assert_eq!(browser.wanted(), None, "only names are looked for");
        browser.look_everywhere(" one ");
        assert_eq!(words(&mut browser).as_deref(), Some("one"));
        browser.look_everywhere("one two");
        assert_eq!(browser.wanted(), None);
        browser.found("one".into(), any, Found::default());
        assert_eq!(words(&mut browser).as_deref(), Some("one two"));
        browser.found("one two".into(), any, Found::default());
        assert_eq!(browser.wanted(), None);
        browser.contents_moved();
        assert_eq!(words(&mut browser).as_deref(), Some("one two"));
        browser.found("one two".into(), any, Found::default());
        browser.contents.how.whole = true;
        assert!(browser.wanted().is_some_and(|it| it.1.whole));
        browser.found("one two".into(), browser.contents.how, Found::default());
        browser.look_everywhere("");
        assert_eq!(browser.wanted(), None);
        assert!(browser.contents.found.is_none());
    }
}
