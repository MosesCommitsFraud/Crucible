//! Files with one record per line as a table. The rules and measures are those of DevBench, see
//! tools/licenses.toml.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use crucible_kit::Look;
use crucible_theme::font;
use rune::{El, GrowthSpec, col, el, row, text};

use crate::Browser;

const LINE: f32 = 29.0;
/// Where the lines are numbered.
const NUMBER: f32 = 56.0;
const NARROWEST: f32 = 128.0;
const WIDEST: f32 = 320.0;
/// At both sides of a cell.
const ASIDE: f32 = 12.0;
/// So many lines say how wide the columns are.
const MEASURED: usize = 20;
/// With more columns than these, all are of one width, and only those in sight are drawn.
const COLUMNS: usize = 30;
/// So many of them share the room then.
const SHARING: f32 = 6.0;
/// Longer cells are cut off.
const LONGEST: usize = 2000;

/// The first line names the columns.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Table {
    names: Vec<String>,
    lines: Vec<Vec<String>>,
    sizes: Vec<f32>,
}

/// The last file that was taken apart, with the mark of its text.
#[derive(Default)]
pub(crate) struct Kept {
    last: RefCell<Option<(String, String, Rc<Table>)>>,
    /// How far it was scrolled to the right, and how much of it is in sight.
    pub sight: (f32, f32),
}

impl Kept {
    pub fn of(&self, path: &str, mark: &str, written: &str, between: char) -> Rc<Table> {
        let mut kept = self.last.borrow_mut();
        if let Some((_, _, table)) = kept.as_ref().filter(|it| it.0 == path && it.1 == mark) {
            return table.clone();
        }
        let table = Rc::new(Table::read(written, between));
        *kept = Some((path.to_owned(), mark.to_owned(), table.clone()));
        table
    }
}

/// Some programs write semicolons where the comma is part of a number.
fn parted(written: &str, between: char) -> char {
    let mut quoted = false;
    let (mut commas, mut semicolons) = (0, 0);
    for it in written.chars() {
        match it {
            '"' => quoted = !quoted,
            '\n' if !quoted => break,
            ',' if !quoted => commas += 1,
            ';' if !quoted => semicolons += 1,
            _ => {}
        }
    }
    if between == ',' && semicolons > commas { ';' } else { between }
}

/// A cell in quotes may hold everything, a quote as two of them.
fn records(written: &str, between: char) -> Vec<Vec<String>> {
    let (mut all, mut record, mut cell) = (Vec::new(), Vec::new(), String::new());
    let mut quoted = false;
    let mut letters = written.chars().peekable();
    while let Some(it) = letters.next() {
        match it {
            '"' if quoted && letters.peek() == Some(&'"') => {
                letters.next();
                cell.push('"');
            }
            '"' if quoted || cell.is_empty() => quoted = !quoted,
            _ if quoted => cell.push(it),
            '\r' | '\n' => {
                letters.next_if(|next| it == '\r' && *next == '\n');
                record.push(std::mem::take(&mut cell));
                all.push(std::mem::take(&mut record));
            }
            _ if it == between => record.push(std::mem::take(&mut cell)),
            _ => cell.push(it),
        }
    }
    if !cell.is_empty() || !record.is_empty() {
        record.push(cell);
        all.push(record);
    }
    all
}

impl Table {
    fn read(written: &str, between: char) -> Self {
        let written = written.strip_prefix('\u{feff}').unwrap_or(written);
        let mut lines = records(written, parted(written, between));
        let columns = lines.iter().map(Vec::len).max().unwrap_or_default();
        for line in &mut lines {
            line.resize(columns, String::new());
            for cell in line {
                if let Some((end, _)) = cell.char_indices().nth(LONGEST) {
                    cell.truncate(end);
                }
            }
        }
        if columns > COLUMNS {
            let names = if lines.is_empty() { Vec::new() } else { lines.remove(0) };
            return Self { names, lines, sizes: Vec::new() };
        }
        let wide = |cell: &String, style| rune::text::measure(cell, &[], style, None).0;
        let sizes = (0..columns).map(|at| {
            let first = lines.iter().take(MEASURED).enumerate().map(|(line, cells)| {
                wide(&cells[at], if line == 0 { font::SMALL_MEDIUM } else { font::SMALL })
            });
            (first.fold(0.0, f32::max) + 2.0 * ASIDE + 1.0).ceil().clamp(NARROWEST, WIDEST)
        });
        let sizes = sizes.collect();
        let names = if lines.is_empty() { Vec::new() } else { lines.remove(0) };
        Self { names, lines, sizes }
    }
}

