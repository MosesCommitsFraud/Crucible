use std::ops::RangeInclusive;

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::cell::Flags;

use crate::{Part, Screen, row};

/// Where words are that the user looks for.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Hits {
    pub count: usize,
    /// The one that is selected, counted from the top.
    pub current: Option<usize>,
    /// Those in view, without the selected one.
    pub parts: Vec<Part>,
}

impl Screen {
    /// Looks for words in everything that is kept.
    pub fn hits(&self, words: &str) -> Hits {
        let found = self.find(words);
        let current = self.selection().and_then(|it| found.iter().position(|found| *found == it));
        let view = -(self.scrolled() as i32);
        let view = Line(view)..Line(view + i32::from(self.rows()));
        let mut parts = Vec::new();
        for (at, hit) in found.iter().enumerate() {
            if Some(at) == current || *hit.end() < Point::new(view.start, Column(0)) {
                continue;
            }
            if hit.start().line >= view.end {
                break;
            }
            for line in hit.start().line.max(view.start).0..=hit.end().line.min(view.end - 1).0 {
                let start = if line == hit.start().line.0 { hit.start().column.0 } else { 0 };
                let end =
                    if line == hit.end().line.0 { hit.end().column.0 + 1 } else { self.columns().into() };
                let row = (line - view.start.0) as u16;
                parts.push(Part { row, columns: start as u16..end as u16 });
            }
        }
        Hits { count: found.len(), current, parts }
    }

    /// Selects the words where they come next, and shows them. After the last comes the first. Without a
    /// selection, it begins at the end. With `stay`, they may also be where the selection is, or come before.
    pub fn seek(&mut self, words: &str, back: bool, stay: bool) {
        let found = self.find(words);
        let from = self.selection().map(|it| *it.start());
        let next = match from {
            None => found.last(),
            Some(from) if stay => found.iter().rfind(|it| *it.start() <= from).or(found.last()),
            Some(from) if back => found.iter().rfind(|it| *it.start() < from).or(found.last()),
            Some(from) => found.iter().find(|it| *it.start() > from).or(found.first()),
        };
        let Some(hit) = next else { return };
        let mut selection = Selection::new(SelectionType::Simple, *hit.start(), Side::Left);
        selection.update(*hit.end(), Side::Right);
        self.term.selection = Some(selection);
        let row = hit.start().line.0 + self.scrolled() as i32;
        if !(0..i32::from(self.rows())).contains(&row) {
            // To the middle, where what is around it can be seen too.
            self.scroll(i32::from(self.rows()) / 2 - row);
        }
    }

    fn selection(&self) -> Option<RangeInclusive<Point>> {
        let range = self.term.selection.as_ref()?.to_range(&self.term)?;
        Some(range.start..=range.end)
    }

    /// The places from the top on, also across lines that were only broken to fit. Upper and lower case are the
    /// same.
    fn find(&self, words: &str) -> Vec<RangeInclusive<Point>> {
        let words: Vec<char> = words.chars().map(small).collect();
        let Some(first) = words.first() else { return Vec::new() };
        let grid = self.term.grid();
        let (mut found, mut text, mut places) = (Vec::new(), Vec::new(), Vec::new());
        for line in grid.topmost_line().0..=grid.bottommost_line().0 {
            let cells = &grid[Line(line)];
            for column in 0..row::filled(cells) {
                let cell = &cells[Column(column)];
                if cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                    continue;
                }
                text.push(small(cell.c));
                places.push((Point::new(Line(line), Column(column)), cell.flags.contains(Flags::WIDE_CHAR)));
            }
            if row::wraps(cells) && line < grid.bottommost_line().0 {
                continue;
            }
            let mut at = 0;
            while let Some(next) = text[at..].iter().position(|it| it == first) {
                at += next;
                if !text[at..].starts_with(&words) {
                    at += 1;
                    continue;
                }
                let (mut end, wide) = places[at + words.len() - 1];
                end.column += usize::from(wide);
                found.push(places[at].0..=end);
                at += words.len();
            }
            text.clear();
            places.clear();
        }
        found
    }
}

fn small(letter: char) -> char {
    if letter.is_ascii() {
        return letter.to_ascii_lowercase();
    }
    // What becomes more than one letter stays as it is, so that each cell has one.
    let mut small = letter.to_lowercase();
    if small.len() == 1 { small.next().unwrap_or(letter) } else { letter }
}
