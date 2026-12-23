//! Parts of the changes, each shown by itself: some lines of a file, or one file.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_theme::{font, icons};
use rune::{El, TextStyle, Tx, col, icon, row, spacer, text};
use rune_kit::diff::{self, DiffRowMeta, FileDiff, FileStatus, Hunk, Line, LineKind, Side};

use crate::view::{Access, lined};
use crate::{Found, Review, head};

/// Of a file with more lines than these only some are drawn, and it scrolls by itself.
const LONG: usize = 400;
const TALL: f32 = 600.0;

/// What a piece shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cut {
    pub path: String,
    /// The first and the last line, or the whole file.
    pub lines: Option<(u32, u32)>,
    /// They were removed, so their numbers are those from before.
    pub removed: bool,
    pub marks: Vec<Mark>,
}

/// Says something short below a line of an excerpt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub line: u32,
    /// Leads to the place with more about it.
    pub sign: String,
    pub title: String,
}

pub(crate) struct Piece {
    cut: Cut,
    /// Has the one file, or none if it is not among the changes.
    pub review: Review,
    /// How many lines of the file there are among the changes, and how many of them are shown.
    total: usize,
    shown: usize,
}

impl Piece {
    fn new(cut: Cut, files: &[FileDiff], serial: u64) -> Self {
        let mut review = Review { serial, ..Review::new(true) };
        let named = |it: &&FileDiff| it.path() == cut.path || it.old_path.as_deref() == Some(&cut.path);
        let file = files.iter().find(|it| it.path() == cut.path).or_else(|| files.iter().find(named));
        let count = |it: &FileDiff| it.hunks.iter().map(|it| it.lines.len()).sum::<usize>();
        let total = file.map_or(0, count);
        let mut found = file.and_then(|it| match cut.lines {
            Some((from, to)) => lines(it, cut.removed, from, to),
            None => Some(it.clone()),
        });
        let shown = found.as_ref().map_or(0, count);
        if let Some(file) = found.as_mut().filter(|it| cut.lines.is_some() && unfolds(it)) {
            level(file);
        }
        review.set_files(found.into_iter().collect());
        Self { cut, review, total, shown }
    }
}

/// The file with these lines alone, and with what was there instead of them.
fn lines(file: &FileDiff, removed: bool, from: u32, to: u32) -> Option<FileDiff> {
    let side = if removed { Side::Old } else { Side::New };
    let all: Vec<(usize, &Line)> = file
        .hunks
        .iter()
        .enumerate()
        .flat_map(|(at, it)| it.lines.iter().map(move |line| (at, line)))
        .collect();
    let within = |it: &(usize, &Line)| it.1.number(side).is_some_and(|it| (from..=to).contains(&it));
    let mut first = all.iter().position(within)?;
    let mut last = all.iter().rposition(within)?;
    if !removed && all[first].1.kind == LineKind::Added {
        while first > 0 && all[first - 1].1.kind == LineKind::Removed && all[first - 1].0 == all[first].0 {
            first -= 1;
        }
    }
    if removed && all[last].1.kind == LineKind::Removed {
        while all.get(last + 1).is_some_and(|it| it.1.kind == LineKind::Added && it.0 == all[last].0) {
            last += 1;
        }
    }
    let mut cut = file.clone();
    let mut start = 0;
    for hunk in &mut cut.hunks {
        let end = start + hunk.lines.len();
        shorten(hunk, first.clamp(start, end) - start, (last + 1).clamp(start, end) - start);
        start = end;
    }
    cut.hunks.retain(|it| !it.lines.is_empty());
    // Pairs of lines and the words that differ in them are found anew.
    diff::parse(&cut.patch()).into_iter().next()
}

/// Whether there can be unchanged lines around it, and no others.
fn unfolds(file: &FileDiff) -> bool {
    let whole = matches!(file.status, FileStatus::Added | FileStatus::Deleted);
    !whole && file.hunks.iter().filter(|it| !it.lines.is_empty()).count() <= 1
}

/// Changes above the excerpt that are not shown move its lines. An empty hunk at the top makes up for them, or what
/// is unfolded above it would be other lines.
fn level(file: &mut FileDiff) {
    let Some(hunk) = file.hunks.first() else { return };
    let first = |start: u32, count: u32| if count == 0 { start + 1 } else { start };
    let (old, new) = (first(hunk.old_start, hunk.old_count), first(hunk.new_start, hunk.new_count));
    if old == new {
        return;
    }
    let (old_count, new_count) = (old.saturating_sub(new), new.saturating_sub(old));
    let mut empty = hunk.clone();
    empty.lines.clear();
    empty.section.clear();
    (empty.old_start, empty.old_count) = (old_count.min(1), old_count);
    (empty.new_start, empty.new_count) = (new_count.min(1), new_count);
    file.hunks.insert(0, empty);
}

