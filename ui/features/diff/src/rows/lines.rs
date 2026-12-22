//! A line of a change, or two beside each other.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;

use crucible_kit::Look;
use crucible_theme::{Shade, font, icons};
use rune::{Color, Cursor, Drag, El, PointerPress, Shape, Tx, canvas_with, col, el, icon, row, text};
use rune_kit::diff::{DiffMode, DiffRowMeta, DiffState, Line, LineKind, LineRef, Side};

use super::{EDGE, Paper, code};
use crate::Review;
use crate::view::Access;

/// The coloured edge of a line that is new or gone.
const BAR: f32 = 4.0;
/// Below the last line of a file.
pub(crate) const END: f32 = 8.0;

/// One side of a line, as it is drawn.
#[derive(Clone)]
struct Cell<'a> {
    at: LineRef,
    kind: LineKind,
    text: &'a str,
    words: &'a [Range<usize>],
    no_newline: bool,
    picked: bool,
}

/// The line as the patch has it. One that was left out there and is shown now has none.
fn known(diff: &DiffState, file: usize, at: LineRef) -> Option<&Line> {
    let hunks = &diff.files().get(file)?.hunks;
    let start = |it: usize| hunks[it].first(at.side);
    let hunk = (0..hunks.len()).rev().find(|it| start(*it) <= at.line)?;
    // At least as many lines come before it as numbers do.
    let from = (at.line - start(hunk)) as usize;
    hunks[hunk].lines.get(from..)?.iter().find(|it| it.number(at.side) == Some(at.line))
}

/// Which of the two sides of a row are chosen.
fn picked(diff: &DiffState, row: DiffRowMeta) -> [bool; 2] {
    let Some(chosen) = diff.selection().filter(|it| it.file == row.file) else { return [false; 2] };
    let place = |at: LineRef| diff.row_of_line(row.file, at.side, at.line);
    let (Some(a), Some(b)) = (place(chosen.start), place(chosen.end)) else { return [false; 2] };
    if !(a.min(b)..=a.max(b)).contains(&row.index) {
        return [false; 2];
    }
    // In one column it is everything between the two.
    let one = diff.mode() == DiffMode::Unified;
    [Side::Old, Side::New].map(|side| one || side == chosen.start.side || side == chosen.end.side)
}

/// The side at which the keyboard is, if it is in this row.
fn keyed(diff: &DiffState, row: DiffRowMeta) -> Option<Side> {
    let at = diff.cursor().filter(|it| it.file == row.file)?.at;
    let line = if at.side == Side::Old { row.old_line } else { row.new_line };
    (line == Some(at.line)).then_some(at.side)
}

