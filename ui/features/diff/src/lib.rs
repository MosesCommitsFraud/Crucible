//! What a thread changed, file by file.

mod comments;
mod view;

use std::collections::HashSet;

use crucible_proto::Changes;
use rune::TextEdit;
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

/// The changes of the open thread and how the user looks at them.
#[derive(Default)]
pub struct Review {
    found: Found,
    diff: DiffState,
    comments: Vec<Comment>,
    writing: Option<Writing>,
    nothing: TextEdit,
}

impl Review {
    /// `None` if the folder is in no Git repository. Files that the user closed stay closed.
    pub fn show(&mut self, changes: Option<Changes>) {
        let Some(changes) = changes else {
            let comments = self.comments();
            self.clear();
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
