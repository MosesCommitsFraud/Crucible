//! Files as a whole, which are asked for when more of them should show than the lines around their changes.

use rune_kit::diff::{self, FileDiff, FileStatus};

use crate::pieces::fits;
use crate::{CONTEXT, Review};

/// Whether every line of it shows, so that nobody knows if there are more.
fn shows_all(file: &FileDiff) -> bool {
    let both = matches!(file.status, FileStatus::Modified | FileStatus::Renamed);
    let [hunk] = file.hunks.as_slice() else { return false };
    both && file.old_len() == Some(hunk.old_count)
}

/// Whether its last line shows, which is known if that one has no line break.
pub(crate) fn ends(file: &FileDiff) -> bool {
    let lines = file.hunks.last().map(|it| it.lines.as_slice()).unwrap_or_default();
    lines.iter().any(|it| it.no_newline && it.new.is_some())
}

impl Review {
    /// The changes that come from now on have only a few of the lines around them, as those of a server do.
    pub fn sees_excerpts(&mut self) {
        self.excerpts = true;
    }

    pub(crate) fn parse(&self, patch: &str) -> Vec<FileDiff> {
        let files = diff::parse_folded(patch, CONTEXT).into_iter();
        // Changes at the top of a file look as if they were all of it.
        let plain = |it: FileDiff| match self.excerpts && shows_all(&it) {
            true => diff::parse(&it.patch()).pop().unwrap_or(it),
            false => it,
        };
        files.map(plain).collect()
    }

    /// Shows the lines that were asked for of the file at `path`, once its text is there. Says whether they stay
    /// hidden, as there is none or the changes are those of another one.
    pub fn set_text(&mut self, path: &str, text: Option<&str>) -> bool {
        let Some(file) = self.diff.file_index(path) else { return false };
        if let Some(text) = text.filter(|it| fits(&self.diff.files()[file], it)) {
            self.diff.attach_file_text(file, text);
            // There may be comments on lines that were not there until now.
            self.annotate();
            return false;
        }
        let gaps = self.diff.files()[file].hunks.len() + 1;
        let waits = (0..gaps).any(|gap| self.diff.gap_pending(file, gap));
        self.diff.fail_file_text(file);
        waits
    }
}

#[cfg(test)]
mod tests {
    use crucible_proto::Changes;
    use rune_kit::diff::Expand;

    use crate::Review;

    const PATCH: &str = "diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -3,3 +3,3 @@\n c\n-d\n+D\n e\n";

    fn review() -> Review {
        let mut review = Review::new(true);
        review.show(Some(Changes { patch: PATCH.into(), ..Changes::default() }));
        review
    }

    #[test]
    fn more_lines_show_once_the_file_is_there() {
        let mut review = review();
        assert_eq!(review.diff.hidden(0, 1), None);
        assert!(review.diff.request_expand(0, 1, Expand::Down));
        assert!(!review.set_text("a", Some("a\nb\nc\nD\ne\nf\ng\n")));
        assert_eq!((review.diff.hidden(0, 0), review.diff.hidden(0, 1)), (Some(2), Some(0)));
    }

    #[test]
    fn changes_at_the_top_are_not_taken_for_the_whole_file() {
        const TOP: &str = "diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1,2 +1,2 @@\n-a\n+A\n b\n";
        let hidden = |excerpts: bool| {
            let mut review = Review::new(true);
            if excerpts {
                review.sees_excerpts();
            }
            review.show(Some(Changes { patch: TOP.into(), ..Changes::default() }));
            review.diff.hidden(0, 1)
        };
        assert_eq!((hidden(false), hidden(true)), (Some(0), None));
    }

    #[test]
    fn a_last_line_without_a_line_break_is_the_end() {
        let ends = |patch: &str| super::ends(&rune_kit::diff::parse(patch)[0]);
        let end = "\\ No newline at end of file\n";
        assert!(!ends(PATCH));
        assert!(ends(&format!("{PATCH}{end}")));
        // Only the old one ended there.
        assert!(!ends(&PATCH.replace("-d\n+D\n e\n", &format!("-d\n{end}+d\n+e\n"))));
    }

    #[test]
    fn a_file_that_moved_on_is_not_mixed_with_older_changes() {
        let mut review = review();
        assert!(review.diff.request_expand(0, 0, Expand::All));
        assert!(review.set_text("a", Some("new\na\nb\nc\nD\ne\n")));
        assert!(!review.diff.gap_pending(0, 0), "it can be asked for again");
        assert_eq!(review.diff.hidden(0, 0), Some(2));
    }
}
