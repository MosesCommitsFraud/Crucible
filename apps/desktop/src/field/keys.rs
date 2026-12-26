//! What the keys do to Markdown that is being typed: lists go on, code keeps its indent, marks come in pairs.

use std::ops::Range;

use rune::TextEdit;

use super::inline::{Style, pieces};
use super::lines::{Kind, Line, Sign, closing, line_at, lines};

const INDENT: &str = "  ";

/// Puts `with` in place of `range`. The caret and what is selected stay where they are in the text.
fn change(edit: &mut TextEdit, range: Range<usize>, with: &str) {
    let moved = |at: usize| if at >= range.end { at + with.len() - range.len() } else { at.min(range.start) };
    let (anchor, focus) = (moved(edit.anchor), moved(edit.focus));
    put(edit, range, with);
    (edit.anchor, edit.focus) = (anchor, focus);
}

/// Puts `with` in place of `range` and the caret behind it.
fn put(edit: &mut TextEdit, range: Range<usize>, with: &str) {
    if edit.text[range.clone()] != *with {
        (edit.anchor, edit.focus) = (range.start, range.end);
        edit.insert(with);
    }
}

fn here(edit: &TextEdit) -> (Vec<Line>, usize) {
    let lines = lines(&edit.text);
    let at = line_at(&lines, edit.focus);
    (lines, at)
}

/// The caret goes behind a sign that is not shown as text, so that nothing is typed before it.
pub fn settle(edit: &mut TextEdit) {
    if edit.anchor != edit.focus {
        return;
    }
    let (lines, at) = here(edit);
    let line = lines[at];
    if line.has_sign() && edit.focus < line.body {
        edit.set_caret(line.body);
    }
}

/// Whether Enter stays in the text there, as it does in code.
pub fn keeps_enter(edit: &TextEdit) -> bool {
    let (lines, at) = here(edit);
    match lines[at].kind {
        Kind::Code => true,
        Kind::Fence { .. } => edit.focus == lines[at].end,
        _ => false,
    }
}

/// A new line. Lists and quotes go on in it, and end where the last one was left empty.
pub fn new_line(edit: &mut TextEdit) {
    edit.undo_group(|edit| {
        if edit.anchor != edit.focus {
            let (start, end) = edit.range();
            put(edit, start..end, "");
        }
        let (lines, at) = here(edit);
        let line = lines[at];
        let is_empty = edit.text[line.body..line.end].trim().is_empty();
        match line.kind {
            Kind::Code => new_code_line(edit, &lines, at),
            Kind::Fence { opens: true } if edit.focus == line.end && !is_closed(&lines, at) => {
                let caret = edit.focus + 1;
                let close = closing(&edit.text[line.start..line.end]).unwrap_or_default();
                edit.insert(&format!("\n\n{close}"));
                edit.set_caret(caret);
            }
            Kind::Item { depth: 1.., .. } if is_empty => {
                outdent(edit, &lines, at);
            }
            Kind::Item { .. } | Kind::Quote if is_empty => {
                // Without an empty line, what follows would still belong to it.
                let goes_on = at > 0 && lines[at - 1].has_sign();
                put(edit, line.start..line.end, if goes_on { "\n" } else { "" });
            }
            Kind::Item { sign, .. } => {
                let sign = next_sign(&edit.text[line.start..line.body], sign);
                split(edit, &line, &sign);
                renumber(edit);
            }
            Kind::Quote => {
                let sign = edit.text[line.start..line.body].to_owned();
                split(edit, &line, &sign);
            }
            Kind::Heading(_) if edit.focus <= line.body && !is_empty => {
                change(edit, line.start..line.start, "\n");
                let caret = edit.focus.max(line.body + 1);
                edit.set_caret(caret);
            }
            _ => split(edit, &line, ""),
        }
    });
}

fn is_closed(lines: &[Line], opening: usize) -> bool {
    lines[opening + 1..].iter().any(|it| it.kind == Kind::Fence { opens: false })
}

/// Marks that are open at the caret close before the new line and open again behind it.
fn split(edit: &mut TextEdit, line: &Line, sign: &str) {
    let marks = open_marks(&edit.text[line.body..line.end], edit.focus.saturating_sub(line.body));
    let close: String = marks.iter().rev().copied().collect();
    edit.insert(&format!("{close}\n{sign}{}", marks.concat()));
}

