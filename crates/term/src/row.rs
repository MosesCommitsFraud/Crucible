use alacritty_terminal::grid::{GridCell, Row as Line};
use alacritty_terminal::index::Column;
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::vte::ansi::{Color as Set, NamedColor};

/// Text to draw, without the empty columns at its end.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub runs: Vec<Run>,
    /// The line goes on in the next row.
    pub wraps: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub column: u16,
    pub columns: u16,
    pub text: String,
    /// One character that may not be as wide as its columns. Any other run has one character per column.
    pub alone: bool,
    pub style: Style,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub text: Color,
    pub back: Color,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: Option<Underline>,
    pub struck: bool,
    /// Text and background change places.
    pub inverse: bool,
    pub hidden: bool,
}

impl Style {
    /// Whether nothing is behind the text.
    pub fn is_bare(&self) -> bool {
        self.back == Color::Plain && !self.inverse
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Color {
    /// The window's own.
    #[default]
    Plain,
    /// The first 16 belong to the theme.
    Palette(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Underline {
    Single,
    Double,
    Curly,
    Dotted,
    Dashed,
}

/// The number of columns up to the last one with something in it.
pub(crate) fn filled(line: &Line<Cell>) -> usize {
    (0..line.len()).rev().find(|at| !line[Column(*at)].is_empty()).map_or(0, |last| last + 1)
}

pub(crate) fn wraps(line: &Line<Cell>) -> bool {
    line.len().checked_sub(1).is_some_and(|last| line[Column(last)].flags.contains(Flags::WRAPLINE))
}

pub(crate) fn read(line: &Line<Cell>) -> Row {
    let mut runs: Vec<Run> = Vec::new();
    for column in 0..filled(line) {
        let cell = &line[Column(column)];
        if cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
            continue;
        }
        let style = Style::from(cell);
        let wide = cell.flags.contains(Flags::WIDE_CHAR);
        let marks = cell.zerowidth().unwrap_or_default();
        let alone = wide || !marks.is_empty();
        // A tab is drawn by the empty columns after it.
        let letter = if cell.c == '\t' { ' ' } else { cell.c };
        match runs.last_mut() {
            Some(run) if !alone && !run.alone && run.style == style => {
                run.text.push(letter);
                run.columns += 1;
            }
            _ => runs.push(Run {
                column: column as u16,
                columns: if wide { 2 } else { 1 },
                text: std::iter::once(letter).chain(marks.iter().copied()).collect(),
                alone,
                style,
            }),
        }
    }
    Row { runs, wraps: wraps(line) }
}

impl From<&Cell> for Style {
    fn from(cell: &Cell) -> Self {
        let has = |flag| cell.flags.contains(flag);
        let underline = [
            (Flags::UNDERLINE, Underline::Single),
            (Flags::DOUBLE_UNDERLINE, Underline::Double),
            (Flags::UNDERCURL, Underline::Curly),
            (Flags::DOTTED_UNDERLINE, Underline::Dotted),
            (Flags::DASHED_UNDERLINE, Underline::Dashed),
        ];
        Self {
            text: cell.fg.into(),
            back: cell.bg.into(),
            bold: has(Flags::BOLD),
            dim: has(Flags::DIM),
            italic: has(Flags::ITALIC),
            underline: underline.into_iter().find(|it| has(it.0)).map(|it| it.1),
            struck: has(Flags::STRIKEOUT),
            inverse: has(Flags::INVERSE),
            hidden: has(Flags::HIDDEN),
        }
    }
}

impl From<Set> for Color {
    fn from(color: Set) -> Self {
        match color {
            Set::Spec(it) => Self::Rgb(it.r, it.g, it.b),
            Set::Indexed(it) => Self::Palette(it),
            Set::Named(it) if (it as usize) <= NamedColor::BrightWhite as usize => Self::Palette(it as u8),
            Set::Named(_) => Self::Plain,
        }
    }
}
