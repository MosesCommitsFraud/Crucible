//! What a thread changed, file by file.

mod bar;
mod comments;
mod find;
mod head;
mod kinds;
mod order;
mod passing;
mod pick;
mod pieces;
mod rows;
mod scope;
mod spaces;
mod tree;
mod view;
mod viewed;
mod whole;

use std::collections::HashMap;
use std::ops::Range;

use crucible_proto::{Changes, Commit, Section, TurnId};
use rune::{Live, PointerPress, TextEdit, Tx};
use rune_kit::MenuState;
use rune_kit::diff::{self, DiffMode, DiffRowMeta, DiffState, FileDiff, FileStatus, LineKind, Side};

use comments::Writing;
pub use comments::{Comment, FIELD, Talk, message};
use find::Finding;
pub use head::sums;
pub use kinds::Kinds;
use passing::Passing;
use pick::{Offered, Pull};
use pieces::Piece;
pub use pieces::{Cut, Mark, excerpt, sign, whole_file};
pub use scope::{Offers, PastCommit, Scopes};
pub use tree::Aside;
pub use view::{Access, review, still};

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
    diff::parse_folded(patch, CONTEXT).iter().map(Touched::of).collect()
}

/// How many lines a patch adds and takes away for each kind of file.
pub fn by_kind(patch: &str) -> Kinds {
    let mut all = Kinds::default();
    for file in touched(patch) {
        let lines = &mut all[kinds::kind(&file.path) as usize];
        lines.0 += file.added as u64;
        lines.1 += file.removed as u64;
    }
    all
}

impl Touched {
    fn of(file: &FileDiff) -> Self {
        Self { path: file.path().to_owned(), added: file.additions(), removed: file.deletions() }
    }
}

/// Which changes are shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// Everything the thread changed.
    #[default]
    Thread,
    /// Only what happened during its last turn.
    LastTurn,
    /// What happened during an earlier one, which is the `number`th of the thread.
    Turn {
        turn: TurnId,
        number: usize,
    },
    /// What differs from the last commit.
    Uncommitted,
    Commit(Commit),
}

/// Where a section is within its file: the hunk, and the lines in it.
type Place = (usize, Range<usize>);

/// Every run of changed lines. A new, deleted or moved file only goes back as a whole.
fn sections(files: &[FileDiff]) -> HashMap<(usize, Side, u32), Place> {
    let mut sections = HashMap::new();
    for (file, it) in files.iter().enumerate().filter(|it| it.1.status == FileStatus::Modified) {
        for (hunk, it) in it.hunks.iter().enumerate() {
            let mut start = 0;
            for run in
                it.lines.chunk_by(|a, b| (a.kind == LineKind::Context) == (b.kind == LineKind::Context))
            {
                let place = start..start + run.len();
                start = place.end;
                let first = match &run[0] {
                    it if it.kind == LineKind::Context => None,
                    it => it.old.map(|line| (Side::Old, line)).or(it.new.map(|line| (Side::New, line))),
                };
                sections.extend(first.map(|(side, line)| ((file, side, line), (hunk, place))));
            }
        }
    }
    sections
}

/// Moves what it is given to without building it again.
struct Along(Live<[f32; 2]>);

impl Default for Along {
    fn default() -> Self {
        Self(Live::new([0.0; 2]))
    }
}

/// The changes of the open thread and how the user looks at them.
#[derive(Default)]
pub struct Review {
    found: Found,
    diff: DiffState,
    /// By the file and the first line of each.
    sections: HashMap<(usize, Side, u32), Place>,
    source: Source,
    /// Lines that differ only in spaces are not shown.
    ignore_space: bool,
    /// They are left out here, as whoever sends the changes cannot.
    hides_space: bool,
    /// Files begin closed.
    folded: bool,
    /// The changes come with only a few of the lines around them.
    excerpts: bool,
    sources: MenuState,
    aside: Aside,
    /// The files that are shown, as a tree.
    tree: tree::Files,
    /// All files, also those that are left out.
    every: Vec<Touched>,
    /// A test the user went to, which stays while the others are left out.
    asked: Option<String>,
    comments: Vec<Comment>,
    /// What others said about lines.
    talks: Vec<Talk>,
    writing: Option<Writing>,
    finding: Option<Finding>,
    /// What the user has seen, and what each file that is shown is now.
    viewed: Vec<u64>,
    prints: Vec<u64>,
    /// The paths of those that count as seen elsewhere, whatever they are now.
    ticks: Vec<String>,
    nothing: TextEdit,
    /// How wide all of it is, and the list without the tree.
    room: f32,
    wide: f32,
    /// The room for what is shown and what it is compared to.
    naming: f32,
    /// How far the code of both halves is shifted while lines do not go on in the next one.
    along: Along,
    /// The side that lines are copied from.
    copied: Side,
    pull: Option<Pull>,
    /// Whose menu is open, and where.
    offered: Option<(Offered, PointerPress)>,
    passing: Option<Passing>,
    pieces: Vec<Piece>,
    /// Tells a piece from those before it, as their rows are kept under the same names. The whole has none.
    serial: u64,
}

