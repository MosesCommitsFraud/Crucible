//! What a text shows in another way than it is written: a path in code and the names of files and skills stand
//! there with a sign, and a table is set apart so that it can be copied.

use std::ops::Range;

use crucible_kit::{Place, split_path};
use rune_kit::markdown::{InputEdit, InputTransform};

/// What the code of a table is said to be written in.
pub(crate) const TABLE: &str = "table-to-copy";
/// Where the name of a skill leads.
pub(crate) const SKILL: &str = "skill:";

/// Who wrote a text, since only the user names files with `@` and skills with `$`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Writer {
    Agent,
    /// With the skills there are among those the text may name.
    User(Vec<String>),
}

/// `tables` says whether they are set apart.
pub(crate) fn transform(writer: Writer, tables: bool) -> InputTransform {
    let key = (writer.clone(), tables);
    InputTransform::new(move |text| edits(text, &writer, tables)).key(key)
}

/// Whether the user names any file or skill in it.
pub(crate) fn names_any(text: &str, skills: &[(String, String)]) -> bool {
    let named = || Writer::User(skills.iter().map(|it| it.0.clone()).collect());
    text.contains(['@', '$']) && !edits(text, &named(), false).is_empty()
}

fn edits(text: &str, writer: &Writer, tables: bool) -> Vec<InputEdit> {
    let mut found = Vec::new();
    let mut lines = lines(text).peekable();
    // What the code block began with that the line is in.
    let mut fence: Option<(char, usize)> = None;
    while let Some(line) = lines.next() {
        let written = &text[line.clone()];
        let mark = fenced(written);
        match (fence, mark) {
            (Some(open), Some(mark)) => {
                if mark.0 == open.0 && mark.1 >= open.1 && written.trim_matches([' ', mark.0]).is_empty() {
                    fence = None;
                }
                continue;
            }
            (None, Some(mark)) => {
                fence = Some(mark);
                continue;
            }
            (Some(_), None) => continue,
            (None, None) => {}
        }
        if tables && lines.peek().is_some_and(|next| begins_table(written, &text[next.clone()])) {
            let mut end = line.end;
            while let Some(row) = lines.next_if(|it| goes_on(&text[it.clone()])) {
                end = row.end;
            }
            let fence = "~".repeat(longest_wave(&text[line.start..end]).max(3) + 1);
            found.push(InputEdit::insert(line.start, format!("{fence}{TABLE}\n")));
            found.push(InputEdit::insert(end, format!("\n{fence}")));
            continue;
        }
        in_line(text, line, writer, &mut found);
    }
    found
}

/// The lines without what ends them.
fn lines(text: &str) -> impl Iterator<Item = Range<usize>> {
    let mut at = 0;
    text.split_inclusive('\n').map(move |line| {
        let start = at;
        at += line.len();
        start..start + line.trim_end_matches(['\n', '\r']).len()
    })
}

/// The sign of a code block at the beginning of a line, even in a list or a quotation.
fn fenced(line: &str) -> Option<(char, usize)> {
    let line = line.trim_start_matches([' ', '\t', '>']);
    let sign = line.chars().next().filter(|it| matches!(it, '`' | '~'))?;
    let count = line.chars().take_while(|it| *it == sign).count();
    (count >= 3 && !(sign == '`' && line[count..].contains('`'))).then_some((sign, count))
}

/// Only a table that is in nothing else.
fn begins_table(head: &str, rule: &str) -> bool {
    let columns = |line: &str| {
        let line = line.trim();
        let line = line.strip_prefix('|').unwrap_or(line);
        let line = line.strip_suffix('|').filter(|it| !it.ends_with('\\')).unwrap_or(line);
        1 + line.replace("\\|", "").matches('|').count()
    };
    let is_rule = |cell: &str| {
        let cell = cell.trim().trim_start_matches(':').trim_end_matches(':');
        !cell.is_empty() && cell.chars().all(|it| it == '-')
    };
    let inside = rule.trim().trim_start_matches('|').trim_end_matches('|');
    !head.starts_with([' ', '\t', '>'])
        && head.contains('|')
        && rule.contains('|')
        && inside.split('|').all(is_rule)
        && columns(head) == columns(rule)
}

/// Whether the line belongs to the table above it.
fn goes_on(line: &str) -> bool {
    let begins = line.trim_start();
    !begins.is_empty() && !begins.starts_with(['>', '#']) && fenced(line).is_none()
}

fn longest_wave(text: &str) -> usize {
    text.split(|it| it != '~').map(str::len).max().unwrap_or(0)
}

