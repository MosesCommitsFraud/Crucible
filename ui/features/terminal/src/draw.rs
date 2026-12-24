use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;

use crucible_term::{Color as Asked, Row, Style, Underline};
use crucible_theme::Theme;
use rune::text::{DecorationStyle, Span, TextDecoration};
use rune::{Color, GridRow, Shape, TextStyle};

use crate::lines;

/// Rows as they were drawn last, by their line of the page. One that did not change keeps what it was shaped to.
#[derive(Default)]
pub struct Drawn {
    paint: Option<Paint>,
    rows: BTreeMap<i64, (Row, Marks, Rc<GridRow>)>,
}

#[derive(Clone, Default, PartialEq)]
pub struct Marks {
    /// Columns that are marked, and with which colour.
    pub found: Vec<(Range<u16>, Color)>,
    /// Columns where nothing may be behind the text, because the selection is.
    pub selected: Option<Range<u16>>,
}

#[derive(Clone, Copy, PartialEq)]
struct Paint {
    text: Color,
    back: Color,
    font: TextStyle,
    /// How wide and high one character is.
    cell: (f32, f32),
    palette: [Color; 16],
}

impl Drawn {
    pub fn rows(
        &mut self,
        theme: &Theme,
        font: TextStyle,
        cell: (f32, f32),
        first: i64,
        rows: Vec<(Row, Marks)>,
    ) -> Vec<Rc<GridRow>> {
        let paint = Paint {
            text: theme.t.terminal_foreground,
            back: theme.t.terminal,
            font,
            cell,
            palette: theme.terminal.palette,
        };
        if self.paint != Some(paint) {
            self.paint = Some(paint);
            self.rows.clear();
        }
        let shown = first..first + rows.len() as i64;
        self.rows.retain(|it, _| shown.contains(it));
        for (line, (row, mut marks)) in shown.zip(rows) {
            // Most rows have nothing behind their text, and look the same with a selection.
            marks
                .selected
                .take_if(|_| marks.found.is_empty() && row.runs.iter().all(|it| it.style.is_bare()));
            if !self.rows.get(&line).is_some_and(|it| it.0 == row && it.1 == marks) {
                let drawn = Rc::new(paint.row(&row, &marks, font));
                self.rows.insert(line, (row, marks, drawn));
            }
        }
        self.rows.values().map(|it| it.2.clone()).collect()
    }

    /// Whether this is what was drawn in this line of the page.
    pub fn shows(&self, line: i64, row: &Row) -> bool {
        self.rows.get(&line).is_some_and(|it| it.0 == *row)
    }
}

impl Paint {
    fn row(&self, row: &Row, marks: &Marks, font: TextStyle) -> GridRow {
        let (mut line, mut column) = (String::new(), 0);
        // What a reader says: with the characters that are drawn as shapes.
        let (mut said, mut shape) = (String::new(), Shape::new());
        let (mut spans, mut lines) = (Vec::new(), Vec::new());
        let (mut alone, mut fills) = (Vec::new(), Vec::new());
        for run in &row.runs {
            line.extend(std::iter::repeat_n(' ', usize::from(run.column.saturating_sub(column))));
            column = run.column + run.columns;
            let (ink, back) = self.colors(&run.style);
            fills.extend(back.map(|it| (run.column, column, it)));
            let style = TextStyle { weight: if run.style.bold { 700.0 } else { font.weight }, ..font };
            let start = line.len();
            if run.alone {
                alone.push((run.column, run.columns, run.text.clone(), style, ink));
                line.extend(std::iter::repeat_n(' ', run.columns.into()));
            } else {
                for (at, letter) in run.text.chars().enumerate() {
                    let left = f32::from(run.column + at as u16) * self.cell.0;
                    if let Some(with) = lines::draw(shape.clone(), letter, left, self.cell, ink) {
                        shape = with;
                        line.push(' ');
                    } else if fits(letter) {
                        line.push(letter);
                    } else {
                        // Another font may draw it wider, which must not move what follows.
                        alone.push((run.column + at as u16, 1, letter.into(), style, ink));
                        line.push(' ');
                    }
                }
            }
            let place = start..line.len();
            said.extend(std::iter::repeat_n(
                ' ',
                usize::from(run.column).saturating_sub(said.chars().count()),
            ));
            said.push_str(if run.alone { "" } else { &run.text });
            let mut span = Span::new(place.start, place.end);
            span.color = Some(ink);
            span.italic = run.style.italic;
            span.weight = run.style.bold.then_some(700.0);
            spans.push(span);
            lines.extend(run.style.underline.map(|it| {
                let style = match it {
                    Underline::Single => DecorationStyle::Solid,
                    Underline::Double => DecorationStyle::Double,
                    Underline::Curly => DecorationStyle::Wavy,
                    Underline::Dotted => DecorationStyle::Dotted,
                    Underline::Dashed => DecorationStyle::Dashed,
                };
                TextDecoration::underline(place.clone()).style(style)
            }));
            lines.extend(run.style.struck.then(|| TextDecoration::strikethrough(place)));
        }
        let mut drawn =
            GridRow::new(line, spans, font).color(self.text).wraps(row.wraps).text_decorations(lines);
        if !shape.is_empty() {
            drawn = drawn.shape(shape).reading_line(said);
        }
        for (column, columns, text, style, ink) in alone {
            drawn = drawn.cell(column, columns, text, style, ink);
        }
        fills.extend(marks.found.iter().map(|(columns, color)| (columns.start, columns.end, *color)));
        let hole = marks.selected.clone().unwrap_or_default();
        for (start, end, color) in fills {
            let around = if hole.is_empty() { [start..end, 0..0] } else { around(start..end, &hole) };
            for part in around.into_iter().filter(|it| !it.is_empty()) {
                drawn = drawn.fill(part.start, part.end, color);
            }
        }
        drawn
    }

