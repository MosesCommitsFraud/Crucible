//! Looks for words in the open file.

use std::ops::{Range, RangeInclusive};

use crucible_kit::Look;
use rune::{El, TextEdit, TextHighlight, Tx};
use rune_kit::search::{Fold, FoldScratch, FoldSearcher};
use rune_kit::{FindBar, FindBarAppearance};

use crate::view::Access;
use crate::{Browser, CODE};

const FIELD: &str = "find-in-file";
/// The hit the user is at, to scroll to it.
const HIT: &str = "hit";
/// So many hits are marked before and after the one the user is at. A single letter can have very many.
const AROUND: usize = 500;

/// What the user looks for and where it is.
#[derive(Default)]
pub(crate) struct Finding {
    field: TextEdit,
    hits: Vec<Range<usize>>,
    current: usize,
    /// Where the cursor was, so that the search starts there.
    from: usize,
}

impl Browser {
    /// Shows the field to look for something in the open file, or goes back to it. Without one, the user looks
    /// for a file.
    pub fn find(&mut self, tx: &mut Tx) {
        let Some(page) = self.page() else {
            return tx.focus_when_shown(crate::view::NAMES, tx.focus_visible());
        };
        let (from, marked) = (page.edit.focus.min(page.edit.anchor), page.edit.selected());
        let marked = Some(marked).filter(|it| !it.is_empty() && !it.contains('\n')).map(TextEdit::new);
        // What is found is marked in the text.
        self.at_line = true;
        let finding = self.finding.get_or_insert_default();
        finding.from = from;
        if let Some(marked) = marked {
            finding.field = marked;
            self.typed(tx);
        }
        tx.focus_when_shown(FIELD, tx.focus_visible());
    }

    /// As if the user had marked these lines of the open file.
    pub fn mark(&mut self, lines: RangeInclusive<usize>) {
        let Some(page) = self.page_mut() else { return };
        let mut ends = page.edit.text.match_indices('\n').map(|it| it.0);
        let start = lines.start().checked_sub(2).and_then(|it| ends.nth(it)).map_or(0, |it| it + 1);
        let end = ends.nth(lines.end() - lines.start()).unwrap_or(page.edit.text.len());
        page.edit.set_selection(start, end);
    }

    /// As if the user had typed this.
    pub fn look_for(&mut self, words: &str, tx: &mut Tx) {
        self.finding.get_or_insert_default().field = TextEdit::new(words);
        self.typed(tx);
    }

    /// Finds everything again after the words or the file are others.
    pub(crate) fn look(&mut self) {
        let text = self.open.as_ref().and_then(|it| self.texts.get(it)).map_or("", |it| &it.edit.text);
        let Some(finding) = &mut self.finding else { return };
        finding.hits =
            FoldSearcher::new(Fold::default(), &finding.field.text).find(text, &mut FoldScratch::default());
        finding.current = finding.current.min(finding.hits.len().saturating_sub(1));
    }

    fn typed(&mut self, tx: &mut Tx) {
        self.look();
        if let Some(finding) = &mut self.finding {
            finding.current = finding.hits.iter().position(|it| it.start >= finding.from).unwrap_or(0);
        }
        self.show_hit(tx);
    }

    fn step(&mut self, forward: bool, tx: &mut Tx) {
        if let Some(finding) = self.finding.as_mut().filter(|it| !it.hits.is_empty()) {
            let count = finding.hits.len();
            finding.current = (finding.current + if forward { 1 } else { count - 1 }) % count;
        }
        self.show_hit(tx);
    }

    fn show_hit(&self, tx: &mut Tx) {
        if self.finding.as_ref().is_some_and(|it| !it.hits.is_empty()) {
            tx.scroll_into_view(HIT);
        }
    }

    /// Goes on in the file where the search has led.
    fn stay(&mut self, tx: &mut Tx) {
        let hit = self.finding.take().and_then(|it| it.hits.into_iter().nth(it.current));
        let Some(page) = self.page_mut() else { return };
        if let Some(hit) = hit {
            page.edit.set_selection(hit.start, hit.end);
        }
        tx.focus(CODE, false);
    }

    /// What to mark in the file.
    pub(crate) fn marks(&self, look: &Look) -> Vec<TextHighlight> {
        let Some(finding) = &self.finding else { return Vec::new() };
        let first = finding.current.saturating_sub(AROUND);
        let near = finding.hits.iter().enumerate().skip(first).take(2 * AROUND);
        near.map(|(at, hit)| {
            let mark = look.theme.found.highlight(hit.clone(), at == finding.current);
            if at == finding.current { mark.key(HIT) } else { mark }
        })
        .collect()
    }
}

/// The field with the number of hits and ways to the others.
pub(crate) fn bar<S: 'static>(browser: &Browser, look: &Look, access: Access<S>) -> Option<El> {
    let (texts, finding) = (look.texts, browser.finding.as_ref()?);
    let (count, write) = (finding.hits.len(), access.write);
    let place = match count {
        _ if finding.field.text.is_empty() => String::new(),
        0 => texts.nothing_found.to_owned(),
        _ => format!("{} / {count}", finding.current + 1),
    };
    let bar = FindBar::new(&finding.field)
        .appearance(FindBarAppearance::Inline)
        .key("finding")
        .input_key(FIELD)
        .label(texts.find_in_file)
        .placeholder(texts.find_in_file)
        .previous_label(texts.previous_hit)
        .next_label(texts.next_hit)
        .close_label(texts.close)
        .matches(Some(finding.current), count)
        .status_text(place)
        .on_edit_opt(move |state: &mut S| write(state).finding.as_mut().map(|it| &mut it.field))
        .on_change(move |state: &mut S, tx: &mut Tx| write(state).typed(tx))
        .on_step(move |state: &mut S, forward, tx: &mut Tx| write(state).step(forward, tx))
        .on_close(move |state: &mut S, tx: &mut Tx| write(state).stay(tx))
        .build(&look.theme.kit);
    Some(bar)
}

#[cfg(test)]
mod tests {
    use crucible_proto::Content;

    use super::*;

    #[test]
    fn a_search_starts_at_the_cursor_and_goes_around() {
        let (mut browser, mut tx) = (Browser::default(), Tx::default());
        browser.open("a", None, &mut tx);
        let content = |text: &str, version: &str| {
            Ok(Content::Text { text: text.to_owned(), version: version.to_owned() })
        };
        browser.read("a", content("Log\nlog\nno\nLOG\n", "1"));
        browser.page_mut().unwrap().edit.set_caret(4);
        browser.find(&mut tx);
        let place = |browser: &Browser| {
            let finding = browser.finding.as_ref().unwrap();
            (finding.current, finding.hits.len())
        };
        browser.look_for("log", &mut tx);
        assert_eq!(place(&browser), (1, 3));
        browser.step(true, &mut tx);
        browser.step(true, &mut tx);
        assert_eq!(place(&browser), (0, 3));
        browser.step(false, &mut tx);
        assert_eq!(place(&browser), (2, 3));

        // The file was changed in the meantime.
        browser.read("a", content("log\n", "2"));
        assert_eq!(place(&browser), (0, 1));
        browser.stay(&mut tx);
        assert_eq!(browser.page().unwrap().edit.selected(), "log");
        assert!(browser.finding.is_none());
    }
}
