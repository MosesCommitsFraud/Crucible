//! What a terminal shows, made from the output of its program. The daemon and every window that shows the
//! terminal have their own: the daemon's answers what the program asks, and [`Screen::replay`] makes another one
//! show the same.

mod input;
mod replay;
mod row;
mod search;

use std::ops::Range;
use std::sync::{Arc, Mutex, PoisonError};

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Config, Osc52, TermMode, viewport_to_point};
use alacritty_terminal::vte::ansi::{CursorShape, NamedColor, Processor, Rgb, Timeout};
use alacritty_terminal::vte::{self, Params, Perform};
use alacritty_terminal::{Grid, Term};

pub use input::{Button, Held, Key, Press};
pub use row::{Color, Row, Run, Style, Underline};
pub use search::Hits;

/// How many lines above the screen are kept.
pub const HISTORY: usize = 5_000;
/// A program cannot make a title longer than this.
const TITLE: usize = 200;
/// Less would not hold a wide character, and far more than any screen only costs memory.
const SIDES: std::ops::RangeInclusive<u16> = 2..=1_000;

pub struct Screen {
    term: Term<Reports>,
    parser: Processor<Never>,
    reports: Reports,
    title: String,
    colors: Option<Colors>,
    margins: (vte::Parser, Margins),
}

/// What the window draws text with, for programs that ask whether it is light or dark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors {
    pub text: (u8, u8, u8),
    pub back: (u8, u8, u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Block,
    Underline,
    Beam,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub column: u16,
    pub row: u16,
    pub shape: Shape,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Select {
    Letters,
    Words,
    Lines,
}

/// Columns of one row in view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub row: u16,
    pub columns: Range<u16>,
}

impl Screen {
    pub fn new(columns: u16, rows: u16) -> Self {
        let reports = Reports::default();
        // Output must not reach the clipboard on its own.
        let config = Config { scrolling_history: HISTORY, osc52: Osc52::Disabled, ..Config::default() };
        Self {
            term: Term::new(config, &Size::new(columns, rows), reports.clone()),
            parser: Processor::new(),
            reports,
            title: String::new(),
            colors: None,
            margins: Default::default(),
        }
    }

    /// Takes output of the program. What it returns is for the program's input, from exactly one screen.
    pub fn feed(&mut self, output: &[u8]) -> Vec<u8> {
        self.parser.advance(&mut self.term, output);
        self.margins.0.advance(&mut self.margins.1, output);
        let mut answer = Vec::new();
        for event in self.reports.take() {
            match event {
                Event::PtyWrite(text) => answer.extend(text.into_bytes()),
                Event::ColorRequest(index, format) => {
                    let Some(colors) = self.colors else { continue };
                    let color = match index {
                        it if it == NamedColor::Background as usize => colors.back,
                        it if it == NamedColor::Foreground as usize => colors.text,
                        it if it == NamedColor::Cursor as usize => colors.text,
                        _ => continue,
                    };
                    answer.extend(format(Rgb { r: color.0, g: color.1, b: color.2 }).into_bytes());
                }
                Event::Title(title) => {
                    self.title = title.chars().filter(|it| !it.is_control()).take(TITLE).collect();
                }
                Event::ResetTitle => self.title.clear(),
                _ => {}
            }
        }
        answer
    }

    /// Long lines are broken anew.
    pub fn resize(&mut self, columns: u16, rows: u16) {
        let size = Size::new(columns, rows);
        if (self.columns(), self.rows()) != (size.columns as u16, size.rows as u16) {
            self.term.resize(size);
            self.margins.1 = Margins::default();
        }
    }

    pub fn columns(&self) -> u16 {
        self.term.columns() as u16
    }

    pub fn rows(&self) -> u16 {
        self.term.screen_lines() as u16
    }

    /// As the program set it, empty if it did not.
    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn set_colors(&mut self, colors: Colors) {
        self.colors = Some(colors);
    }

