//! What a thread changed, file by file.

mod comments;
mod view;

use std::collections::HashSet;

use crucible_proto::Changes;
use rune::TextEdit;
use rune_kit::MenuState;
use rune_kit::diff::{self, DiffMode, DiffState};

use comments::Writing;
pub use comments::{Comment, message};
pub use view::{Access, review};

/// Unchanged lines around each change. The others are folded away.
const CONTEXT: u32 = 3;

#[derive(Default)]
enum Found {
    #[default]
    Nothing,
    NoRepository,
    Changes(Changes),
}

/// A file in a patch, and how many lines differ.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Touched {
    pub path: String,
    pub added: usize,
    pub removed: usize,
}

pub fn touched(patch: &str) -> Vec<Touched> {
    let files = diff::parse_folded(patch, CONTEXT);
    let touched = |it: &diff::FileDiff| Touched {
        path: it.path().to_owned(),
        added: it.additions(),
        removed: it.deletions(),
    };
    files.iter().map(touched).collect()
}

/// Which changes are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// Everything the thread changed.
    #[default]
    Thread,
    /// Only what happened during its last turn.
    LastTurn,
}

/// The changes of the open thread and how the user looks at them.
#[derive(Default)]
pub struct Review {
    found: Found,
    diff: DiffState,
    source: Source,
    sources: MenuState,
    comments: Vec<Comment>,
    writing: Option<Writing>,
    nothing: TextEdit,
}

impl Review {
    /// `None` if the folder is in no Git repository, or if the turn's beginning was not kept. Files that the user closed stay closed.
    pub fn show(&mut self, changes: Option<Changes>) {
        let Some(changes) = changes else {
            let (comments, source) = (self.comments(), self.source);
            self.clear();
            self.source = source;
            self.set_comments(comments);
            self.found = Found::NoRepository;
            return;
        };
        if matches!(&self.found, Found::Changes(it) if *it == changes) {
            return;
        }
        let closed: HashSet<String> = self
            .diff
            .files()
            .iter()
            .enumerate()
            .filter(|(place, _)| self.diff.collapsed(*place))
            .map(|(_, file)| file.path().to_owned())
            .collect();
        self.diff.set_files(diff::parse_folded(&changes.patch, CONTEXT));
        for place in 0..self.diff.files().len() {
            if closed.contains(self.diff.files()[place].path()) {
                self.diff.set_collapsed(place, true);
            }
        }
        self.found = Found::Changes(changes);
        self.annotate();
    }

    /// For another thread, without the comments on this one. One or two columns stay as they were.
    pub fn clear(&mut self) {
        let split = self.is_split();
        *self = Self::default();
        self.set_split(split);
    }

    /// Lines added and removed, once they are known.
    pub fn totals(&self) -> Option<(usize, usize)> {
        matches!(self.found, Found::Changes(_)).then(|| {
            let files = self.diff.files().iter();
            files.fold((0, 0), |sum, it| (sum.0 + it.additions(), sum.1 + it.deletions()))
        })
    }

    pub fn source(&self) -> Source {
        self.source
    }

    /// Opens the menu to choose another.
    pub fn open_sources(&mut self) {
        self.sources.open();
    }

    /// What was found so far says nothing about the new source.
    pub fn set_source(&mut self, source: Source) {
        if self.source != source {
            self.source = source;
            self.found = Found::Nothing;
            self.diff.set_files(Vec::new());
            self.annotate();
        }
    }

    pub fn is_split(&self) -> bool {
        self.diff.mode() == DiffMode::Split
    }

    pub fn set_split(&mut self, split: bool) {
        self.diff.set_mode(if split { DiffMode::Split } else { DiffMode::Unified });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATCH: &str = "diff --git a/one b/one\n--- a/one\n+++ b/one\n@@ -1 +1,2 @@\n-a\n+b\n+c\n\
                         diff --git a/two b/two\n--- a/two\n+++ b/two\n@@ -1 +1 @@\n-a\n+b\n";

    fn changes(patch: &str) -> Option<Changes> {
        Some(Changes { patch: patch.into(), cut: false })
    }

    #[test]
    fn another_source_starts_empty_and_keeps_the_comments() {
        let mut review = Review::default();
        review.show(changes(PATCH));
        review.set_comments(vec![Comment { path: "one".into(), from: 1, to: 1, ..Comment::default() }]);
        review.set_source(Source::LastTurn);
        assert_eq!(review.totals(), None);
        review.show(None);
        assert_eq!((review.source(), review.comments().len()), (Source::LastTurn, 1));
        review.clear();
        assert_eq!(review.source(), Source::Thread);
    }

    #[test]
    fn closed_files_stay_closed_when_the_changes_move_on() {
        let mut review = Review::default();
        assert_eq!(review.totals(), None);
        review.show(changes(PATCH));
        assert_eq!(review.totals(), Some((3, 2)));
        review.diff.set_collapsed(1, true);
        review.set_split(true);

        // "one" is gone, so "two" is the first file now.
        review.show(changes(&PATCH[PATCH.rfind("diff --git").unwrap_or_default()..]));
        assert_eq!(review.totals(), Some((1, 1)));
        assert!(review.diff.collapsed(0) && review.is_split());

        review.show(None);
        assert_eq!(review.totals(), None);
        assert!(review.is_split());
    }
}