fn in_line(text: &str, line: Range<usize>, writer: &Writer, found: &mut Vec<InputEdit>) {
    let mut at = line.start;
    let mut before = None;
    while let Some(letter) = text[at..line.end].chars().next() {
        let start = at;
        let begins = before.is_none_or(|it: char| it.is_whitespace() || it == '(');
        before = Some(letter);
        at += letter.len_utf8();
        match letter {
            '\\' => at += text[at..line.end].chars().next().map_or(0, char::len_utf8),
            '`' => {
                let ticks = 1 + text[at..line.end].chars().take_while(|it| *it == '`').count();
                let inner = start + ticks;
                let Some(length) = closes(&text[inner..line.end], ticks) else {
                    at = inner;
                    continue;
                };
                at = inner + length + ticks;
                let code = text[inner..inner + length].trim();
                // Code that is already the name of a link stays that.
                let named = text[at..line.end].starts_with("](");
                if !named && let Some(place) = Place::read(code) {
                    found.push(InputEdit::new(start..at, link(&said(&place), code)));
                }
            }
            '@' | '$' if begins => {
                let Writer::User(skills) = writer else { continue };
                let rest = &text[at..line.end];
                let (name, length) = match rest.strip_prefix('"').and_then(|it| it.split_once('"')) {
                    Some((quoted, _)) if letter == '@' => (quoted, quoted.len() + 2),
                    _ => {
                        let word = rest.split(char::is_whitespace).next().unwrap_or_default();
                        let word = word.trim_end_matches(['.', ',', ':', ';', '!', '?', ')']);
                        (word, word.len())
                    }
                };
                let named = match letter {
                    '@' => is_path(name).then(|| {
                        let short = split_path(name.trim_end_matches(['/', '\\'])).1;
                        link(short, name)
                    }),
                    _ => skills.iter().any(|it| it == name).then(|| link(name, &format!("{SKILL}{name}"))),
                };
                if let Some(named) = named {
                    found.push(InputEdit::new(start..at + length, named));
                    at += length;
                }
            }
            _ => {}
        }
    }
}

/// Where code ends that began with so many ticks.
fn closes(rest: &str, ticks: usize) -> Option<usize> {
    let mut at = 0;
    while let Some(next) = rest[at..].find('`') {
        let run = rest[at + next..].chars().take_while(|it| *it == '`').count();
        if run == ticks {
            return Some(at + next);
        }
        at += next + run;
    }
    None
}

fn is_path(name: &str) -> bool {
    name.contains(['/', '\\', '.']) && !name.contains(['@', '<', '>'])
}

/// The name of a file, and the line in it if one is meant.
fn said(place: &Place) -> String {
    let name = split_path(&place.path).1;
    place.line.map_or(name.to_owned(), |line| format!("{name} · L{line}"))
}

fn link(name: &str, target: &str) -> String {
    let mut link = String::from("[");
    for letter in name.chars() {
        if letter.is_ascii_punctuation() {
            link.push('\\');
        }
        link.push(letter);
    }
    link + "](<" + &target.replace('\\', "\\\\") + ">)"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(text: &str, writer: &Writer, tables: bool) -> String {
        let mut shown = text.to_owned();
        for it in edits(text, writer, tables).into_iter().rev() {
            shown.replace_range(it.range, &it.replacement);
        }
        shown
    }

    #[test]
    fn a_path_in_code_becomes_the_name_of_the_file() {
        let shown = |it| shown(it, &Writer::Agent, true);
        assert_eq!(shown("In `src/sync/queue.ts`."), "In [queue\\.ts](<src/sync/queue.ts>).");
        assert_eq!(shown("At `src/a_b.rs:12`"), "At [a\\_b\\.rs · L12](<src/a_b.rs:12>)");
        assert_eq!(shown("At ``C:\\a\\b.rs``"), "At [b\\.rs](<C:\\\\a\\\\b.rs>)");
        for same in ["`npm test`", "[`src/a.rs`](src/a.rs)", "```\n`src/a.rs`\n```", "`src/a.rs", "@src/a.rs"]
        {
            assert_eq!(shown(same), same);
        }
    }

    #[test]
    fn files_and_skills_are_named_in_what_the_user_wrote() {
        let user = Writer::User(vec!["review".into()]);
        let shown = |it| shown(it, &user, true);
        assert_eq!(shown("See @src/a.rs, please"), "See [a\\.rs](<src/a.rs>), please");
        assert_eq!(
            shown("@\"my notes/a b.md\" and @src/lib/"),
            "[a b\\.md](<my notes/a b.md>) and [lib](<src/lib/>)"
        );
        assert_eq!(shown("$review it for $5"), "[review](<skill:review>) it for $5");
        for same in ["me@example.org", "@someone", "`$review`", "$reviews"] {
            assert_eq!(shown(same), same);
        }
        assert!(names_any("a @b/c", &[]) && !names_any("a $review", &[]));
    }

    #[test]
    fn a_table_is_set_apart() {
        let table = "| a | b |\n|---|:-:|\n| `x/y.rs` | 2 |";
        let shown = |it: &str| shown(it, &Writer::Agent, true);
        assert_eq!(
            shown(&format!("So:\n\n{table}\n\nDone")),
            format!("So:\n\n~~~~{TABLE}\n{table}\n~~~~\n\nDone")
        );
        for same in ["a | b\nc | d", "```\n| a |\n| - |\n```", "| a | b |\n| - |", "- | a |\n  | - |"] {
            assert_eq!(shown(same), same);
        }
    }
}