    /// `None` while the program hides it or it is scrolled out of view.
    pub fn cursor(&self) -> Option<Cursor> {
        let shape = match self.term.cursor_style().shape {
            CursorShape::Underline => Shape::Underline,
            CursorShape::Beam => Shape::Beam,
            CursorShape::Hidden => return None,
            CursorShape::Block | CursorShape::HollowBlock => Shape::Block,
        };
        let (point, below) = (self.grid().cursor.point, self.scrolled());
        let row = u16::try_from(point.line.0).ok()?.checked_add(u16::try_from(below).ok()?)?;
        let shown = self.term.mode().contains(TermMode::SHOW_CURSOR) && row < self.rows();
        shown.then_some(Cursor { column: point.column.0 as u16, row, shape })
    }

    /// One of the rows in view, counted from the top.
    pub fn row(&self, row: u16) -> Row {
        self.beyond(row.into()).unwrap_or_default()
    }

    /// The same for a row above or below those in view, if there is one.
    pub fn beyond(&self, row: i32) -> Option<Row> {
        let (line, grid) = (self.line(row), self.grid());
        (grid.topmost_line()..=grid.bottommost_line()).contains(&line).then(|| row::read(&grid[line]))
    }

    /// Looks at the line that is in this place, also if it was broken to fit. `find` gets it with the byte of the
    /// place, and says which bytes belong together. Returns the rows and columns of those in view.
    pub fn find_at<T>(
        &self,
        column: u16,
        row: u16,
        find: impl FnOnce(&str, usize) -> Option<(Range<usize>, T)>,
    ) -> Option<(Vec<Part>, T)> {
        if column >= self.columns() || row >= self.rows() {
            return None;
        }
        let (asked, _) = self.place(column, row, false);
        let grid = self.grid();
        let mut first = asked.line;
        while first > grid.topmost_line() && row::wraps(&grid[first - 1]) {
            first -= 1;
        }
        let (mut text, mut letters, mut at) = (String::new(), Vec::new(), None);
        let mut line = first;
        loop {
            for column in 0..row::filled(&grid[line]) {
                let cell = &grid[line][Column(column)];
                if cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                    continue;
                }
                let wide = 1 + usize::from(cell.flags.contains(Flags::WIDE_CHAR));
                if line == asked.line && (column..column + wide).contains(&asked.column.0) {
                    at = Some(text.len());
                }
                letters.push((text.len(), line, column, column + wide));
                text.push(cell.c);
            }
            if !row::wraps(&grid[line]) || line >= grid.bottommost_line() {
                break;
            }
            line += 1;
        }
        let (bytes, found) = find(&text, at?)?;
        let mut parts: Vec<Part> = Vec::new();
        for (_, line, from, to) in letters.into_iter().filter(|it| bytes.contains(&it.0)) {
            let row = line.0 + self.scrolled() as i32;
            let Some(row) = u16::try_from(row).ok().filter(|it| *it < self.rows()) else { continue };
            match parts.last_mut() {
                Some(part) if part.row == row => part.columns.end = to as u16,
                _ => parts.push(Part { row, columns: from as u16..to as u16 }),
            }
        }
        Some((parts, found))
    }

    /// How many lines there are above the screen.
    pub fn above(&self) -> usize {
        self.term.history_size()
    }

    /// How many lines the view is above the end. New output does not move what is in view.
    pub fn scrolled(&self) -> usize {
        self.grid().display_offset()
    }

    /// Whether a program fills the screen with a page of its own, which has nothing above it.
    pub fn is_full(&self) -> bool {
        self.term.mode().contains(TermMode::ALT_SCREEN)
    }

    /// Up if positive.
    pub fn scroll(&mut self, lines: i32) {
        self.term.scroll_display(Scroll::Delta(lines));
    }

    pub fn scroll_to_end(&mut self) {
        self.term.scroll_display(Scroll::Bottom);
    }

    /// Starts a selection at a place in view. `right` is the right half of its column.
    pub fn select(&mut self, kind: Select, column: u16, row: u16, right: bool) {
        let kind = match kind {
            Select::Letters => SelectionType::Simple,
            Select::Words => SelectionType::Semantic,
            Select::Lines => SelectionType::Lines,
        };
        let (point, side) = self.place(column, row, right);
        self.term.selection = Some(Selection::new(kind, point, side));
    }

    pub fn select_to(&mut self, column: u16, row: u16, right: bool) {
        let (point, side) = self.place(column, row, right);
        if let Some(selection) = &mut self.term.selection {
            selection.update(point, side);
        }
    }

    /// With what is above the screen.
    pub fn select_all(&mut self) {
        let grid = self.grid();
        let first = Point::new(grid.topmost_line(), Column(0));
        let last = Point::new(grid.bottommost_line(), grid.last_column());
        let mut selection = Selection::new(SelectionType::Simple, first, Side::Left);
        selection.update(last, Side::Right);
        self.term.selection = Some(selection);
    }

    pub fn select_nothing(&mut self) {
        self.term.selection = None;
    }

    /// Lines that were only broken to fit are one line in it.
    pub fn selected(&self) -> Option<String> {
        self.term.selection_to_string().filter(|it| !it.is_empty())
    }

    /// The selected columns of a row, counted from the first in view.
    pub fn selected_in(&self, row: i32) -> Option<Range<u16>> {
        let range = self.term.selection.as_ref()?.to_range(&self.term)?;
        let line = self.line(row);
        if !(range.start.line..=range.end.line).contains(&line) {
            return None;
        }
        let start = if line == range.start.line { range.start.column.0 as u16 } else { 0 };
        let end = if line == range.end.line { range.end.column.0 as u16 + 1 } else { self.columns() };
        (start < end).then_some(start..end)
    }

    fn line(&self, row: i32) -> Line {
        Line(row - self.scrolled() as i32)
    }

    fn place(&self, column: u16, row: u16, right: bool) -> (Point, Side) {
        let (column, row) = (column.min(self.columns() - 1), row.min(self.rows() - 1));
        let point = Point::new(usize::from(row), Column(column.into()));
        let side = if right { Side::Right } else { Side::Left };
        (viewport_to_point(self.scrolled(), point), side)
    }

    fn grid(&self) -> &Grid<alacritty_terminal::term::cell::Cell> {
        self.term.grid()
    }
}

