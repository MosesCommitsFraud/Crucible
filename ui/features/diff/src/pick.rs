//! Choosing lines: by a press on their numbers, with Shift held for all up to there, or by pulling along them.

use rune::{Drag, Phase, PointerPress, Tx};
use rune_kit::diff::{DiffRowKind, DiffRowMeta, LineRange, LineRef, Side};

use crate::rows::{Paper, lines};
use crate::{Review, head};

/// A press on a number that has not ended.
pub(crate) struct Pull {
    from: LineRef,
    /// What was chosen before it.
    before: Option<LineRange>,
    /// It is the only chosen line, and no longer is if nothing else happens.
    clears: bool,
}

/// What the user pointed at with the other button.
#[derive(Clone)]
pub(crate) enum Offered {
    File(usize),
    Line { row: DiffRowMeta, at: LineRef },
}

impl Offered {
    pub(crate) fn file(&self) -> usize {
        match self {
            Self::File(file) => *file,
            Self::Line { row, .. } => row.file,
        }
    }
}

impl Review {
    /// Lines are copied from the side the pointer was last on. Whether that is another one now.
    pub(crate) fn copy_from(&mut self, side: Side) -> bool {
        std::mem::replace(&mut self.copied, side) != side && self.is_split()
    }

    pub(crate) fn copied_side(&self) -> Side {
        self.copied
    }

    pub(crate) fn offer_line(&mut self, row: DiffRowMeta, at: LineRef, press: PointerPress) {
        self.offered = Some((Offered::Line { row, at }, press));
    }

    pub(crate) fn offer_file(&mut self, file: usize, press: PointerPress) {
        self.offered = Some((Offered::File(file), press));
    }

    /// The chosen lines if this is one of them, or this one alone.
    pub(crate) fn lines_at(&self, file: usize, at: LineRef) -> LineRange {
        let place = |it: LineRef| self.diff.row_of_line(file, it.side, it.line);
        let holds = |it: &LineRange| {
            let ends = place(it.start).zip(place(it.end));
            let own = place(at);
            it.file == file && ends.zip(own).is_some_and(|((a, b), it)| (a.min(b)..=a.max(b)).contains(&it))
        };
        self.diff.selection().filter(holds).unwrap_or(LineRange::line(file, at))
    }

    pub(crate) fn comment_at(&mut self, piece: Option<usize>, file: usize, at: LineRef, tx: &mut Tx) {
        let shown = piece.and_then(|it| self.pieces.get(it)).map_or(&*self, |it| &it.review);
        self.comment_on(piece, shown.lines_at(file, at), tx);
    }

    pub(crate) fn pull_number(
        &mut self,
        row: DiffRowMeta,
        at: LineRef,
        drag: &Drag,
        paper: &Paper,
        tx: &mut Tx,
    ) {
        let chosen = self.diff.selection().filter(|it| it.file == row.file);
        match drag.phase {
            Phase::Down => {
                let one = LineRange::line(row.file, at);
                let from = chosen.filter(|_| tx.mods().shift).map_or(at, |it| it.start);
                let clears = chosen == Some(one);
                self.pull = Some(Pull { from, before: self.diff.selection(), clears });
                self.diff.set_selection(Some(LineRange { file: row.file, start: from, end: at }));
            }
            Phase::Move => {
                let Some(from) = self.pull.as_ref().map(|it| it.from) else { return };
                let Some(to) = self.line_below(row, at.side, drag.y, paper) else { return };
                if to != at
                    && let Some(pull) = &mut self.pull
                {
                    pull.clears = false;
                }
                self.diff.set_selection(Some(LineRange { file: row.file, start: from, end: to }));
            }
            Phase::Up => match self.pull.take() {
                Some(it) if drag.cancelled() => self.diff.set_selection(it.before),
                Some(it) if it.clears => self.diff.set_selection(None),
                _ => {}
            },
        }
    }

    /// The line of the same file so far below the top of a row, or above it.
    fn line_below(&self, from: DiffRowMeta, side: Side, mut y: f32, paper: &Paper) -> Option<LineRef> {
        let digits = self.digits(from.file);
        let wide = self.wide;
        let high = |row: DiffRowMeta| match row.kind {
            DiffRowKind::Line => lines::height(&self.diff, row, digits, paper, wide),
            DiffRowKind::Gap(_) => crate::rows::gaps::HIGH,
            _ => head::HIGH,
        };
        let within = |index: usize| self.diff.row_meta(index).filter(|it| it.file == from.file);
        let mut row = from;
        while y < 0.0 {
            let Some(before) = row.index.checked_sub(1).and_then(within) else { break };
            row = before;
            y += high(row);
        }
        while y >= high(row) {
            y -= high(row);
            let Some(next) = within(row.index + 1) else { break };
            row = next;
        }
        let of = |side: Side| {
            let line = if side == Side::Old { row.old_line } else { row.new_line };
            line.map(|it| LineRef::new(side, it))
        };
        let other = if side == Side::Old { Side::New } else { Side::Old };
        of(side).or_else(|| of(other).filter(|_| !self.is_split()))
    }
}