fn open_marks(words: &str, at: usize) -> Vec<&'static str> {
    let pieces = pieces(words);
    let style = |at: usize| pieces.iter().find(|it| it.range.contains(&at)).and_then(|it| it.style);
    let before = words[..at].char_indices().next_back().and_then(|it| style(it.0));
    let (Some(before), Some(after)) = (before, style(at)) else { return Vec::new() };
    let has = |of: fn(Style) -> bool| of(before) && of(after);
    let all = [
        (has(|it| it.strike), "~~"),
        (has(|it| it.bold), "**"),
        (has(|it| it.italic), "*"),
        (has(|it| it.code), "`"),
    ];
    all.into_iter().filter(|it| it.0).map(|it| it.1).collect()
}

fn new_code_line(edit: &mut TextEdit, lines: &[Line], at: usize) {
    let line = lines[at];
    let blank = |it: &Line| it.kind == Kind::Code && edit.text[it.start..it.end].trim().is_empty();
    let is_last = lines.get(at + 1).is_none_or(|it| it.kind != Kind::Code);
    // Two empty lines at the end lead out of it.
    if is_last && blank(&line) && at > 0 && blank(&lines[at - 1]) && edit.focus == line.end {
        let from = lines[at - 1].start.saturating_sub(1);
        let close = lines[..at].iter().rfind(|it| it.kind == Kind::Fence { opens: true });
        let close = close.and_then(|it| closing(&edit.text[it.start..it.end])).unwrap_or_default();
        match lines.get(at + 1) {
            Some(fence) => {
                let end = fence.end;
                put(edit, from..line.end, "");
                edit.set_caret(end - (line.end - from));
                edit.insert("\n");
            }
            None => put(edit, from..line.end, &format!("\n{close}\n")),
        }
        return;
    }
    let before = &edit.text[line.start..edit.focus];
    let indent = &before[..before.len() - before.trim_start_matches([' ', '\t']).len()];
    edit.insert(&format!("\n{indent}"));
}

/// The same sign once more, or the number after it.
fn next_sign(sign: &str, kind: Sign) -> String {
    match kind {
        Sign::Bullet => sign.to_owned(),
        Sign::Task(_) => {
            let mark = sign.find('[').unwrap_or(0);
            format!("{}[ ] ", &sign[..mark])
        }
        Sign::Number => {
            let digits = sign.trim_start().bytes().take_while(u8::is_ascii_digit).count();
            let start = sign.len() - sign.trim_start().len();
            let next = sign[start..start + digits].parse::<u64>().map_or(1, |it| it + 1);
            format!("{}{next}{}", &sign[..start], &sign[start + digits..])
        }
    }
}

/// The items after that of the caret count on from it.
fn renumber(edit: &mut TextEdit) {
    let (found, at) = here(edit);
    let Kind::Item { sign: Sign::Number, depth } = found[at].kind else { return };
    let mut sign = edit.text[found[at].start..found[at].body].to_owned();
    let mut changes = Vec::new();
    // `1.` and `1)` are two lists.
    let ends = |sign: &str| sign.trim_end().ends_with(')');
    let closed = ends(&sign);
    for line in &found[at + 1..] {
        match line.kind {
            Kind::Item { depth: of, .. } if of > depth => {}
            Kind::Item { sign: Sign::Number, depth: of }
                if of == depth && ends(&edit.text[line.start..line.body]) == closed =>
            {
                let number = next_sign(&sign, Sign::Number);
                changes.push((line.start..line.body, number.clone()));
                sign = number;
            }
            _ => break,
        }
    }
    for (range, number) in changes.into_iter().rev() {
        change(edit, range, &number);
    }
}