/// Whether the lines that the changes show are those of this text. Spaces may differ, as changes that leave them out
/// have only one side of them.
pub(crate) fn fits(file: &FileDiff, text: &str) -> bool {
    let plain = |it: &str| it.split_whitespace().collect::<String>();
    let all: Vec<&str> = text.split('\n').collect();
    let mut lines = file.hunks.iter().flat_map(|it| &it.lines);
    lines.all(|it| {
        it.new.is_none_or(|at| all.get(at as usize - 1).is_some_and(|line| plain(line) == plain(&it.text)))
    })
}

/// Leaves only these lines of a hunk.
fn shorten(hunk: &mut Hunk, from: usize, to: usize) {
    let count = |lines: &[Line], side| lines.iter().filter(|it| it.number(side).is_some()).count() as u32;
    // Without lines on a side, the number is that of the line before.
    let next = |start: u32, count: u32| if count == 0 { start + 1 } else { start };
    let (old, new) = (next(hunk.old_start, hunk.old_count), next(hunk.new_start, hunk.new_count));
    let before = [count(&hunk.lines[..from], Side::Old), count(&hunk.lines[..from], Side::New)];
    hunk.lines = hunk.lines[from..to].to_vec();
    (hunk.old_count, hunk.new_count) = (count(&hunk.lines, Side::Old), count(&hunk.lines, Side::New));
    let first = |start: u32, count: u32| if count == 0 { start.saturating_sub(1) } else { start };
    hunk.old_start = first(old + before[0], hunk.old_count);
    hunk.new_start = first(new + before[1], hunk.new_count);
}

impl Review {
    /// Shows these beside the whole. Comments on their lines are comments on the changes.
    pub fn set_pieces(&mut self, cuts: Vec<Cut>) {
        if self.pieces.iter().map(|it| &it.cut).ne(&cuts) {
            self.cut(cuts);
            self.annotate();
        }
    }

    /// After the changes moved on.
    pub(crate) fn cut_again(&mut self) {
        let cuts = std::mem::take(&mut self.pieces).into_iter().map(|it| it.cut).collect();
        self.cut(cuts);
    }

    fn cut(&mut self, cuts: Vec<Cut>) {
        let files = match &self.found {
            // Also those that are left out elsewhere.
            Found::Changes(it) if !cuts.is_empty() => self.parse(&it.patch),
            _ => Vec::new(),
        };
        let pieces = cuts.into_iter().map(|it| {
            self.serial += 1;
            Piece::new(it, &files, self.serial)
        });
        self.pieces = pieces.collect();
    }

    /// Gives the pieces of a file all of its text, so that the lines around theirs can be unfolded.
    pub fn unfold(&mut self, path: &str, text: &str) {
        let mut given = false;
        for piece in self.pieces.iter_mut().filter(|it| it.cut.path == path) {
            let (diff, whole) = (&mut piece.review.diff, piece.cut.lines.is_none());
            let fits = diff.files().first().is_some_and(|it| (whole || unfolds(it)) && fits(it, text));
            if fits && diff.attached_text(0).is_none() {
                given |= diff.attach_file_text(0, text);
            }
        }
        // There may be comments on lines that were not there until now.
        if given {
            self.annotate();
        }
    }

    /// Whether a piece has something to show.
    pub fn has_piece(&self, piece: usize) -> bool {
        self.pieces.get(piece).is_some_and(|it| it.shown > 0 || !it.review.diff.files().is_empty())
    }

    /// The lines added and removed in the file of a piece that shows it whole.
    pub fn piece_sums(&self, piece: usize) -> Option<(usize, usize)> {
        let file = self.pieces.get(piece)?.review.diff.files().first()?;
        Some((file.additions(), file.deletions()))
    }
}

/// Whether it is an excerpt of whose file only the changes are known. What is around it may have changed as well.
pub(crate) fn is_alone<S>(state: &S, access: Access<S>) -> bool {
    let pieces = &(access.read)(state).pieces;
    let piece = access.piece.and_then(|it| pieces.get(it));
    piece.is_some_and(|it| it.cut.lines.is_some() && !it.review.diff.can_expand(0))
}

/// What is said below this row, if it is a line with marks.
pub(crate) fn marks<S>(state: &S, row_: DiffRowMeta, look: &Look, access: Access<S>) -> Option<El> {
    let cut = &(access.read)(state).pieces.get(access.piece?)?.cut;
    let line = if cut.removed { row_.old_line } else { row_.new_line }?;
    let own: Vec<_> = cut.marks.iter().filter(|it| it.line == line).collect();
    let mark = |it: &&Mark| {
        let title = text(it.title.clone()).key("title").font(font::SMALL).color(look.theme.text);
        row()
            .key(it.sign.clone())
            .gap(6.0)
            .center_y()
            .child(sign(&it.sign, look))
            .child(title.wrap().shrink())
    };
    let marks = || {
        let all = row().key("marks").w_full().flex_wrap().px(12.0).py(4.0).gap(12.0);
        all.fill(look.theme.shades.ground).children(own.iter().map(mark))
    };
    (!own.is_empty()).then(marks)
}