/// What the row shows on its two sides. Where both are the same line, or there is only one column, `true`.
fn sides(diff: &DiffState, row: DiffRowMeta) -> ([Option<Cell<'_>>; 2], bool) {
    let chosen = picked(diff, row);
    let cell = |side: Side, number: Option<u32>, picked: bool| {
        let at = LineRef::new(side, number?);
        let line = known(diff, row.file, at);
        Some(Cell {
            at,
            kind: line.map_or(LineKind::Context, |it| it.kind),
            text: diff.line_text(row.file, at)?,
            words: line.map_or(&[], |it| &it.changes),
            no_newline: line.is_some_and(|it| it.no_newline),
            picked,
        })
    };
    let (old, new) = (cell(Side::Old, row.old_line, chosen[0]), cell(Side::New, row.new_line, chosen[1]));
    let same = [&old, &new].iter().all(|it| it.as_ref().is_none_or(|it| it.kind == LineKind::Context));
    ([old, new], same)
}

/// Whether the file goes on below this row.
pub(crate) fn last(diff: &DiffState, row: DiffRowMeta) -> bool {
    diff.row_meta(row.index + 1).is_none_or(|it| it.file != row.file)
}

/// How high it is, without what is said about it below.
pub(crate) fn height(diff: &DiffState, row: DiffRowMeta, digits: usize, paper: &Paper, wide: f32) -> f32 {
    let ([old, new], _) = sides(diff, row);
    let halves = if paper.split && diff.single_column(row.file).is_none() { 2.0 } else { 1.0 };
    let width = wide / halves - paper.side(digits) - 2.0 * paper.ch;
    let lines = |it: Option<Cell>| it.map_or(1.0, |it| code::lines(it.text, paper, width));
    let end = if last(diff, row) { END } else { 0.0 };
    lines(old).max(lines(new)) * paper.high + end
}

/// The row with everything a pointer can do on it.
pub(crate) fn line<S: 'static>(
    review: &Review,
    row_: DiffRowMeta,
    look: &Look,
    paper: &Paper,
    access: Access<S>,
) -> El {
    let diff = &review.diff;
    let digits = review.digits(row_.file);
    let single = diff.single_column(row_.file);
    let marks = |side: Side, number: Option<u32>| {
        number.map_or_else(Vec::new, |it| review.marks(row_.file, LineRef::new(side, it)))
    };
    let found = [marks(Side::Old, row_.old_line), marks(Side::New, row_.new_line)];
    let mut version = DefaultHasher::new();
    for (range, mark) in found.iter().flatten() {
        (range, mark).hash(&mut version);
    }
    let last = last(diff, row_);
    let version = (
        (paper.seed, diff.rev(), digits, last),
        (picked(diff, row_), keyed(diff, row_), review.copied_side(), version.finish()),
        (row_.file, row_.old_line, row_.new_line),
    );
    rune::memo(format!("line-{}-{}", review.serial, row_.index), version, || {
        let ([old, new], same) = sides(diff, row_);
        let part = |cell: Option<Cell>, side: Side, found: &Vec<_>| match cell {
            Some(it) => half(review, row_, it, side, found.clone(), digits, look, paper, access),
            None => missing(row_, digits, paper),
        };
        let line = match (paper.split, single) {
            (true, None) => row()
                .items_stretch()
                .child(part(old, Side::Old, &found[0]).key("old").w_frac(0.5))
                .child(part(new, Side::New, &found[1]).key("new").w_frac(0.5)),
            // A line that stayed has the number it has now.
            (false, _) if same => part(new.or(old), Side::New, &found[1]),
            _ => match (old, new) {
                (Some(old), None) => part(Some(old), Side::Old, &found[0]),
                (_, new) => part(new, Side::New, &found[1]),
            },
        };
        let line = if last { line.mb(END) } else { line };
        // Halves stay in sight and shift their code instead.
        if paper.split && paper.wide > 0.0 { line.w(paper.wide).sticky_left(0.0) } else { line.w_full() }
    })
}

#[expect(clippy::too_many_arguments)]
fn half<S: 'static>(
    review: &Review,
    row_: DiffRowMeta,
    cell: Cell,
    side: Side,
    found: Vec<(Range<usize>, rune_kit::diff::Mark)>,
    digits: usize,
    look: &Look,
    paper: &Paper,
    access: Access<S>,
) -> El {
    let (shades, texts, file) = (&paper.shades, look.texts, row_.file);
    let own: Option<&Shade> = match cell.kind {
        LineKind::Added => Some(&shades.added),
        LineKind::Removed => Some(&shades.removed),
        LineKind::Context => None,
    };
    let shade = if cell.picked { Some(&shades.picked) } else { own };
    let fills = shade.map_or((shades.ground, shades.ground_on), |it| (it.line, it.line_on));
    let sides = shade.map_or((shades.ground, shades.ground_on), |it| (it.side, it.side_on));
    let ink = shade.map_or(shades.number, |it| it.number);
    let wide = paper.side(digits);
    let (at, own_paper) = (cell.at, paper.clone());
    let number = row()
        .key("number")
        .w(wide)
        .self_stretch()
        .items_start()
        .justify_end()
        .fill(sides.0)
        .group_fill(sides.1)
        .border_sides([0.0, EDGE, 0.0, 0.0], shades.ground)
        .pr(paper.ch + EDGE)
        .cursor(Cursor::Pointer)
        .a11y_hidden()
        .children(bar(cell.kind, cell.picked, own, shades.picked.bar))
        .child(text(at.line.to_string()).key("n").font(paper.font).color(ink))
        .on_drag(move |state: &mut S, drag: &mut Drag, tx: &mut Tx| {
            access.shown_mut(state).pull_number(row_, at, drag, &own_paper, tx);
        });
    let number = if paper.wrap || paper.split { number } else { number.sticky_left(0.0) };
    let marked = code::Marked {
        words: cell.words,
        word: own.map_or(Color::TRANSPARENT, |it| it.word),
        found,
        copied: !paper.split || review.copied_side() == side,
    };
    let written = code::code(&review.diff, file, at, cell.text, marked, paper);
    let shifts = paper.split && !paper.wrap;
    let written = if shifts { written.live_offset(&review.along.0) } else { written };
    let end = cell.no_newline.then(|| {
        let words = text(texts.no_newline).key("end").font(font::TINY).color(shades.gap_text);
        words.wrap().pb(2.0)
    });
    let body = col()
        .key("code")
        .grow(1.0)
        .min_w(0.0)
        .px(paper.ch)
        .on_hover_change(move |state: &mut S, inside, tx: &mut Tx| {
            if !(inside && access.shown_mut(state).copy_from(side)) {
                tx.live_only();
            }
        })
        .child(written)
        .children(end);
    let body = if shifts { body.items_start().clip_soft(0.0) } else { body };
    let what = match cell.kind {
        LineKind::Added => texts.line_added,
        LineKind::Removed => texts.line_removed,
        LineKind::Context => texts.line,
    };
    let plus = row()
        .key("comment")
        .absolute(wide - EDGE - paper.ch, 0.0)
        .size(paper.high, paper.high)
        .center()
        .radius(4.0)
        .fill(shades.picked.bar)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(texts.comment_lines)
        .group_opacity(0.0, 1.0)
        .child(icon(&icons::PLUS, 14.0).color(shades.ground))
        .on_press(move |state: &mut S, tx: &mut Tx| {
            (access.write)(state).comment_at(access.piece, file, at, tx)
        });
    let keyed = keyed(&review.diff, row_).is_some_and(|it| it == side || !paper.split);
    let ring =
        || el().key("ring").absolute(0.0, 0.0).w_full().h_full().border(1.0, paper.focus).a11y_hidden();
    let line = row()
        .min_h(paper.high)
        .min_w(0.0)
        .items_start()
        .fill(fills.0)
        .hover_fill(fills.1)
        .hover_group()
        .role("listitem")
        .focus_selected(cell.picked)
        .label(format!("{what} {}: {}", at.line, cell.text))
        .child(number)
        .child(body)
        .children(keyed.then(ring))
        .children(access.can_comment.then_some(plus));
    // What the menu offers is for the changes as a whole.
    if access.piece.is_some() {
        return line;
    }
    line.on_secondary_press(move |state: &mut S, press: PointerPress, _: &mut Tx| {
        (access.write)(state).offer_line(row_, at, press);
    })
}