impl Review {
    /// `None` if the folder is in no Git repository, or if the turn's beginning was not kept. Files that the user closed stay closed.
    pub fn show(&mut self, changes: Option<Changes>) {
        let Some(changes) = changes else {
            let (comments, source) = (self.comments(), self.source.clone());
            let viewed = std::mem::take(&mut self.viewed);
            self.clear();
            self.viewed = viewed;
            self.source = source;
            self.set_comments(comments);
            self.found = Found::NoRepository;
            return;
        };
        if matches!(&self.found, Found::Changes(it) if *it == changes) {
            return;
        }
        // Whether each was closed, and whether the user had seen it.
        let files = self.diff.files().iter().enumerate();
        let before: HashMap<String, (bool, bool)> = files
            .map(|(place, file)| {
                (file.path().to_owned(), (self.diff.collapsed(place), self.is_viewed(place)))
            })
            .collect();
        self.sort(&changes.patch);
        for place in 0..self.diff.files().len() {
            let viewed = self.is_viewed(place);
            let close = match before.get(self.diff.files()[place].path()) {
                Some((closed, seen)) => *closed && (viewed || !seen),
                None => viewed || self.folded,
            };
            if close {
                self.diff.set_collapsed(place, true);
            }
        }
        self.found = Found::Changes(changes);
        self.cut_again();
        self.annotate();
    }

    /// Takes the files of a patch in the order they are read best, without those that are left out.
    fn sort(&mut self, patch: &str) {
        let mut files = self.parse(patch);
        if self.hides_space {
            files.iter_mut().for_each(spaces::hide);
        }
        let prints = viewed::prints(patch);
        let known = prints.len() == files.len();
        self.every = files.iter().map(Touched::of).collect();
        let shown = |path: &str| {
            !self.aside.hides_tests || self.asked.as_deref() == Some(path) || !kinds::is_test(path)
        };
        let order: Vec<_> = order::order(&files).into_iter().filter(|it| shown(files[*it].path())).collect();
        self.prints = order.iter().filter(|_| known).map(|it| prints[*it]).collect();
        for (print, file) in self.prints.iter().zip(&order) {
            if self.ticks.iter().any(|it| it == files[*file].path()) && !self.viewed.contains(print) {
                self.viewed.push(*print);
            }
        }
        let mut files: Vec<_> = files.into_iter().map(Some).collect();
        self.set_files(order.into_iter().filter_map(|it| files[it].take()).collect());
    }

    /// After something else is left out than before.
    fn sort_again(&mut self) {
        if let Found::Changes(changes) = std::mem::take(&mut self.found) {
            self.show(Some(changes));
        }
    }

    /// How many tests there are among all files.
    fn tests(&self) -> usize {
        self.every.iter().filter(|it| kinds::is_test(&it.path)).count()
    }

    fn set_files(&mut self, files: Vec<FileDiff>) {
        self.tree = tree::plant(files.iter().map(|it| (it.path(), it.status)), &self.tree);
        self.sections = sections(&files);
        // A menu or a question is not about the file that has its place now, nor about lines that are others by now.
        let moved = |file: usize| files.get(file) != self.diff.files().get(file);
        self.offered.take_if(|it| moved(it.0.file()));
        self.passing.take_if(|it| moved(it.file));
        self.diff.set_files(files);
        self.search();
    }

