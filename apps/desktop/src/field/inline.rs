//! Markdown inside of a line while it is typed: which letters are only marks, and how those between them look. It
//! reads marks as the reference's composer does, and comes from Kladde, see THIRD_PARTY_NOTICES.md.

use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
}

impl Style {
    const BOLD: Style = Style { bold: true, italic: false, strike: false, code: false };
    const ITALIC: Style = Style { bold: false, italic: true, strike: false, code: false };
    const STRIKE: Style = Style { bold: false, italic: false, strike: true, code: false };
    const CODE: Style = Style { bold: false, italic: false, strike: false, code: true };

    fn with(self, other: Style) -> Style {
        Style {
            bold: self.bold || other.bold,
            italic: self.italic || other.italic,
            strike: self.strike || other.strike,
            code: self.code || other.code,
        }
    }
}

/// Bytes that look the same. Without a style they are marks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub range: Range<usize>,
    pub style: Option<Style>,
}

impl Piece {
    fn is_plain(&self) -> bool {
        self.style == Some(Style::default())
    }
}

/// Marks that are open, with what stands behind them.
struct Open {
    mark: (char, usize),
    style: Style,
    at: usize,
    inside: Vec<(Range<usize>, Style)>,
}

fn is_word(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

/// How often the letter at `at` comes in a row.
fn run(letters: &[char], at: usize) -> usize {
    letters[at..].iter().take_while(|it| **it == letters[at]).count()
}

fn add(done: &mut Vec<(Range<usize>, Style)>, open: &mut [Open], range: Range<usize>, style: Style) {
    let place = open.last_mut().map_or(done, |it| &mut it.inside);
    match place.last_mut() {
        Some(last) if last.0.end == range.start && last.1 == style => last.0.end = range.end,
        _ if range.is_empty() => {}
        _ => place.push((range, style)),
    }
}

/// `line` in pieces, in their order.
pub fn pieces(line: &str) -> Vec<Piece> {
    let letters: Vec<char> = line.chars().collect();
    let kept = kept_underscores(&letters);
    let (mut done, mut open) = (Vec::new(), Vec::<Open>::new());
    let plain = Style::default();
    let mut at = 0;
    while at < letters.len() {
        let letter = letters[at];
        if letter == '\\' {
            let end = (at + 2).min(letters.len());
            add(&mut done, &mut open, at..end, plain);
            at = end;
            continue;
        }
        if letter == '`' {
            let ticks = run(&letters, at);
            let close = (at + 1..letters.len()).find(|it| letters[*it] == '`');
            match close.filter(|it| ticks == 1 && letters.get(it + 1) != Some(&'`')) {
                Some(close) => {
                    add(&mut done, &mut open, at + 1..close, Style::CODE);
                    at = close + 1;
                }
                None => {
                    add(&mut done, &mut open, at..at + ticks, plain);
                    at += ticks;
                }
            }
            continue;
        }
        if !matches!(letter, '*' | '_' | '~') || kept.contains(&at) {
            let end = if kept.contains(&at) { at + run(&letters, at) } else { at + 1 };
            add(&mut done, &mut open, at..end, plain);
            at = end;
            continue;
        }
        let end = at + run(&letters, at);
        let before = at.checked_sub(1).map(|it| letters[it]);
        let after = letters.get(end).copied();
        // Underscores inside of a word belong to it.
        let inside = |next: Option<char>| letter == '_' && next.is_some_and(is_word);
        let closes = before.is_some_and(|it| !it.is_whitespace()) && !inside(after);
        let opens = after.is_some_and(|it| !it.is_whitespace()) && !inside(before);
        while at < end {
            let is_open = |open: &[Open], style: Style| open.iter().any(|it| it.style == style);
            let bold_in_italic = opens
                && end - at == 2
                && letter != '~'
                && open.last().is_some_and(|it| it.style == Style::ITALIC)
                && !is_open(&open, Style::BOLD);
            let closed =
                open.pop_if(|it| closes && !bold_in_italic && it.mark.0 == letter && it.mark.1 <= end - at);
            if let Some(closed) = closed {
                at += closed.mark.1;
                for (range, style) in closed.inside {
                    add(&mut done, &mut open, range, style.with(closed.style));
                }
                continue;
            }
            let length = (end - at).min(2);
            let style = match (letter, length) {
                ('~', _) => Style::STRIKE,
                (_, 2) => Style::BOLD,
                _ => Style::ITALIC,
            };
            if opens && (letter != '~' || length == 2) && !is_open(&open, style) {
                open.push(Open { mark: (letter, length), style, at, inside: Vec::new() });
                at += length;
            } else {
                add(&mut done, &mut open, at..end, plain);
                at = end;
            }
        }
    }
    // What was never closed is text like the rest.
    while let Some(left) = open.pop() {
        add(&mut done, &mut open, left.at..left.at + left.mark.1, plain);
        for (range, style) in left.inside {
            add(&mut done, &mut open, range, style);
        }
    }
    in_bytes(line, done)
}

/// Fills the marks in between, counted in bytes.
fn in_bytes(line: &str, done: Vec<(Range<usize>, Style)>) -> Vec<Piece> {
    let mut starts: Vec<usize> = line.char_indices().map(|it| it.0).collect();
    starts.push(line.len());
    let mut pieces: Vec<Piece> = Vec::new();
    let mut end = 0;
    for (range, style) in done {
        let range = starts[range.start]..starts[range.end];
        if end < range.start {
            pieces.push(Piece { range: end..range.start, style: None });
        }
        end = range.end;
        pieces.push(Piece { range, style: Some(style) });
    }
    if end < line.len() {
        pieces.push(Piece { range: end..line.len(), style: None });
    }
    pieces
}

/// What belongs together, from the mark that opens it to the one that closes it.
pub fn regions(pieces: &[Piece]) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    for piece in pieces.iter().filter(|it| !it.is_plain()) {
        match found.last_mut() {
            Some(last) if last.end == piece.range.start => last.end = piece.range.end,
            _ => found.push(piece.range.clone()),
        }
    }
    found
}

