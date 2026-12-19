use std::fmt::Write;

use alacritty_terminal::Grid;
use alacritty_terminal::grid::{Cursor, Dimensions};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::vte::ansi::{CharsetIndex, CursorShape, StandardCharset};

use crate::row::{self, Color, Style, Underline};
use crate::{Margins, Screen};

/// Modes that are off at first.
const ON: [(TermMode, &str); 11] = [
    (TermMode::APP_CURSOR, "\x1b[?1h"),
    (TermMode::APP_KEYPAD, "\x1b="),
    (TermMode::MOUSE_REPORT_CLICK, "\x1b[?1000h"),
    (TermMode::MOUSE_DRAG, "\x1b[?1002h"),
    (TermMode::MOUSE_MOTION, "\x1b[?1003h"),
    (TermMode::FOCUS_IN_OUT, "\x1b[?1004h"),
    (TermMode::UTF8_MOUSE, "\x1b[?1005h"),
    (TermMode::SGR_MOUSE, "\x1b[?1006h"),
    (TermMode::BRACKETED_PASTE, "\x1b[?2004h"),
    (TermMode::LINE_FEED_NEW_LINE, "\x1b[20h"),
    (TermMode::INSERT, "\x1b[4h"),
];
/// Modes that are on at first.
const OFF: [(TermMode, &str); 3] = [
    (TermMode::SHOW_CURSOR, "\x1b[?25l"),
    (TermMode::LINE_WRAP, "\x1b[?7l"),
    (TermMode::ALTERNATE_SCROLL, "\x1b[?1007l"),
];

impl Screen {
    /// Output that makes a new screen of the same size show the same, with the lines above it, and then go on
    /// the same way. Links and the selection are not in it.
    pub fn replay(&mut self) -> Vec<u8> {
        let mode = *self.term.mode();
        let mut out = String::new();
        if mode.contains(TermMode::ALT_SCREEN) {
            // The other screen can only be read while it is in front, and this one is cleared by that.
            let front = self.term.grid().clone();
            self.term.swap_alt();
            let back = self.term.grid();
            draw(back, &mut out);
            place(back, &back.cursor, 0, &mut out);
            self.term.swap_alt();
            *self.term.grid_mut() = front;
            out += "\x1b[?1049h\x1b[H";
        }
        let grid = self.term.grid();
        draw(grid, &mut out);
        let Margins(margins) = self.margins.1;
        if let Some((top, bottom)) = margins {
            let _ = write!(out, "\x1b[{top};{}r", bottom.min(self.rows()));
        }
        place(grid, &grid.saved_cursor, 0, &mut out);
        out += "\x1b7";
        // With this mode, places are counted from the first row that scrolls.
        let origin = mode.contains(TermMode::ORIGIN);
        if origin {
            out += "\x1b[?6h";
        }
        let first = margins.filter(|_| origin).map_or(0, |it| i32::from(it.0) - 1);
        place(grid, &grid.cursor, first, &mut out);
        out.extend(ON.iter().filter(|it| mode.contains(it.0)).map(|it| it.1));
        out.extend(OFF.iter().filter(|it| !mode.contains(it.0)).map(|it| it.1));
        let style = self.term.cursor_style();
        let shape = match style.shape {
            CursorShape::Underline => 4,
            CursorShape::Beam => 6,
            _ => 2,
        };
        let _ = write!(out, "\x1b[{} q", shape - u8::from(style.blinking));
        if !self.title().is_empty() {
            let _ = write!(out, "\x1b]2;{}\x07", self.title());
        }
        out.into_bytes()
    }
}

/// Every line from the oldest to the last, so that the same ones end up above the screen.
fn draw(grid: &Grid<Cell>, out: &mut String) {
    let (first, last) = (grid.topmost_line().0, grid.bottommost_line().0);
    let mut style = Style::default();
    for line in first..=last {
        let cells = &grid[Line(line)];
        let filled = row::filled(cells);
        for column in 0..filled {
            let cell = &cells[Column(column)];
            if !cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                letter(cell, &mut style, out);
            }
        }
        if line == last {
            break;
        }
        if !row::wraps(cells) {
            // Lines that scroll in would take over the background.
            change(&mut style, Style::default(), out);
            *out += "\r\n";
        } else if row::filled(&grid[Line(line + 1)]) == 0 {
            // Only a character breaks a line that is too long, but here the rest of it was erased.
            change(&mut style, Style::default(), out);
            *out += " \r\x1b[K";
        }
    }
    change(&mut style, Style::default(), out);
}

fn letter(cell: &Cell, style: &mut Style, out: &mut String) {
    change(style, cell.into(), out);
    // A tab would jump over the columns after it.
    out.push(if cell.c == '\t' { ' ' } else { cell.c });
    out.extend(cell.zerowidth().unwrap_or_default());
}

fn change(style: &mut Style, to: Style, out: &mut String) {
    if *style != to {
        *style = to;
        *out += &set(to);
    }
}

/// The cursor, and what the next character is written with.
fn place(grid: &Grid<Cell>, cursor: &Cursor<Cell>, first: i32, out: &mut String) {
    let (line, column) = (cursor.point.line, cursor.point.column);
    let mut style = Style::default();
    // After the last column, the next character goes to the next row. Only writing there leads to that.
    let waits = cursor.input_needs_wrap && column == grid.last_column();
    let wide = waits && grid[line][column].flags.contains(Flags::WIDE_CHAR_SPACER);
    let at = column.0 - usize::from(wide && column.0 > 0);
    let _ = write!(out, "\x1b[{};{}H", (line.0 - first).max(0) + 1, at + 1);
    if waits {
        letter(&grid[line][Column(at)], &mut style, out);
    }
    *out += &set((&cursor.template).into());
    if cursor.charsets[CharsetIndex::G0] == StandardCharset::SpecialCharacterAndLineDrawing {
        *out += "\x1b(0";
    } else {
        *out += "\x1b(B";
    }
}

fn set(style: Style) -> String {
    let mut out = String::from("\x1b[0");
    let flags = [
        (style.bold, ";1"),
        (style.dim, ";2"),
        (style.italic, ";3"),
        (style.inverse, ";7"),
        (style.hidden, ";8"),
        (style.struck, ";9"),
    ];
    out.extend(flags.iter().filter(|it| it.0).map(|it| it.1));
    out += match style.underline {
        None => "",
        Some(Underline::Single) => ";4",
        Some(Underline::Double) => ";4:2",
        Some(Underline::Curly) => ";4:3",
        Some(Underline::Dotted) => ";4:4",
        Some(Underline::Dashed) => ";4:5",
    };
    for (color, plain, bright, other) in [(style.text, 30, 90, 38), (style.back, 40, 100, 48)] {
        let _ = match color {
            Color::Plain => Ok(()),
            Color::Palette(it @ 0..8) => write!(out, ";{}", plain + i32::from(it)),
            Color::Palette(it @ 8..16) => write!(out, ";{}", bright + i32::from(it) - 8),
            Color::Palette(it) => write!(out, ";{other};5;{it}"),
            Color::Rgb(r, g, b) => write!(out, ";{other};2;{r};{g};{b}"),
        };
    }
    out.push('m');
    out
}