/// Backspace where the words of a line begin takes away what makes it a list, a quote and so on.
pub fn backspace(edit: &mut TextEdit) -> bool {
    let (lines, at) = here(edit);
    let line = lines[at];
    if edit.anchor != edit.focus || edit.focus != line.body {
        return false;
    }
    let before = at.checked_sub(1).map(|it| lines[it]);
    edit.undo_group(|edit| match line.kind {
        Kind::Item { depth: 1.., .. } => outdent(edit, &lines, at),
        Kind::Item { .. } | Kind::Quote | Kind::Heading(_) => {
            change(edit, line.start..line.body, "");
            true
        }
        Kind::Code if before.is_some_and(|it| it.kind == Kind::Fence { opens: true }) => {
            let close = lines[at..].iter().find(|it| it.kind == Kind::Fence { opens: false });
            if let Some(close) = close {
                change(edit, close.start - 1..close.end, "");
            }
            change(edit, lines[at - 1].start..line.start, "");
            true
        }
        _ if before.is_some_and(|it| it.kind == Kind::Rule) => {
            change(edit, lines[at - 1].start..line.start, "");
            true
        }
        _ => false,
    })
}

/// Tab moves an item or code to the right, or back to the left.
pub fn tab(edit: &mut TextEdit, back: bool) -> bool {
    let (lines, at) = here(edit);
    match lines[at].kind {
        Kind::Code => {
            let from = line_at(&lines, edit.anchor);
            let (first, last) = (from.min(at), from.max(at));
            if lines[first..=last].iter().any(|it| it.kind != Kind::Code) {
                return false;
            }
            if edit.anchor == edit.focus && !back {
                edit.insert(INDENT);
                return true;
            }
            edit.undo_group(|edit| {
                for line in lines[first..=last].iter().rev() {
                    let code = &edit.text[line.start..line.end];
                    let spaces = code.len() - code.trim_start_matches(' ').len();
                    let taken = if code.starts_with('\t') { 1 } else { spaces.min(INDENT.len()) };
                    if back {
                        change(edit, line.start..line.start + taken, "");
                    } else if !code.is_empty() {
                        change(edit, line.start..line.start, INDENT);
                    }
                }
            });
            true
        }
        Kind::Item { .. } if back => edit.undo_group(|edit| outdent(edit, &lines, at)),
        Kind::Item { .. } => edit.undo_group(|edit| indent(edit, &lines, at)),
        _ => false,
    }
}

/// The item and those that lie in it.
fn branch(lines: &[Line], at: usize) -> usize {
    let Kind::Item { depth, .. } = lines[at].kind else { return at };
    let deeper = |it: &&Line| matches!(it.kind, Kind::Item { depth: of, .. } if of > depth);
    at + lines[at + 1..].iter().take_while(deeper).count()
}

fn indent_of<'a>(edit: &'a TextEdit, line: &Line) -> &'a str {
    let sign = &edit.text[line.start..line.body];
    &sign[..sign.len() - sign.trim_start_matches([' ', '\t']).len()]
}

/// Below the item before it, as far to the right as the words of that one.
fn indent(edit: &mut TextEdit, lines: &[Line], at: usize) -> bool {
    let Kind::Item { depth, .. } = lines[at].kind else { return false };
    let same = |it: &&Line| matches!(it.kind, Kind::Item { depth: of, .. } if of <= depth);
    let Some(parent) = lines[..at].iter().rev().find(same) else { return false };
    let Kind::Item { sign, depth: of } = parent.kind else { return false };
    if of < depth {
        return false;
    }
    let words = match sign {
        Sign::Task(_) => edit.text[parent.start..parent.body].find('[').unwrap_or(0),
        _ => parent.body - parent.start,
    };
    let add = " ".repeat(words.saturating_sub(indent_of(edit, &lines[at]).len()));
    for line in lines[at..=branch(lines, at)].iter().rev() {
        change(edit, line.start..line.start, &add);
    }
    true
}

/// Beside the item that it lies in.
fn outdent(edit: &mut TextEdit, lines: &[Line], at: usize) -> bool {
    let Kind::Item { sign, depth: depth @ 1.. } = lines[at].kind else { return false };
    let above = |it: &&Line| matches!(it.kind, Kind::Item { depth: of, .. } if of + 1 == depth);
    let Some(parent) = lines[..at].iter().rev().find(above) else { return false };
    let taken = indent_of(edit, &lines[at]).len().saturating_sub(indent_of(edit, parent).len());
    for line in lines[at..=branch(lines, at)].iter().rev() {
        let taken = taken.min(indent_of(edit, line).len());
        change(edit, line.start..line.start + taken, "");
    }
    if let (Sign::Number, Kind::Item { sign: Sign::Number, .. }) = (sign, parent.kind) {
        let next = next_sign(&edit.text[parent.start..parent.body], Sign::Number);
        let line = lines[at];
        change(edit, line.start..line.body - taken, &next);
        renumber(edit);
    }
    true
}

