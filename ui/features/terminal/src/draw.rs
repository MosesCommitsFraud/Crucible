use std::ops::Range;
use std::rc::Rc;

use crucible_term::{Color as Asked, Row, Style, Underline};
use crucible_theme::Theme;
use rune::text::{DecorationStyle, Span, TextDecoration};
use rune::{Color, GridRow, Shape, TextStyle};

use crate::lines;

/// Rows as they were drawn last. One that did not change keeps what it was shaped to.
#[derive(Default)]
pub struct Drawn {
    paint: Option<Paint>,
    rows: Vec<(Row, Marks, Rc<GridRow>)>,
}

/// Columns that are marked, and with which colour.
pub type Marks = Vec<(Range<u16>, Color)>;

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
        self.rows.truncate(rows.len());
        for (at, (row, marked)) in rows.into_iter().enumerate() {
            match self.rows.get(at) {
                Some(it) if it.0 == row && it.1 == marked => {}
                known => {
                    let is_new = known.is_none();
                    let drawn = Rc::new(paint.row(&row, &marked, font));
                    if is_new {
                        self.rows.push((row, marked, drawn));
                    } else {
                        self.rows[at] = (row, marked, drawn);
                    }
                }
            }
        }
        self.rows.iter().map(|it| it.2.clone()).collect()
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
        for (start, end, color) in fills {
            drawn = drawn.fill(start, end, color);
        }
        marks.iter().fold(drawn, |drawn, (columns, color)| drawn.fill(columns.start, columns.end, *color))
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
            vec![(screen.row(0), vec![(0..2, rgb(1, 2, 3))])],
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
        let rows = Drawn::default().rows(&theme, font::CODE, CELL, vec![(screen.row(0), Vec::new())]);
        assert_eq!(rows[0].text(), " a    ");
        assert_eq!(rows[0].reading().0, "│a┼▄日");
    }

    #[test]
    fn a_row_that_stays_the_same_is_drawn_once() {
        let theme = |dark| Theme::new(&Named::default().tokens(dark), dark, Wishes::default());
        let (mut drawn, mut screen) = (Drawn::default(), Screen::new(10, 2));
        screen.feed(b"one\r\ntwo");
        let mut rows = |screen: &Screen, theme: &Theme| {
            drawn.rows(theme, font::CODE, CELL, (0..2).map(|it| (screen.row(it), Vec::new())).collect())
        };
        let before = rows(&screen, &theme(true));
        screen.feed(b"!");
        let after = rows(&screen, &theme(true));
        assert!(Rc::ptr_eq(&before[0], &after[0]) && !Rc::ptr_eq(&before[1], &after[1]));
        assert!(!Rc::ptr_eq(&after[0], &rows(&screen, &theme(false))[0]));
    }

    #[test]
    fn the_many_colours_are_those_of_every_terminal() {
        assert_eq!(mixed(16), rgb(0, 0, 0));
        assert_eq!(mixed(208), rgb(255, 135, 0));
        assert_eq!(mixed(255), rgb(238, 238, 238));
    }
}