    /// Of the text and of what is behind it, unless that is the window's own.
    fn colors(&self, style: &Style) -> (Color, Option<Color>) {
        let (text, back) = (self.color(style.text), self.color(style.back));
        let (ink, back) = if style.inverse {
            (back.unwrap_or(self.back), Some(text.unwrap_or(self.text)))
        } else {
            (text.unwrap_or(self.text), back)
        };
        if style.hidden {
            return (Color::TRANSPARENT, back);
        }
        (if style.dim { ink.alpha(0.6) } else { ink }, back)
    }

    fn color(&self, color: Asked) -> Option<Color> {
        Some(match color {
            Asked::Plain => return None,
            Asked::Palette(it) => match self.palette.get(usize::from(it)) {
                Some(color) => *color,
                None => mixed(it),
            },
            Asked::Rgb(r, g, b) => rgb(r, g, b),
        })
    }
}

/// What is left of the columns before and after the hole.
fn around(columns: Range<u16>, hole: &Range<u16>) -> [Range<u16>; 2] {
    [columns.start..columns.end.min(hole.start), columns.start.max(hole.end)..columns.end]
}

/// The colours after the first 16 are the same everywhere: a cube of six steps, then greys.
fn mixed(number: u8) -> Color {
    if number >= 232 {
        let grey = 8 + 10 * (number - 232);
        return rgb(grey, grey, grey);
    }
    let step = |it: u8| if it == 0 { 0 } else { 55 + 40 * it };
    let number = number - 16;
    rgb(step(number / 36), step(number / 6 % 6), step(number % 6))
}

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::srgb(u32::from_be_bytes([0, r, g, b]))
}

/// Whether the code font has it, as wide as any other character.
fn fits(letter: char) -> bool {
    matches!(letter, ' '..='\u{17f}' | '\u{2500}'..='\u{259f}')
}

#[cfg(test)]
mod tests {
    use crucible_term::Screen;
    use crucible_theme::{Named, Wishes, font};

    use super::*;

    const CELL: (f32, f32) = (7.5, 17.0);

    #[test]
    fn every_character_keeps_its_column() {
        let mut screen = Screen::new(20, 1);
        screen.feed("a日\x1b[41mb\x1b[0m ✓\x1b[7mc\x1b[0m".as_bytes());
        let theme = Theme::new(&Named::default().tokens(true), true, Wishes::default());
        let rows = Drawn::default().rows(
            &theme,
            font::CODE,
            CELL,
            0,
            vec![(screen.row(0), Marks { found: vec![(0..2, rgb(1, 2, 3))], selected: None })],
        );
        // A space for each column of what is drawn on its own.
        assert_eq!(rows[0].text(), "a  b  c");
        assert_eq!((rows[0].cell_count(), rows[0].fill_count()), (2, 3));
    }

    #[test]
    fn frames_are_drawn_but_still_read() {
        let mut screen = Screen::new(6, 1);
        screen.feed("│a┼▄日".as_bytes());
        let theme = Theme::new(&Named::default().tokens(true), true, Wishes::default());
        let rows =
            Drawn::default().rows(&theme, font::CODE, CELL, 0, vec![(screen.row(0), Marks::default())]);
        assert_eq!(rows[0].text(), " a    ");
        assert_eq!(rows[0].reading().0, "│a┼▄日");
    }

    #[test]
    fn a_row_that_stays_the_same_is_drawn_once() {
        let theme = |dark| Theme::new(&Named::default().tokens(dark), dark, Wishes::default());
        let (mut drawn, mut screen) = (Drawn::default(), Screen::new(10, 2));
        screen.feed(b"one\r\ntwo");
        let mut rows = |screen: &Screen, theme: &Theme| {
            drawn.rows(
                theme,
                font::CODE,
                CELL,
                0,
                (0..2).map(|it| (screen.row(it), Marks::default())).collect(),
            )
        };
        let before = rows(&screen, &theme(true));
        screen.feed(b"!");
        let after = rows(&screen, &theme(true));
        assert!(Rc::ptr_eq(&before[0], &after[0]) && !Rc::ptr_eq(&before[1], &after[1]));
        assert!(!Rc::ptr_eq(&after[0], &rows(&screen, &theme(false))[0]));
    }

    #[test]
    fn nothing_covers_the_selection() {
        let mut screen = Screen::new(10, 1);
        screen.feed(b"ab\x1b[41mcdef");
        let theme = Theme::new(&Named::default().tokens(true), true, Wishes::default());
        let mut drawn = Drawn::default();
        let mut fills = |selected| {
            let marks = Marks { found: Vec::new(), selected };
            drawn.rows(&theme, font::CODE, CELL, 0, vec![(screen.row(0), marks)])[0].fill_count()
        };
        assert_eq!((fills(None), fills(Some(3..5)), fills(Some(0..6)), fills(Some(0..2))), (1, 2, 0, 1));
    }

    #[test]
    fn the_many_colours_are_those_of_every_terminal() {
        assert_eq!(mixed(16), rgb(0, 0, 0));
        assert_eq!(mixed(208), rgb(255, 135, 0));
        assert_eq!(mixed(255), rgb(238, 238, 238));
    }
}
