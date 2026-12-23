//! The text of tables, one row a line, and of the files of LibreOffice, whose texts have the same signs as its tables.

use std::fmt::Write;

use super::archive::Archive;
use super::links;
use super::markup::{Part, parts};

/// The columns of a row up to here are kept apart where they are empty.
const COLUMNS: usize = 256;
/// So often a cell or a row that repeats is written.
const TIMES: usize = 64;

pub fn excel(file: &Archive) -> Option<String> {
    let book = file.read("xl/workbook.xml")?;
    let links = links(file, "xl/", "workbook.xml");
    let shared = file.read("xl/sharedStrings.xml").map(|it| shared(&it)).unwrap_or_default();
    let styles = file.read("xl/styles.xml").map(|it| moments(&it)).unwrap_or_default();
    let mut text = String::new();
    let mut since_1904 = false;
    for part in parts(&book) {
        let Part::Open(tag) = part else { continue };
        if tag.name == "workbookPr" {
            since_1904 = tag.get("date1904").is_some_and(|it| it == "1" || it == "true");
        }
        if tag.name != "sheet" {
            continue;
        }
        let sheet = tag.prefixed("id").and_then(|it| file.read(links.get(&it)?));
        let Some(sheet) = sheet else { continue };
        let _ = write!(text, "# {}\n\n", tag.get("name").unwrap_or_default());
        rows(&sheet, &shared, &styles, since_1904, &mut text);
        text.push('\n');
    }
    Some(text)
}

/// The texts that cells name by their number.
fn shared(xml: &str) -> Vec<String> {
    let (mut all, mut words, mut aloud) = (Vec::new(), false, false);
    for part in parts(xml) {
        match part {
            Part::Open(tag) => match tag.name {
                "si" => all.push(String::new()),
                "t" => words = true,
                // How to say it, beside the word itself.
                "rPh" => aloud = true,
                _ => {}
            },
            Part::Close("t") => words = false,
            Part::Close("rPh") => aloud = false,
            Part::Text(said) if words && !aloud => {
                all.last_mut().into_iter().for_each(|it| it.push_str(&said))
            }
            _ => {}
        }
    }
    all
}

/// Whether each style shows its number as a date.
fn moments(xml: &str) -> Vec<bool> {
    let (mut own, mut styles, mut cells) = (Vec::new(), Vec::new(), false);
    for part in parts(xml) {
        match part {
            Part::Open(tag) => match tag.name {
                "numFmt" => {
                    let code = tag.get("formatCode").unwrap_or_default().to_lowercase();
                    if is_date(&code) {
                        own.extend(tag.get("numFmtId"));
                    }
                }
                "cellXfs" => cells = true,
                "xf" if cells => {
                    let id = tag.get("numFmtId").unwrap_or_default();
                    let known = id.parse::<u32>().is_ok_and(|it| (14..=17).contains(&it) || it == 22);
                    styles.push(known || own.contains(&id));
                }
                _ => {}
            },
            Part::Close("cellXfs") => cells = false,
            _ => {}
        }
    }
    styles
}

/// Whether a format shows a day. Words in quotes and brackets are no part of that.
fn is_date(code: &str) -> bool {
    let mut end = None;
    code.chars().any(|it| {
        match end {
            Some(sign) if it == sign => end = None,
            Some(_) => {}
            None if it == '"' => end = Some('"'),
            None if it == '[' => end = Some(']'),
            None => return matches!(it, 'y' | 'd'),
        }
        false
    })
}

fn rows(xml: &str, shared: &[String], moments: &[bool], since_1904: bool, text: &mut String) {
    let mut row: Vec<String> = Vec::new();
    let (mut at, mut kind, mut date, mut value, mut inside) = (0, String::new(), false, String::new(), false);
    for part in parts(xml) {
        match part {
            Part::Open(tag) => match tag.name {
                "row" => {
                    row.clear();
                    at = 0;
                }
                "c" => {
                    at = tag.get("r").and_then(|it| column(&it)).unwrap_or(at);
                    kind = tag.get("t").unwrap_or_default();
                    let style = tag.get("s").and_then(|it| it.parse::<usize>().ok());
                    date = style.and_then(|it| moments.get(it)).is_some_and(|it| *it);
                    value.clear();
                }
                "v" | "t" => inside = true,
                _ => {}
            },
            Part::Close(name) => match name {
                "v" | "t" => inside = false,
                "c" => {
                    let said = match kind.as_str() {
                        "s" => value.trim().parse::<usize>().ok().and_then(|it| shared.get(it)).cloned(),
                        "b" => Some(if value.trim() == "1" { "TRUE" } else { "FALSE" }.into()),
                        "" | "n" if date => day(value.trim(), since_1904),
                        _ => None,
                    };
                    if at < COLUMNS {
                        row.resize(row.len().max(at), String::new());
                        row.push(one_line(&said.unwrap_or_else(|| value.clone())));
                    }
                    at += 1;
                }
                "row" => end_row(&mut row, text),
                _ => {}
            },
            Part::Text(said) if inside => value.push_str(&said),
            Part::Text(_) => {}
        }
    }
}

