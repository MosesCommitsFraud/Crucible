//! Looks for words in the changes and the lines around them.

use std::collections::HashMap;
use std::ops::Range;

use crucible_kit::Look;
use rune::{El, TextEdit, Tx};
use rune_kit::diff::{LineKind, LineRef, Mark, Side};
use rune_kit::search::{Fold, FoldScratch, FoldSearcher};
use rune_kit::{FindBar, FindBarAppearance};

use crate::Review;
use crate::view::Access;

const FIELD: &str = "find-field";

/// What the user looks for and where it is.
#[derive(Default)]
pub(crate) struct Finding {
    field: TextEdit,
    hits: Vec<Hit>,
    /// Which hits a line has, by its file, side and number.
    lines: HashMap<(usize, Side, u32), Range<usize>>,
    current: usize,
}

struct Hit {
    file: usize,
    line: LineRef,
    range: Range<usize>,
}

impl Review {
    /// Whether there are changes to look in. Without them the field is not shown.
    pub fn can_find(&self) -> bool {
        matches!(self.found, crate::Found::Changes(_)) && !self.diff.files().is_empty()
    }

    /// Shows the field to look for something, or goes back to it.
    pub fn find(&mut self, tx: &mut Tx) {
        self.finding.get_or_insert_default();
        tx.focus_when_shown(FIELD, tx.focus_visible());
    }

    /// As if the user had typed this.
    pub fn look_for(&mut self, words: &str) {
        self.finding.get_or_insert_default().field = TextEdit::new(words);
        self.search();
    }

    /// Finds everything again after the words or the changes are others.
    pub(crate) fn search(&mut self) {
        let Some(finding) = &mut self.finding else { return };
        finding.hits.clear();
        finding.lines.clear();
        let (words, mut scratch) =
            (FoldSearcher::new(Fold::default(), &finding.field.text), FoldScratch::default());
        for (file, it) in self.diff.files().iter().enumerate().filter(|_| !words.is_empty()) {
            for line in it.hunks.iter().flat_map(|it| &it.lines) {
                let side = if line.kind == LineKind::Removed { Side::Old } else { Side::New };
                let found = words.find(&line.text, &mut scratch);
                let Some(number) = line.number(side).filter(|_| !found.is_empty()) else { continue };
                let (start, at) = (finding.hits.len(), LineRef::new(side, number));
                finding.hits.extend(found.into_iter().map(|range| Hit { file, line: at, range }));
                finding.lines.insert((file, side, number), start..finding.hits.len());
            }
        }
        finding.current = finding.current.min(finding.hits.len().saturating_sub(1));
    }

    fn typed(&mut self, tx: &mut Tx) {
        if let Some(finding) = &mut self.finding {
            finding.current = 0;
        }
        self.search();
        self.show_hit(tx);
    }

    fn step(&mut self, forward: bool, tx: &mut Tx) {
        if let Some(finding) = self.finding.as_mut().filter(|it| !it.hits.is_empty()) {
            let count = finding.hits.len();
            finding.current = (finding.current + if forward { 1 } else { count - 1 }) % count;
        }
        self.show_hit(tx);
    }

    fn show_hit(&mut self, tx: &mut Tx) {
        if let Some(hit) = self.finding.as_ref().and_then(|it| it.hits.get(it.current)) {
            self.diff.set_collapsed(hit.file, false);
            self.diff.scroll_to_line(hit.file, hit.line, tx);
        }
    }

    /// What to mark in a line.
    pub(crate) fn marks(&self, file: usize, line: LineRef) -> Vec<(Range<usize>, Mark)> {
        let Some(finding) = &self.finding else { return Vec::new() };
        let hits = finding.lines.get(&(file, line.side, line.line)).cloned().unwrap_or_default();
        let mark = |it: usize| if it == finding.current { Mark::Active } else { Mark::Match };
        hits.map(|it| (finding.hits[it].range.clone(), mark(it))).collect()
    }
}

/// The field with the number of hits and ways to the others.
pub(crate) fn bar<S: 'static>(review: &Review, look: &Look, access: Access<S>) -> Option<El> {
    let (texts, finding) = (look.texts, review.finding.as_ref()?);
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
        .label(texts.find_changes)
        .placeholder(texts.find_changes)
        .previous_label(texts.previous_hit)
        .next_label(texts.next_hit)
        .close_label(texts.close)
        .matches(Some(finding.current), count)
        .status_text(place)
        .on_edit_opt(move |state: &mut S| write(state).finding.as_mut().map(|it| &mut it.field))
        .on_change(move |state: &mut S, tx: &mut Tx| write(state).typed(tx))
        .on_step(move |state: &mut S, forward, tx: &mut Tx| write(state).step(forward, tx))
        .on_close(move |state: &mut S, _: &mut Tx| write(state).finding = None)
        .build(&look.theme.kit);
    Some(bar)
}

#[cfg(test)]
mod tests {
    use crucible_proto::Changes;

    use super::*;

    #[test]
    fn hits_are_found_on_both_sides_and_stay_when_the_changes_move_on() {
        let patch =
            "diff --git a/one b/one\n--- a/one\n+++ b/one\n@@ -1,2 +1,3 @@\n-Log log\n+b\n+LOG\n logs\n";
        let show = |review: &mut Review, patch: &str| {
            review.show(Some(Changes { patch: patch.into(), cut: false, ..Changes::default() }));
        };
        let mut review = Review::default();
        show(&mut review, patch);
        review.look_for("log");
        let finding = review.finding.as_mut().unwrap();
        let hits: Vec<_> =
            finding.hits.iter().map(|it| (it.line.side, it.line.line, it.range.start)).collect();
        assert_eq!(hits, [(Side::Old, 1, 0), (Side::Old, 1, 4), (Side::New, 2, 0), (Side::New, 3, 0)]);
        finding.current = 3;
        assert_eq!(review.marks(0, LineRef::new(Side::Old, 1)), [(0..3, Mark::Match), (4..7, Mark::Match)]);
        assert_eq!(review.marks(0, LineRef::new(Side::New, 3)), [(0..3, Mark::Active)]);
        assert!(review.marks(0, LineRef::new(Side::New, 1)).is_empty());

        show(&mut review, &patch.replace(" logs", " other"));
        let finding = review.finding.as_ref().unwrap();
        assert_eq!((finding.hits.len(), finding.current), (3, 2));
        review.look_for("");
        assert!(review.finding.as_ref().unwrap().hits.is_empty());
    }
}