/// A letter in a circle, as it stands beside the note it leads to.
pub fn sign(letter: &str, look: &Look) -> El {
    let t = &look.theme.t;
    let small = TextStyle::new(10.0, 500.0).lh(12.0);
    row()
        .key("sign")
        .size(18.0, 18.0)
        .center()
        .radius(9.0)
        .fill(t.info.alpha(0.16))
        .a11y_hidden()
        .child(text(letter.to_owned()).font(small).color(t.info_foreground))
}

/// The lines of the piece, as high as they are.
fn rows<S: 'static>(state: &S, look: &Look, access: Access<S>) -> El {
    let long = access.shown(state).diff.row_count() > LONG;
    let (texts, muted) = (look.texts, look.theme.t.muted_foreground);
    let note = move |state: &S, file: usize| {
        let said = access.shown(state).diff.files().get(file).map_or("", |it| match it.status {
            _ if it.binary => texts.binary_file,
            FileStatus::Renamed | FileStatus::Copied => texts.only_moved,
            FileStatus::Added | FileStatus::Deleted => texts.empty_file,
            _ if it.old_mode != it.new_mode => texts.mode_changed,
            _ => texts.no_changes,
        });
        row().px(12.0).py(8.0).child(text(said).font(font::SMALL).color(muted))
    };
    let view = lined(state, look, access).header_height(0.0).file_header(|_, _, _| row()).file_note(note);
    let view = if long { view } else { view.whole(true).sticky_headers(false) };
    let view = view.build(state, &look.theme.kit).label(look.texts.changes);
    let all = col().key("rows").w_full();
    let all = if long { all.h(TALL) } else { all };
    all.on_layout(move |state: &mut S, [_, _, wide, _]| access.shown_mut(state).wide = wide).child(view)
}

/// Some lines of a file with a header above. `open` shows the whole file.
pub fn excerpt<S: 'static>(
    state: &S,
    look: &Look,
    access: Access<S>,
    open: fn(&mut S, &str, &mut Tx),
) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let piece = (access.read)(state).pieces.get(access.piece?)?;
    let file = piece.review.diff.files().first()?;
    let path = piece.cut.path.clone();
    let words = if piece.cut.removed { texts.showing_removed } else { texts.showing_lines };
    let said = words.replacen("{}", &piece.shown.to_string(), 1);
    let said = said.replacen("{}", &piece.total.to_string(), 1);
    let (glyph, ink, status) = head::status(file.status, look);
    let label = texts.open_in_code.replacen("{}", &path, 1);
    let open = Button::sign(&icons::ARROW_UP_RIGHT, &label)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .build(look, {
            let path = path.clone();
            move |state: &mut S, tx: &mut Tx| open(state, &path, tx)
        })
        .key("open");
    let header = row()
        .key("header")
        .w_full()
        .h(head::HIGH)
        .pl(12.0)
        .pr(4.0)
        .gap(8.0)
        .center_y()
        .fill(theme.shades.ground)
        .child(icon(glyph, 16.0).key("status").color(ink).label(status))
        .child(text(path).key("path").font(font::SMALL).color(theme.text).truncate().shrink())
        .child(spacer())
        .child(head::small_sums(look, file.additions(), file.deletions()))
        .child(text(said).key("showing").font(font::SMALL).color(theme.t.muted_foreground))
        .child(open);
    let edge = theme.t.border.alpha(theme.t.border.a * 0.6);
    let all = col().key("excerpt").w_full().radius(8.0).border(1.0, edge).clip_rounded(8.0);
    Some(all.child(header).child(rows(state, look, access)))
}

/// The file of a piece without a header.
pub fn whole_file<S: 'static>(state: &S, look: &Look, access: Access<S>) -> El {
    rows(state, look, access)
}

#[cfg(test)]
mod tests {
    use rune_kit::diff::LineRef;

    use super::*;
    use crucible_proto::Changes;
    use rune_kit::diff::LineRange;

    use crate::Comment;

    const PATCH: &str = "diff --git a/one b/one\n--- a/one\n+++ b/one\n@@ -10,4 +10,6 @@ fn x\n a\n-b\n-c\n+B\n+C\n+D\n+E\n d\n\
                         @@ -40,2 +42,3 @@\n e\n+f\n g\ndiff --git a/two b/two\n--- a/two\n+++ b/two\n@@ -1 +1 @@\n-a\n+b\n";

    fn cut(removed: bool, from: u32, to: u32) -> Cut {
        Cut { path: "one".into(), lines: Some((from, to)), removed, marks: Vec::new() }
    }