/// How spreadsheets call a column without a name.
fn letters(mut at: usize) -> String {
    let mut said = String::new();
    loop {
        said.insert(0, char::from(b'A' + (at % 26) as u8));
        match (at / 26).checked_sub(1) {
            Some(rest) => at = rest,
            None => return said,
        }
    }
}

/// The columns that are drawn, with what is left out before and after them.
struct Drawn {
    columns: Range<usize>,
    sizes: Vec<f32>,
    aside: (f32, f32),
}

impl Table {
    fn drawn(&self, (left, wide): (f32, f32), room: f32) -> Drawn {
        let count = self.names.len();
        if count <= COLUMNS {
            return Drawn { columns: 0..count, sizes: self.sizes.clone(), aside: (0.0, 0.0) };
        }
        let wide = if wide > 0.0 { wide } else { room };
        let one = ((wide - NUMBER) / SHARING).clamp(NARROWEST, WIDEST);
        let first = ((left / one) as usize).min(count - 1);
        let last = (((left + wide - NUMBER) / one).ceil() as usize).clamp(first + 1, count);
        let aside = (first as f32 * one, (count - last) as f32 * one);
        Drawn { columns: first..last, sizes: vec![one; last - first], aside }
    }
}

/// All of it, with the names and the numbers staying in sight. `room` is how wide it is.
pub(crate) fn table<S: 'static>(
    path: &str,
    name: &str,
    table: Rc<Table>,
    (sight, room): ((f32, f32), f32),
    look: &Look,
    write: fn(&mut S) -> &mut Browser,
) -> El {
    let Drawn { columns, sizes, aside } = table.drawn(sight, room);
    let left_out = |wide: f32| (wide > 0.0).then(|| el().w(wide));
    let t = &look.theme.t;
    let (edge, ground) = (t.border, t.background);
    let faint = edge.alpha(edge.a * 0.4);
    let least = NUMBER + aside.0 + sizes.iter().sum::<f32>() + aside.1;
    let number = move || row().key("number").w(NUMBER).px(8.0).py(6.0).justify_end().fill(ground);
    // Where there is more room than they need, all columns get their share of it.
    let cell = move |at: usize, wide: f32| {
        row()
            .key(format!("cell-{at}"))
            .w(wide)
            .grow(wide)
            .min_w(0.0)
            .px(ASIDE)
            .py(6.0)
            .border_sides([0.0, 1.0, 0.0, 0.0], faint)
    };
    let names = columns.clone().zip(&sizes).map(|(at, wide)| {
        let name = &table.names[at];
        let name = if name.is_empty() { letters(at) } else { name.clone() };
        let said = text(name.clone()).font(font::SMALL_MEDIUM).color(t.foreground).truncate();
        cell(at, *wide).role("columnheader").help(name).child(said)
    });
    let head = row()
        .key("names")
        .w_full()
        .min_w(least)
        .min_h(LINE)
        .sticky_top(0.0)
        .fill(ground.mix(t.muted.alpha(1.0), t.muted.a * 0.6))
        .border_sides([0.0, 0.0, 1.0, 0.0], edge)
        .role("row")
        .child(number().sticky_left(0.0).border_sides([0.0, 1.0, 0.0, 0.0], edge).child(el()))
        .children(left_out(aside.0).map(|it| it.key("before")))
        .children(names)
        .children(left_out(aside.1).map(|it| it.key("after")));
    let (ink, muted) = (t.foreground, t.muted_foreground);
    let (line_edge, tint) = (edge.alpha(edge.a * 0.6), t.muted.alpha(t.muted.a * 0.3));
    let count = table.lines.len();
    let lines = col().key("lines").w_full().min_w(least).growth(GrowthSpec::default()).virtual_rows(
        count,
        LINE,
        |_: &S, at| format!("line-{at}").into(),
        move |_: &S, at| {
            let cells = table.lines.get(at).and_then(|it| it.get(columns.clone()));
            let cells = columns.clone().zip(cells.into_iter().flatten().zip(&sizes));
            let cells = cells.map(|(at, (said, wide))| {
                let said = text(said.clone()).font(font::SMALL).color(ink).wrap().wrap_anywhere();
                cell(at, *wide).role("cell").child(said.selectable(true).shrink())
            });
            let said = text((at + 1).to_string()).font(font::SMALL).color(muted);
            let line = row()
                .w_full()
                .min_h(LINE)
                .border_sides([0.0, 0.0, 1.0, 0.0], line_edge)
                .role("row")
                .child(number().sticky_left(0.0).border_sides([0.0, 1.0, 0.0, 0.0], edge).child(said))
                .children(left_out(aside.0).map(|it| it.key("before")))
                .children(cells)
                .children(left_out(aside.1).map(|it| it.key("after")));
            if at % 2 == 1 { line.fill(tint) } else { line }
        },
    );
    col()
        .key(format!("table-{path}"))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .role("table")
        .label(name.to_owned())
        .scroll_xy()
        .on_scroll_offset_state(move |state: &mut S, at, tx| {
            let sight = &mut write(state).table.sight;
            if *sight == (at.offset[0], at.viewport[0]) {
                tx.live_only();
            }
            *sight = (at.offset[0], at.viewport[0]);
        })
        .child(head)
        .child(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_in_quotes_may_hold_everything() {
        let written = "\u{feff}name,notes,empty\r\n\"A, B\",\"say \"\"hi\"\"\nagain\",\r\n";
        let table = Table::read(written, ',');
        assert_eq!(table.names, ["name", "notes", "empty"]);
        assert_eq!(table.lines, [["A, B", "say \"hi\"\nagain", ""]]);
        assert_eq!(records("one\ttwo\n\tthree", '\t'), [["one", "two"], ["", "three"]]);
        assert_eq!(Table::read("", ','), Table::default());
    }

    #[test]
    fn semicolons_part_the_cells_where_there_are_more_of_them() {
        assert_eq!(Table::read("a;b\n1,5;2\n", ',').lines, [["1,5", "2"]]);
        assert_eq!(Table::read("\"a;b;c\",d\n", ',').names, ["a;b;c", "d"]);
    }

    #[test]
    fn short_lines_are_filled_and_nameless_columns_get_letters() {
        let table = Table::read("a\n1,2,3\n", ',');
        assert_eq!((table.names.len(), table.sizes.len()), (3, 3));
        assert_eq!([0, 25, 26, 52].map(letters), ["A", "Z", "AA", "BA"]);
    }

    #[test]
    fn of_many_columns_only_those_in_sight_are_drawn() {
        let names: Vec<_> = (0..200).map(|it| it.to_string()).collect();
        let table = Table::read(&format!("{}\n1,2\n", names.join(",")), ',');
        assert_eq!((table.names.len(), table.lines[0].len()), (200, 200));
        let drawn = table.drawn((1300.0, 0.0), NUMBER + 780.0);
        assert_eq!((drawn.columns, drawn.sizes.len()), (10..16, 6));
        assert_eq!(drawn.aside, (1300.0, 184.0 * 130.0));
        assert_eq!(table.drawn((1e9, 800.0), 800.0).columns, 199..200);
    }

    #[test]
    fn a_text_is_taken_apart_again_only_when_it_is_another() {
        let kept = Kept::default();
        let first = kept.of("a.csv", "1", "a\n1", ',');
        assert!(Rc::ptr_eq(&first, &kept.of("a.csv", "1", "a\n1", ',')));
        assert_eq!(kept.of("a.csv", "2", "a\n2", ',').lines, [["2"]]);
    }
}