/// Where underscores begin that are part of a path, an address or the name of a file.
fn kept_underscores(letters: &[char]) -> Vec<usize> {
    let mut kept = Vec::new();
    if !letters.contains(&'_') {
        return kept;
    }
    let belongs = |at: usize| match letters[at] {
        '~' => (at == 0 || letters[at - 1] != '~') && letters.get(at + 1) != Some(&'~'),
        it => is_word(it) || "/.:@%+=&?#-".contains(it),
    };
    let mut at = 0;
    while at < letters.len() {
        let length = (at..letters.len()).take_while(|it| belongs(*it)).count();
        if length == 0 {
            at += 1;
            continue;
        }
        let word = &letters[at..at + length];
        let end = word.iter().rposition(|it| !".:?".contains(*it)).map_or(0, |it| it + 1);
        let word = &word[..end];
        let body = &word[..word.iter().rposition(|it| *it != '_').map_or(0, |it| it + 1)];
        if !alternatives(word) && names_a_place(body) {
            keep(body, at, &mut kept);
        }
        at += length;
    }
    kept
}

/// Words with emphasis and a slash between them, such as `_either_/_or_`.
fn alternatives(word: &[char]) -> bool {
    let mut parts = word.split(|it| *it == '/');
    let emphasized = |it: &[char]| it.len() > 2 && it.first() == Some(&'_') && it.last() == Some(&'_');
    word.contains(&'/') && parts.all(emphasized)
}

fn names_a_place(word: &[char]) -> bool {
    if word.contains(&'/') {
        return word.starts_with(&['/'])
            || word.starts_with(&['~', '/'])
            || word.contains(&'.')
            || word.contains(&':');
    }
    let Some(dot) = word.iter().rposition(|it| *it == '.') else { return false };
    let ending: String = word[dot + 1..].iter().collect();
    // A line and a column may follow.
    let mut parts = ending.split(':');
    let name = parts.next().unwrap_or_default();
    let numbers: Vec<&str> = parts.collect();
    name.starts_with(|it: char| it.is_ascii_alphabetic())
        && name.chars().all(|it| it.is_ascii_alphanumeric())
        && numbers.len() <= 2
        && numbers.iter().all(|it| !it.is_empty() && it.chars().all(|it| it.is_ascii_digit()))
}

fn keep(word: &[char], start: usize, kept: &mut Vec<usize>) {
    let mut ends_inside = false;
    let mut at = 0;
    while let Some(next) = word[at..].iter().position(|it| *it == '_').map(|it| it + at) {
        let end = next + run(word, next);
        if next > 0 {
            kept.push(start + next);
            ends_inside |= !word.get(end).is_some_and(|it| is_word(*it));
        }
        at = end;
    }
    if ends_inside && word.first() == Some(&'_') {
        kept.push(start);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Marks as dots and styled letters as the first letter of their style.
    fn seen(line: &str) -> String {
        let letter = |style: Option<Style>, it: char| match style {
            None => '.',
            Some(it) if it.code => 'c',
            Some(it) if it.bold && it.italic => 'X',
            Some(it) if it.bold => 'B',
            Some(it) if it.italic => 'I',
            Some(it) if it.strike => 'S',
            Some(_) => it,
        };
        let pieces = pieces(line);
        pieces.iter().flat_map(|it| line[it.range.clone()].chars().map(|at| letter(it.style, at))).collect()
    }

    #[test]
    fn marks_count_only_in_pairs() {
        for (line, expected) in [
            ("x **bold** y", "x ..BBBB.. y"),
            ("*it* _it_", ".II. .II."),
            ("~~s~~ `c`", "..S.. .c."),
            ("***x***", "...X..."),
            ("*a **b** c*", ".II..X..II."),
            ("**bo", "**bo"),
            ("2 * 3 * 4", "2 * 3 * 4"),
            ("snake_case_name", "snake_case_name"),
            (r"\*x\*", r"\*x\*"),
            ("`a``", "`a``"),
            ("`**a**`", ".ccccc."),
            ("Grüße **ü**!", "Grüße ..B..!"),
        ] {
            assert_eq!(seen(line), expected, "{line}");
        }
    }

    #[test]
    fn paths_keep_their_underscores() {
        for line in ["see node_modules/_x_/a.js", "__init__.py", "/a/_b_/c", "_app.tsx:12"] {
            assert_eq!(seen(line), line);
        }
        assert_eq!(seen("_yes_/_no_"), ".III./.II.");
    }

    #[test]
    fn regions_reach_from_mark_to_mark() {
        assert_eq!(regions(&pieces("a **bold** b *c*")), [2..10, 13..16]);
    }
}