#[derive(Clone, Copy)]
struct Size {
    columns: usize,
    rows: usize,
}

impl Size {
    fn new(columns: u16, rows: u16) -> Self {
        let within = |it: u16| usize::from(it.clamp(*SIDES.start(), *SIDES.end()));
        Self { columns: within(columns), rows: within(rows) }
    }
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.rows
    }

    fn screen_lines(&self) -> usize {
        self.rows
    }

    fn columns(&self) -> usize {
        self.columns
    }
}

#[derive(Clone, Default)]
struct Reports(Arc<Mutex<Vec<Event>>>);

impl Reports {
    fn take(&self) -> Vec<Event> {
        std::mem::take(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl EventListener for Reports {
    fn send_event(&self, event: Event) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).push(event);
    }
}

/// Everything takes effect at once. Holding back what a program marks as one update would need a clock, and a
/// window draws far less often than output arrives anyway.
#[derive(Default)]
struct Never;

impl Timeout for Never {
    fn set_timeout(&mut self, _: std::time::Duration) {}

    fn clear_timeout(&mut self) {}

    fn pending_timeout(&self) -> bool {
        false
    }
}

/// The rows that scroll, counted from 1, which the emulator knows but does not tell.
#[derive(Default)]
struct Margins(Option<(u16, u16)>);

impl Perform for Margins {
    fn csi_dispatch(&mut self, params: &Params, between: &[u8], _: bool, action: char) {
        let mut params = params.iter().filter_map(|it| it.first().copied());
        match (action, between) {
            ('r', []) => {
                let top = params.next().unwrap_or(0).max(1);
                let bottom = params.next().filter(|it| *it > 0).unwrap_or(u16::MAX);
                if top < bottom {
                    self.0 = Some((top, bottom)).filter(|it| *it != (1, u16::MAX));
                }
            }
            // Switching the number of columns also resets them.
            ('h' | 'l', [b'?']) if params.any(|it| it == 3) => self.0 = None,
            _ => {}
        }
    }

    fn esc_dispatch(&mut self, between: &[u8], _: bool, byte: u8) {
        if between.is_empty() && byte == b'c' {
            self.0 = None;
        }
    }
}

#[cfg(test)]
mod tests;