/// Solid where something is new, and in stripes where something is gone.
fn bar(kind: LineKind, picked: bool, own: Option<&Shade>, chosen: Color) -> Option<El> {
    let place = |it: El| it.key("bar").absolute(0.0, 0.0).w(BAR).h_full().a11y_hidden();
    match (kind, own) {
        _ if picked => Some(place(el().fill(chosen))),
        (LineKind::Removed, Some(shade)) => {
            let Shade { bar, stripe, .. } = *shade;
            let stripes = canvas_with(move |[wide, high], _| {
                let lines = (0..(high / 2.0).ceil() as usize).map(|it| it as f32 * 2.0);
                lines.fold(Shape::new(), |shape, y| shape.rect([0.0, y, wide, 1.0], bar))
            });
            Some(place(stripes.fill(stripe)))
        }
        (_, Some(shade)) => Some(place(el().fill(shade.bar))),
        _ => None,
    }
}

/// Where only the other half has a line.
fn missing(row_: DiffRowMeta, digits: usize, paper: &Paper) -> El {
    // Steps between two lines, along the row and across it, so that they go on in the next row.
    const STEP: f32 = 8.0;
    let (shades, high) = (&paper.shades, paper.high);
    let (ink, from) = (shades.hatch, (row_.index as f32 * high) % STEP);
    let hatch = canvas_with(move |[wide, high], _| {
        let count = ((wide + high) / STEP).ceil() as usize + 1;
        (0..count).fold(Shape::new(), |shape, it| {
            let x = it as f32 * STEP - from;
            // A little further on both ends, so that none ends within the row.
            let points: [[f32; 2]; 2] = [[x + 1.0, -1.0], [x - high - 1.0, high + 1.0]];
            shape.stroke(points, std::f32::consts::SQRT_2, ink)
        })
    });
    row()
        .min_h(high)
        .min_w(0.0)
        .items_stretch()
        .a11y_hidden()
        .child(
            el().key("number")
                .w(paper.side(digits))
                .fill(shades.empty)
                .border_sides([0.0, EDGE, 0.0, 0.0], shades.ground),
        )
        .child(
            col()
                .key("hatch")
                .grow(1.0)
                .min_w(0.0)
                .fill(shades.ground)
                .clip_soft(0.0)
                .child(hatch.w_full().grow(1.0)),
        )
}