fn end_row(row: &mut Vec<String>, text: &mut String) {
    while row.last().is_some_and(|it| it.trim().is_empty()) {
        row.pop();
    }
    if !row.is_empty() {
        text.push_str(&row.join("\t"));
        text.push('\n');
    }
    row.clear();
}

fn one_line(cell: &str) -> String {
    if cell.contains(['\n', '\t', '\r']) {
        cell.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        cell.into()
    }
}

/// `C7` is in the third column, which has the number 2.
fn column(name: &str) -> Option<usize> {
    let letters = name.bytes().take_while(u8::is_ascii_alphabetic).take(3);
    let number = letters.fold(0, |all, it| all * 26 + usize::from(it.to_ascii_uppercase() - b'A') + 1);
    number.checked_sub(1)
}

/// A date is the number of days since the end of 1899, or since the beginning of 1904.
fn day(value: &str, since_1904: bool) -> Option<String> {
    let days = value.parse::<f64>().ok().filter(|it| (1.0..2_958_466.0).contains(it))?;
    let minutes = ((days - days.floor()) * 1440.0).round() as u32;
    let mut whole = days.floor() as i64 + i64::from(minutes / 1440);
    if since_1904 {
        whole += 1462;
    } else if whole < 60 {
        // It has a 29 February 1900, which there never was.
        whole += 1;
    }
    let minutes = minutes % 1440;
    // From 1 March of the year 0, so that a leap day is the last one of its year.
    let from = whole - 25_569 + 719_468;
    let era = from.div_euclid(146_097);
    let of_era = from.rem_euclid(146_097);
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = era * 400 + year + i64::from(month <= 2);
    let date = format!("{year:04}-{month:02}-{day:02}");
    Some(if minutes == 0 { date } else { format!("{date} {:02}:{:02}", minutes / 60, minutes % 60) })
}

/// Texts, tables and slides of LibreOffice.
pub fn open(file: &Archive) -> Option<String> {
    let xml = file.read("content.xml")?;
    let mut text = String::new();
    let (mut hidden, mut words, mut slides) = (0_u32, 0_u32, 0);
    let (mut row, mut cell, mut cells, mut times) = (Vec::new(), String::new(), 0_u32, (1, 1));
    for part in parts(&xml) {
        match part {
            Part::Open(tag) => {
                let often = |name| tag.get(name).and_then(|it| it.parse::<usize>().ok()).unwrap_or(1);
                match tag.name {
                    "tracked-changes" => hidden += 1,
                    "p" | "h" => words += 1,
                    "table" => {
                        let name = tag.get("name").unwrap_or_default();
                        let _ = write!(text, "\n# {name}\n\n");
                    }
                    "page" => {
                        slides += 1;
                        let _ = write!(text, "\n# Slide {slides}\n\n");
                    }
                    "table-row" => times.0 = often("number-rows-repeated"),
                    "table-cell" | "covered-table-cell" => {
                        cells += 1;
                        times.1 = often("number-columns-repeated");
                    }
                    "s" | "tab" | "line-break" if hidden == 0 => {
                        let into = if cells > 0 { &mut cell } else { &mut text };
                        match tag.name {
                            "s" => into.push_str(&" ".repeat(often("c").min(COLUMNS))),
                            "tab" => into.push('\t'),
                            _ => into.push('\n'),
                        }
                    }
                    _ => {}
                }
            }
            Part::Close(name) => match name {
                "tracked-changes" => hidden = hidden.saturating_sub(1),
                "p" | "h" => {
                    words = words.saturating_sub(1);
                    if hidden == 0 {
                        if cells > 0 { cell.push(' ') } else { text.push('\n') }
                    }
                }
                "table-cell" | "covered-table-cell" => {
                    cells = cells.saturating_sub(1);
                    let said = one_line(cell.trim_end());
                    // The empty rest of a row is one cell that repeats very often.
                    let most = if said.is_empty() { COLUMNS } else { TIMES };
                    for _ in 0..times.1.min(most).min(COLUMNS.saturating_sub(row.len())) {
                        row.push(said.clone());
                    }
                    cell.clear();
                }
                "table-row" => {
                    let mut line = String::new();
                    end_row(&mut row, &mut line);
                    text.push_str(&line.repeat(times.0.min(TIMES)));
                }
                _ => {}
            },
            Part::Text(said) if hidden == 0 && words > 0 => {
                (if cells > 0 { &mut cell } else { &mut text }).push_str(&said);
            }
            Part::Text(_) => {}
        }
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_a_day() {
        let day = |it| super::day(it, false);
        assert_eq!(day("1").as_deref(), Some("1900-01-01"));
        assert_eq!(day("61").as_deref(), Some("1900-03-01"));
        assert_eq!(day("45351").as_deref(), Some("2024-02-29"));
        assert_eq!(day("46022.75").as_deref(), Some("2025-12-31 18:00"));
        assert_eq!(super::day("0.5", false), None);
        assert_eq!(super::day("43889", true).as_deref(), Some("2024-02-29"));
        assert!(is_date("dd.mm.yy") && !is_date("[red]0.00 \"days\"") && !is_date("#,##0"));
    }

    #[test]
    fn a_cell_says_its_column() {
        assert_eq!(["A1", "Z9", "AA10", "1"].map(column), [Some(0), Some(25), Some(26), None]);
    }
}