/// Puts `mark` around what is selected, or takes it away there. Without a selection what is typed next gets it.
pub fn style(edit: &mut TextEdit, mark: &str) {
    let (start, end) = edit.range();
    let length = mark.len();
    let (before, inside, after) = (&edit.text[..start], &edit.text[start..end], &edit.text[end..]);
    // A single one next to it may be half of a double one.
    let whole = |count: usize| length > 1 || count % 2 == 1;
    let around = before.ends_with(mark)
        && after.starts_with(mark)
        && whole(before.len() - before.trim_end_matches(mark).len())
        && whole(after.len() - after.trim_start_matches(mark).len());
    let within = inside.len() > 2 * length
        && inside.starts_with(mark)
        && inside.ends_with(mark)
        && whole(inside.len() - inside.trim_start_matches(mark).len())
        && whole(inside.len() - inside.trim_end_matches(mark).len());
    edit.undo_group(|edit| {
        if around {
            change(edit, end..end + length, "");
            change(edit, start - length..start, "");
        } else if within {
            change(edit, end - length..end, "");
            change(edit, start..start + length, "");
        } else {
            surround(edit, mark, mark);
        }
    });
}

fn surround(edit: &mut TextEdit, open: &str, close: &str) {
    let (start, end) = edit.range();
    let forward = edit.anchor <= edit.focus;
    put(edit, end..end, close);
    put(edit, start..start, open);
    let (start, end) = (start + open.len(), end + open.len());
    (edit.anchor, edit.focus) = if forward { (start, end) } else { (end, start) };
}

/// Ticks the task whose line begins at `start`, or takes the tick away.
pub fn tick(edit: &mut TextEdit, start: usize) {
    let lines = lines(&edit.text);
    let line = lines[line_at(&lines, start)];
    if let Kind::Item { sign: Sign::Task(done), .. } = line.kind
        && let Some(open) = edit.text[line.start..line.body].find('[')
    {
        let at = line.start + open + 1;
        change(edit, at..at + 1, if done { " " } else { "x" });
    }
}