    /// The section this row belongs to, if any. Without the spaces, some lines of it may be missing.
    fn section_of(&self, row: DiffRowMeta) -> Option<(String, Section)> {
        let file = self.diff.files().get(row.file).filter(|_| !self.ignore_space)?;
        let holds = |(hunk, place): &Place| {
            let lines = &file.hunks[*hunk].lines[place.clone()];
            let has =
                |side, line: Option<u32>| line.is_some() && lines.iter().any(|it| it.number(side) == line);
            has(Side::Old, row.old_line) || has(Side::New, row.new_line)
        };
        let own = self.sections.iter().filter(|it| it.0.0 == row.file).map(|it| it.1);
        own.into_iter().find(|it| holds(it)).and_then(|it| self.describe(row.file, it))
    }

    /// How many digits the longest line number of a file has. Two are always left room for.
    fn digits(&self, file: usize) -> usize {
        let Some(it) = self.diff.files().get(file) else { return 2 };
        let end =
            it.hunks.last().map_or(0, |it| (it.old_start + it.old_count).max(it.new_start + it.new_count));
        let below = self.diff.hidden(file, it.hunks.len()).unwrap_or(0);
        ((end + below).max(1).ilog10() as usize + 1).max(2)
    }

    /// Whether every file is closed.
    fn all_folded(&self) -> bool {
        (0..self.diff.files().len()).all(|it| self.diff.collapsed(it))
    }

    fn fold_all(&mut self, closed: bool) {
        for file in 0..self.diff.files().len() {
            self.diff.set_collapsed(file, closed);
        }
    }

    fn fold(&mut self, file: usize) {
        self.diff.set_collapsed(file, !self.diff.collapsed(file));
    }

    /// What the daemon has to know about a section, with the path of its file.
    fn describe(&self, file: usize, (hunk, place): &Place) -> Option<(String, Section)> {
        let file = self.diff.files().get(file)?;
        let hunk = file.hunks.get(*hunk)?;
        let lines = hunk.lines.get(place.clone())?;
        let before = place.start.checked_sub(1).and_then(|it| hunk.lines.get(it));
        let first = |side| {
            let own = lines.iter().find_map(|it| it.number(side));
            own.or(before.and_then(|it| it.number(side)).map(|it| it + 1)).unwrap_or(hunk.first(side))
        };
        let of = |kind| lines.iter().filter(|it| it.kind == kind).map(|it| it.text.clone()).collect();
        let (removed, added) = (of(LineKind::Removed), of(LineKind::Added));
        Some((
            file.path().to_owned(),
            Section { old: first(Side::Old), new: first(Side::New), removed, added },
        ))
    }

    /// For another thread, without the comments on this one. How the user likes to look at changes stays.
    pub fn clear(&mut self) {
        let split = self.is_split();
        *self = Self {
            ignore_space: self.ignore_space,
            hides_space: self.hides_space,
            folded: self.folded,
            excerpts: self.excerpts,
            aside: self.aside,
            ..Self::new(self.wraps())
        };
        self.set_split(split);
    }

    /// Whether files that come from now on begin closed.
    pub fn fold_new(&mut self, folded: bool) {
        self.folded = folded;
    }

    /// What a patch changes, to be shown as it is.
    pub fn of(patch: &str) -> Self {
        let mut review = Self::new(true);
        review.set_files(diff::parse_folded(patch, CONTEXT));
        review
    }

    /// `wrap` says whether long lines go on in the next one.
    pub fn new(wrap: bool) -> Self {
        let mut review = Self::default();
        review.set_wrap(wrap);
        review
    }

    pub fn wraps(&self) -> bool {
        self.diff.wrap()
    }

    pub fn set_wrap(&mut self, wrap: bool) {
        self.diff.set_wrap(wrap);
    }

    /// Lines added and removed, once they are known.
    pub fn totals(&self) -> Option<(usize, usize)> {
        matches!(self.found, Found::Changes(_))
            .then(|| self.every.iter().fold((0, 0), |sum, it| (sum.0 + it.added, sum.1 + it.removed)))
    }

    /// Whether the folder is in no repository, as far as it was asked for.
    pub fn lacks_repository(&self) -> bool {
        matches!(self.found, Found::NoRepository)
            && matches!(self.source, Source::Thread | Source::Uncommitted)
    }