    fn shown(cuts: Vec<Cut>) -> Review {
        let mut review = Review::default();
        review.set_pieces(cuts);
        review.show(Some(Changes { patch: PATCH.into(), ..Changes::default() }));
        review
    }

    fn numbers(review: &Review, piece: usize) -> Vec<(Option<u32>, Option<u32>, String)> {
        let lines = review.pieces[piece].review.diff.files().iter().flat_map(|it| &it.hunks);
        lines.flat_map(|it| &it.lines).map(|it| (it.old, it.new, it.text.trim_end().to_owned())).collect()
    }

    #[test]
    fn an_excerpt_has_its_lines_and_what_was_there_before() {
        let review =
            shown(vec![cut(false, 11, 12), cut(true, 12, 12), cut(false, 13, 44), cut(false, 90, 91)]);
        let line = |old: u32, new: u32, text: &str| {
            let some = |it: u32| Some(it).filter(|it| *it > 0);
            (some(old), some(new), text.to_owned())
        };
        assert_eq!(
            numbers(&review, 0),
            [line(11, 0, "b"), line(12, 0, "c"), line(0, 11, "B"), line(0, 12, "C")]
        );
        let removed =
            [line(12, 0, "c"), line(0, 11, "B"), line(0, 12, "C"), line(0, 13, "D"), line(0, 14, "E")];
        assert_eq!(numbers(&review, 1), removed);
        let both =
            [line(0, 13, "D"), line(0, 14, "E"), line(13, 15, "d"), line(40, 42, "e"), line(0, 43, "f")];
        assert_eq!(numbers(&review, 2)[..5], both);
        assert_eq!((review.pieces[0].shown, review.pieces[0].total), (4, 11));
        assert!(review.has_piece(0) && !review.has_piece(3));
    }

    #[test]
    fn what_is_around_an_excerpt_unfolds_with_the_text_of_its_file() {
        // The first change adds two lines, so the second one is two lines further down.
        let new = |at: usize| match at {
            10 => "a".into(),
            11..=14 => ["B", "C", "D", "E"][at - 11].to_owned(),
            15 => "d".into(),
            42..=44 => ["e", "f", "g"][at - 42].to_owned(),
            _ => format!("line {at}"),
        };
        let text: String = (1..=50).map(|it| new(it) + "\n").collect();
        let mut review = shown(vec![cut(false, 42, 43), cut(false, 13, 44), cut(false, 11, 12)]);
        review.unfold("one", "something else\n");
        assert!(!review.pieces[0].review.diff.can_expand(0));
        review.unfold("one", &text);
        let can = |it: usize| review.pieces[it].review.diff.can_expand(0);
        // There is a change between the lines of the second, so those above it are not all the same.
        assert_eq!([can(0), can(1), can(2)], [true, false, true]);
        let diff = &mut review.pieces[0].review.diff;
        assert_eq!((diff.hidden(0, 0), diff.hidden(0, 1), diff.hidden(0, 2)), (Some(0), Some(39), Some(7)));
        diff.expand(0, 1, diff::Expand::Up);
        assert_eq!(diff.hidden(0, 1), Some(19));
        let said = |side, line| diff.line_text(0, LineRef::new(side, line)).map(str::to_owned);
        assert_eq!(said(Side::New, 41).as_deref(), Some("line 41"));
        assert_eq!(said(Side::Old, 39).as_deref(), Some("line 41"));
        assert_eq!(said(Side::New, 44).as_deref(), Some("g"));
    }

    #[test]
    fn a_whole_file_is_there_even_if_tests_are_left_out() {
        let mut review = Review::default();
        review.show(Some(Changes { patch: PATCH.replace("two", "two.test.ts"), ..Changes::default() }));
        review.hide_tests(true);
        review.set_pieces(vec![Cut { path: "two.test.ts".into(), ..Cut::default() }]);
        assert_eq!(review.piece_sums(0), Some((1, 1)));
    }

    #[test]
    fn comments_on_a_piece_are_comments_on_the_changes() {
        let mut review = shown(vec![cut(false, 11, 12), cut(false, 42, 44)]);
        let at = LineRef::new(Side::New, 12);
        review.comment_on(Some(0), LineRange::line(0, at), &mut Tx::default());
        assert_eq!(review.diff.annotations().len(), 1);
        review.set_comments(vec![Comment { path: "one".into(), from: 12, to: 12, ..Comment::default() }]);
        let counts =
            |it: &Review| it.pieces.iter().map(|it| it.review.diff.annotations().len()).collect::<Vec<_>>();
        assert_eq!(counts(&review), [1, 0]);
        review.set_pieces(vec![cut(false, 42, 44), cut(false, 12, 12)]);
        assert_eq!(counts(&review), [0, 1]);
    }
}
