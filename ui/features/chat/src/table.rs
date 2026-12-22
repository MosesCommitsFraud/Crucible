//! A table to take along to other programs.

use rune::{Align, ClipboardContent};
use rune_kit::markdown::{self, Block};

const CELL: &str = "border:1px solid #d0d7de;padding:6px 12px;vertical-align:top";
const HEAD: &str = "background-color:#f6f8fa;color:#1f2328;font-weight:600";

/// How a table is copied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Copied {
    Markdown,
    Csv,
    Html,
    /// Lined up with spaces, for programs that do not know tables.
    Chat,
}

/// What ends up in the clipboard of a table that is written like this in Markdown.
pub fn copied(source: &str, how: Copied) -> ClipboardContent {
    if how == Copied::Markdown {
        return ClipboardContent::new(source.trim());
    }
    let blocks = markdown::parse(source);
    let Some(table) = blocks.iter().find_map(|it| match it {
        Block::Table(table) => Some(table),
        _ => None,
    }) else {
        return ClipboardContent::new(source.trim());
    };
    let wide = table.align.len().max(table.head.len());
    let cells = std::iter::once(&table.head).chain(&table.rows).map(|row| {
        let cell = |at: usize| row.get(at).map_or(String::new(), |it| bare(&it.text).replace('\n', " "));
        (0..wide).map(cell).collect()
    });
    let cells: Vec<Vec<String>> = cells.collect();
    let aligned = |at: usize| table.align.get(at).copied().unwrap_or(Align::Start);
    match how {
        Copied::Markdown => unreachable!("it was copied above"),
        Copied::Csv => ClipboardContent::new(csv(&cells)),
        Copied::Html => {
            let html = html(&cells, aligned);
            ClipboardContent::new(&html).with_html(format!("<meta charset=\"utf-8\">{html}"))
        }
        Copied::Chat => {
            let lines = lined_up(&cells, wide, aligned);
            let fence = "`".repeat(longest_run(&lines).max(2) + 1);
            let html = format!("<meta charset=\"utf-8\"><pre>{}</pre>", escaped(&lines));
            ClipboardContent::new(format!("{fence}\n{lines}\n{fence}")).with_html(html)
        }
    }
}

/// The words of a rendered text without the room that is drawn around code.
pub(crate) fn bare(text: &str) -> String {
    text.replace("\u{202f}\u{202f}", "").replace(|it| ('\u{2066}'..='\u{2069}').contains(&it), "")
}

fn csv(cells: &[Vec<String>]) -> String {
    let cell = |it: &String| {
        let quoted = it.contains([',', '"', '\n']) || it.trim() != it;
        if quoted { format!("\"{}\"", it.replace('"', "\"\"")) } else { it.clone() }
    };
    let rows = cells.iter().map(|row| row.iter().map(cell).collect::<Vec<_>>().join(","));
    rows.collect::<Vec<_>>().join("\n")
}

fn html(cells: &[Vec<String>], aligned: impl Fn(usize) -> Align) -> String {
    let row = |row: &Vec<String>, head: bool| {
        let cells = row.iter().enumerate().map(|(at, it)| {
            let side = match aligned(at) {
                Align::Start => "",
                Align::Center => ";text-align:center",
                Align::End => ";text-align:right",
            };
            let (tag, head) = if head { ("th", format!(";{HEAD}")) } else { ("td", String::new()) };
            format!("<{tag} style=\"{CELL}{head}{side}\">{}</{tag}>", escaped(it))
        });
        format!("    <tr>{}</tr>", cells.collect::<String>())
    };
    let mut lines = vec!["<table style=\"border-collapse:collapse\">".to_owned()];
    if let Some((head, body)) = cells.split_first() {
        lines.extend(["  <thead>".to_owned(), row(head, true), "  </thead>".to_owned()]);
        if !body.is_empty() {
            lines.push("  <tbody>".to_owned());
            lines.extend(body.iter().map(|it| row(it, false)));
            lines.push("  </tbody>".to_owned());
        }
    }
    lines.push("</table>".to_owned());
    lines.join("\n")
}

fn lined_up(cells: &[Vec<String>], wide: usize, aligned: impl Fn(usize) -> Align) -> String {
    let widths: Vec<usize> =
        (0..wide).map(|at| cells.iter().map(|row| width(&row[at])).max().unwrap_or(0).max(1)).collect();
    let line = |row: &Vec<String>| {
        let cells = row.iter().enumerate().map(|(at, it)| {
            let gap = widths[at] - width(it);
            let before = match aligned(at) {
                Align::Start => 0,
                Align::Center => gap / 2,
                Align::End => gap,
            };
            format!("{}{it}{}", " ".repeat(before), " ".repeat(gap - before))
        });
        cells.collect::<Vec<_>>().join("  ").trim_end().to_owned()
    };
    let mut lines: Vec<String> = cells.iter().map(line).collect();
    let rule = widths.iter().map(|it| "-".repeat(*it)).collect::<Vec<_>>().join("  ");
    lines.insert(1, rule);
    lines.join("\n")
}

/// How many places a text takes where all letters are as wide. Those of Asia and most signs take two.
fn width(text: &str) -> usize {
    let letter = |it: char| match u32::from(it) {
        0x300..=0x36f | 0x200b..=0x200f | 0xfe00..=0xfe0e => 0,
        0x1100..=0x115f | 0x2e80..=0xa4cf | 0xac00..=0xd7a3 | 0xf900..=0xfaff | 0xfe30..=0xfe4f => 2,
        0xff00..=0xff60 | 0xffe0..=0xffe6 | 0x1f300..=0x1faff | 0x20000..=0x3fffd => 2,
        _ => 1,
    };
    text.chars().map(letter).sum()
}

pub(crate) fn longest_run(text: &str) -> usize {
    text.split(|it| it != '`').map(str::len).max().unwrap_or(0)
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "| Check | Result |\n| --- | ---: |\n| **Unit** tests | 14, all |\n| `a<b` | 数 |\n";

    fn text(how: Copied) -> String {
        copied(TABLE, how).text().to_owned()
    }

    #[test]
    fn a_table_is_copied_in_four_ways() {
        assert_eq!(text(Copied::Markdown), TABLE.trim());
        assert_eq!(text(Copied::Csv), "Check,Result\nUnit tests,\"14, all\"\na<b,数");
        let lines = "Check        Result\n----------  -------\nUnit tests  14, all\na<b              数";
        assert_eq!(text(Copied::Chat), format!("```\n{lines}\n```"));
        let html = text(Copied::Html);
        assert!(html.contains("a&lt;b</td>"), "{html}");
        assert!(html.contains("font-weight:600;text-align:right\">Result</th>"), "{html}");
    }
}