/// Typing a bracket, a quotation mark or a mark puts a pair of them around what is selected.
pub fn pair(edit: &mut TextEdit, typed: &str) -> bool {
    let close = match typed {
        "(" => ")",
        "[" => "]",
        "{" => "}",
        "<" => ">",
        "“" => "”",
        "«" => "»",
        "'" | "\"" | "`" | "*" | "_" => typed,
        _ => return false,
    };
    let (start, end) = edit.range();
    if start == end {
        return false;
    }
    edit.undo_group(|edit| surround(edit, typed, close));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An edit with the caret at `|`, or with what is selected between two of them.
    fn edit(text: &str) -> TextEdit {
        let mut edit = TextEdit::new(text.replace('|', ""));
        let first = text.find('|').expect("a caret");
        edit.anchor = first;
        edit.focus = text.rfind('|').filter(|it| *it > first).map_or(first, |it| it - 1);
        edit
    }

    fn seen(edit: &TextEdit) -> String {
        let (start, end) = edit.range();
        let mut text = edit.text.clone();
        if end > start {
            text.insert(end, '|');
        }
        text.insert(start, '|');
        text
    }

    fn after(text: &str, change: impl Fn(&mut TextEdit)) -> String {
        let mut it = edit(text);
        change(&mut it);
        let changed = seen(&it);
        // All of it is one step.
        if it.text != text.replace('|', "") {
            it.undo();
            assert_eq!(it.text, text.replace('|', ""), "undone");
        }
        changed
    }

    #[test]
    fn a_new_line_goes_on_with_the_list() {
        for (text, expected) in [
            ("a|b", "a\n|b"),
            ("- a|", "- a\n- |"),
            ("  * a|b", "  * a\n  * |b"),
            ("- [x] a|", "- [x] a\n- [ ] |"),
            ("9. a|\n10. b\n    - c\n11) d", "9. a\n10. |\n11. b\n    - c\n11) d"),
            ("> a|", "> a\n> |"),
            // One that is empty ends it.
            ("- a\n- |", "- a\n\n|"),
            ("- a\n  - |", "- a\n- |"),
            ("1. a\n   2. |\n2. b", "1. a\n2. |\n3. b"),
            ("> |", "|"),
            ("# |Title", "\n# |Title"),
            ("a **b|c** d", "a **b**\n**|c** d"),
            ("a |b c| d", "a \n| d"),
        ] {
            assert_eq!(after(text, new_line), expected, "{text:?}");
        }
    }

    #[test]
    fn code_keeps_its_indent_and_is_left_by_two_empty_lines() {
        for (text, expected) in [
            ("```rust|", "```rust\n|\n```"),
            ("```|\n```", "```\n|\n```"),
            ("```\n  a|\n```", "```\n  a\n  |\n```"),
            ("```\na\n\n|\n```", "```\na\n```\n|"),
            ("```\na\n\n|", "```\na\n```\n|"),
            ("```\n- a|\n```", "```\n- a\n|\n```"),
        ] {
            assert_eq!(after(text, new_line), expected, "{text:?}");
        }
        assert!(keeps_enter(&edit("```\na|")) && keeps_enter(&edit("```|")));
        assert!(!keeps_enter(&edit("- a|")) && !keeps_enter(&edit("`a|`")));
    }

    #[test]
    fn backspace_takes_away_the_sign_of_a_line() {
        for (text, expected) in [
            ("- |a", Some("|a")),
            ("- a\n  - |b\n    - c", Some("- a\n- |b\n  - c")),
            ("> |a", Some("|a")),
            ("## |a", Some("|a")),
            ("---\n|a", Some("|a")),
            ("```js\n|a\nb\n```\nc", Some("|a\nb\nc")),
            ("- a|", None),
            ("a\n|b", None),
        ] {
            let mut it = edit(text);
            assert_eq!(backspace(&mut it).then(|| seen(&it)).as_deref(), expected, "{text:?}");
        }
    }

    #[test]
    fn tab_moves_items_and_code() {
        for (text, back, expected) in [
            ("- a\n- |b\n  - c", false, Some("- a\n  - |b\n    - c")),
            ("1. a\n2. |b", false, Some("1. a\n   2. |b")),
            ("- [ ] a\n- [ ] b|", false, Some("- [ ] a\n  - [ ] b|")),
            ("- |a", false, None),
            ("- a\n  - b|", true, Some("- a\n- b|")),
            ("```\na|", false, Some("```\na  |")),
            ("```\n|a\n\nb|", false, Some("```\n  |a\n\n  b|")),
            ("```\n    a|", true, Some("```\n  a|")),
            ("a|", false, None),
        ] {
            let mut it = edit(text);
            assert_eq!(tab(&mut it, back).then(|| seen(&it)).as_deref(), expected, "{text:?}");
        }
    }

    #[test]
    fn marks_go_around_what_is_selected_and_away_again() {
        assert_eq!(after("a |b| c", |it| style(it, "**")), "a **|b|** c");
        assert_eq!(after("a **|b|** c", |it| style(it, "**")), "a |b| c");
        assert_eq!(after("a |**b**| c", |it| style(it, "**")), "a |b| c");
        assert_eq!(after("a **|b|** c", |it| style(it, "*")), "a ***|b|*** c");
        assert_eq!(after("a |**b**| c", |it| style(it, "*")), "a *|**b**|* c");
        assert_eq!(after("a |***b***| c", |it| style(it, "*")), "a |**b**| c");
        assert_eq!(after("a |", |it| style(it, "`")), "a `|`");
        let mut it = edit("a |b| c");
        assert!(pair(&mut it, "(") && !pair(&mut it, "x"));
        assert_eq!(seen(&it), "a (|b|) c");
        assert!(!pair(&mut edit("a|"), "("));
    }

    #[test]
    fn the_caret_does_not_stay_before_a_sign() {
        assert_eq!(after("|- a", settle), "- |a");
        assert_eq!(after("|a", settle), "|a");
    }
}