    /// The files that changed, with the lines added and removed in each.
    pub fn files(&self) -> impl ExactSizeIterator<Item = (&str, usize, usize)> {
        self.every.iter().map(|it| (it.path.as_str(), it.added, it.removed))
    }

    /// Scrolls to one of them.
    pub fn go_to(&mut self, file: usize, tx: &mut Tx) {
        if let Some(path) = self.every.get(file).map(|it| it.path.clone()) {
            self.reveal(&path, tx);
        }
    }

    pub fn source(&self) -> &Source {
        &self.source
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
            self.prints.clear();
            self.every.clear();
            self.asked = None;
            self.set_files(Vec::new());
            self.annotate();
        }
    }

    /// Whether what is compared has room for both names.
    pub fn names_both(&self) -> bool {
        self.naming == 0.0 || self.naming >= bar::ROOMY
    }

    /// Whether there is hardly room for one of them.
    pub fn names_neither(&self) -> bool {
        self.naming != 0.0 && self.naming < bar::TIGHT
    }

    /// Whether the sum of all lines has room beside the names. Each file says its own.
    pub(crate) fn sums(&self) -> bool {
        self.room == 0.0 || self.room >= bar::SUMMED
    }

    pub fn ignores_space(&self) -> bool {
        self.ignore_space
    }

    /// The changes have to be loaded again after this.
    pub fn ignore_space(&mut self, ignore: bool) {
        self.ignore_space = ignore;
    }

    /// The same at once, for changes that cannot be loaded without those lines.
    pub fn hide_space(&mut self, hide: bool) {
        if self.ignore_space != hide {
            (self.ignore_space, self.hides_space) = (hide, hide);
            self.sort_again();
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
        Some(Changes { patch: patch.into(), cut: false, ..Changes::default() })
    }

    #[test]
    fn another_source_starts_empty_and_keeps_the_comments() {
        let mut review = Review::default();
        review.show(changes(PATCH));
        review.set_comments(vec![Comment { path: "one".into(), from: 1, to: 1, ..Comment::default() }]);
        review.set_source(Source::LastTurn);
        assert_eq!(review.totals(), None);
        review.show(None);
        assert_eq!((review.source(), review.comments().len()), (&Source::LastTurn, 1));
        review.ignore_space(true);
        review.clear();
        assert_eq!(review.source(), &Source::Thread);
        assert!(review.ignores_space());
    }

    #[test]
    fn a_menu_and_a_question_do_not_go_over_to_another_file() {
        let mut review = Review::default();
        review.show(changes(PATCH));
        let ask = |review: &mut Review| {
            review.offer_file(1, PointerPress { x: 0.0, y: 0.0 });
            review.arm(1, &mut Tx::default())
        };
        assert!(!ask(&mut review));
        // The same files again leave both as they are.
        review.show(changes(&PATCH.replace("+c", "+d")));
        assert!(review.offered.is_some() && review.is_armed(1));
        // The row it was opened on may be another line of the same file now.
        review.show(changes(&PATCH.replace("@@ -1 +1 @@\n-a\n+b", "@@ -1 +1,2 @@\n-a\n+x\n+b")));
        assert!(review.offered.is_none() && !review.is_armed(1));
        review.show(changes(PATCH));
        assert!(!ask(&mut review));
        let new = "diff --git a/new b/new\n--- a/new\n+++ b/new\n@@ -1 +1 @@\n-a\n+b\n";
        review.show(changes(&(new.to_owned() + PATCH)));
        assert!(review.offered.is_none() && !review.is_armed(1));
    }

    #[test]
    fn tests_can_be_left_out() {
        let file = |path: &str| {
            format!("diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n@@ -1 +1,2 @@\n a\n+b\n")
        };
        let mut review = Review::default();
        let shown = |it: &Review| it.diff.files().iter().map(|it| it.path().to_owned()).collect::<Vec<_>>();
        review.show(changes(&[file("a/one.test.ts"), file("a/one.ts")].concat()));
        assert_eq!(shown(&review), ["a/one.ts", "a/one.test.ts"]);
        let print = review.prints()[1];
        review.set_viewed(vec![print]);
        review.hide_tests(true);
        assert_eq!((shown(&review), review.tests()), (vec!["a/one.ts".into()], 1));
        // They still count, and one that is asked for is there.
        assert_eq!((review.totals(), review.files().len()), (Some((2, 0)), 2));
        review.asked = Some("a/one.test.ts".into());
        review.sort_again();
        assert_eq!((shown(&review).len(), review.is_viewed(1)), (2, true));
        assert!(review.tree.contains("a/one.test.ts") && review.tree.is_expanded("a"));
    }

    #[test]
    fn every_run_of_changed_lines_is_a_section() {
        let mut review = Review::default();
        let file =
            "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,5 +1,6 @@\n+new\n a\n-b\n c\n-d\n+D\n+E\n e\n";
        let added = "diff --git a/g b/g\nnew file mode 100644\n--- /dev/null\n+++ b/g\n@@ -0,0 +1 @@\n+x\n";
        review.show(changes(&format!("{file}{added}")));
        let mut found: Vec<_> =
            review.sections.iter().filter_map(|(key, it)| review.describe(key.0, it)).collect();
        found.sort_by_key(|it| it.1.old);
        let section = |old, new, removed: &[&str], added: &[&str]| {
            let lines = |it: &[&str]| it.iter().map(|it| (*it).to_owned()).collect();
            ("f".to_owned(), Section { old, new, removed: lines(removed), added: lines(added) })
        };
        let expected =
            [section(1, 1, &[], &["new"]), section(2, 3, &["b"], &[]), section(4, 4, &["d"], &["D", "E"])];
        assert_eq!(found, expected);
        for split in [false, true] {
            review.set_split(split);
            let rows = (0..review.diff.row_count()).filter_map(|it| review.diff.row_meta(it));
            assert_eq!(
                rows.filter(|it| review.section_of(*it).is_some()).count(),
                if split { 4 } else { 5 },
                "{split}"
            );
        }
        review.set_source(Source::LastTurn);
        assert!(review.sections.is_empty());
    }

    #[test]
    fn a_viewed_file_is_open_again_once_it_changes() {
        let mut review = Review::default();
        review.show(changes(PATCH));
        review.view(1, true);
        assert_eq!(review.count_viewed(), 1);
        assert!(!review.is_viewed(0) && review.is_viewed(1) && review.diff.collapsed(1));

        // Another file changes.
        review.show(changes(&PATCH.replace("+c", "+d")));
        assert!(review.is_viewed(1) && review.diff.collapsed(1));
        // This one does.
        let (one, two) = PATCH.split_at(PATCH.rfind("diff --git").unwrap_or_default());
        review.show(changes(&format!("{one}{}", two.replace("+b", "+x"))));
        assert!(!review.is_viewed(1) && !review.diff.collapsed(1));

        // It is as it was, in another window.
        let viewed = review.viewed().to_vec();
        let mut review = Review::default();
        review.set_viewed(viewed);
        review.show(changes(PATCH));
        assert!(review.is_viewed(1) && review.diff.collapsed(1) && !review.diff.collapsed(0));
        review.view(1, false);
        assert!(review.viewed().is_empty() && !review.diff.collapsed(1));
    }

    #[test]
    fn every_file_of_a_patch_has_a_print() {
        assert!(viewed::prints("").is_empty());
        assert_eq!(viewed::prints(PATCH).len(), 2);
        // A line that only looks like the beginning of a file.
        let tricky = PATCH.replace("+c", "+diff --git a/x b/x");
        assert_eq!(viewed::prints(&tricky).len(), 2);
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

    #[test]
    fn files_begin_closed_if_the_user_wants_that() {
        let mut review = Review::default();
        review.fold_new(true);
        review.show(changes(&PATCH[PATCH.rfind("diff --git").unwrap_or_default()..]));
        assert!(review.diff.collapsed(0));
        // One that was opened stays open when more files come.
        review.diff.set_collapsed(0, false);
        review.show(changes(PATCH));
        assert!(review.diff.collapsed(0) && !review.diff.collapsed(1));
        // For the next thread it is the same.
        review.clear();
        review.show(changes(PATCH));
        assert!(review.diff.collapsed(0) && review.diff.collapsed(1));
    }
}
