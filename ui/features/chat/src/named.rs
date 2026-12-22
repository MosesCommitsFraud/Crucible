//! What a text shows in another way than it is written: a path in code and the names of files and skills stand
//! there with a sign, and a table is set apart so that it can be copied, as a callout is to have its own look.

use std::ops::Range;

use crucible_kit::tex::{self, Fence, Passed, closes, fenced, lines};
use crucible_kit::{Place, split_path};
use crucible_proto::{KeptKey, kept_keys_in};
use rune_kit::markdown::{InputEdit, InputTransform};

use crate::callout;

/// What the code of a table is said to be written in.
pub(crate) const TABLE: &str = "table-to-copy";
/// Where the name of a skill leads.
pub(crate) const SKILL: &str = "skill:";
/// The same for a key that is kept in a file, which leads nowhere.
pub(crate) const KEY: &str = "key:";
pub(crate) const MACHINE: &str = "machine:";
pub(crate) const MODEL: &str = "model:";

/// Who wrote a text, since only the user names files with `@` and skills with `$`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Writer {
    Agent,
    /// With the skills there are among those the text may name.
    User(Vec<String>),
}

/// `tables` says whether they are set apart, and `math` whether formulas are drawn.
pub(crate) fn transform(writer: Writer, tables: bool, math: bool) -> InputTransform {
    let key = (writer.clone(), tables, math);
    let all = move |text: &str| {
        let own = edits(text, &writer, tables);
        if math { own } else { without_formulas(text, own) }
    };
    InputTransform::new(all).key(key)
}

/// With those that keep formulas as they were written, where nothing else changes the text. What is set apart
/// is gone through once more on its own.
fn without_formulas(text: &str, own: Vec<InputEdit>) -> Vec<InputEdit> {
    let mut all = tex::as_source(text);
    let mut taken: Vec<Range<usize>> = own.iter().map(|it| it.range.clone()).collect();
    let apart = own.windows(2).filter(|it| begins_apart(&it[0].replacement));
    taken.extend(apart.map(|it| it[0].range.start..it[1].range.end));
    all.retain(|it| !taken.iter().any(|taken| taken.contains(&it.range.start)));
    all.extend(own);
    // What is put in at the same place as another keeps its order.
    all.sort_by_key(|it| it.range.start);
    all
}

/// Whether the user names any file, skill or key in it.
pub(crate) fn names_any(text: &str, skills: &[(String, String)]) -> bool {
    let named = || Writer::User(skills.iter().map(|it| it.0.clone()).collect());
    let may = text.contains(['@', '$']) || !kept_keys_in(text).is_empty();
    may && !edits(text, &named(), false).is_empty()
}

fn edits(text: &str, writer: &Writer, tables: bool) -> Vec<InputEdit> {
    let mut found = Vec::new();
    let keys = if *writer == Writer::Agent { Vec::new() } else { kept_keys_in(text) };
    let mut lines = lines(text).peekable();
    let mut fence = Fence::default();
    while let Some(line) = lines.next() {
        let written = &text[line.clone()];
        if !matches!(fence.pass(written), Passed::Text) {
            continue;
        }
        if tables && let Some((name, end)) = callout_at(text, line.clone(), writer, &mut lines) {
            set_apart(text, line.start..end, &name, &mut found);
            continue;
        }
        if tables && lines.peek().is_some_and(|next| begins_table(written, &text[next.clone()])) {
            let mut end = line.end;
            while let Some(row) = lines.next_if(|it| goes_on(&text[it.clone()])) {
                end = row.end;
            }
            set_apart(text, line.start..end, TABLE, &mut found);
            continue;
        }
        in_line(text, line, writer, &keys, &mut found);
    }
    found
}

fn set_apart(text: &str, whole: Range<usize>, name: &str, found: &mut Vec<InputEdit>) {
    let fence = "~".repeat(longest_wave(&text[whole.clone()]).max(3) + 1);
    found.push(InputEdit::insert(whole.start, format!("{fence}{name}\n")));
    found.push(InputEdit::insert(whole.end, format!("\n{fence}")));
}

fn begins_apart(put_in: &str) -> bool {
    put_in.starts_with("~~~") && put_in.ends_with('\n')
}

/// Where a callout that begins with this line ends, and what it is named to its block.
fn callout_at(
    text: &str,
    line: Range<usize>,
    writer: &Writer,
    lines: &mut std::iter::Peekable<impl Iterator<Item = Range<usize>>>,
) -> Option<(String, usize)> {
    let written = &text[line.clone()];
    let mut end = line.end;
    if let Some(kind) = callout::begins(written) {
        let mut above = written;
        while let Some(next) = lines.next_if(|it| callout::goes_on(above, &text[it.clone()])) {
            (above, end) = (&text[next.clone()], next.end);
        }
        return Some((callout::named(Some(kind)), end));
    }
    if *writer != Writer::Agent || !callout::begins_insight(written) {
        return None;
    }
    // While the agent writes, it goes on to the end.
    for next in lines.by_ref() {
        end = next.end;
        if callout::ends_insight(&text[next]) {
            break;
        }
    }
    Some((callout::named(None), end))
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

fn in_line(
    text: &str,
    line: Range<usize>,
    writer: &Writer,
    keys: &[(Range<usize>, KeptKey)],
    found: &mut Vec<InputEdit>,
) {
    let mut at = line.start;
    let mut before = None;
    while let Some(letter) = text[at..line.end].chars().next() {
        let start = at;
        if let Some((range, key)) = keys.iter().find(|it| it.0.start == start) {
            found.push(InputEdit::new(range.clone(), link(&key.name, &format!("{KEY}{}", key.name))));
            (at, before) = (range.end, Some(')'));
            continue;
        }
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
    fn a_kept_key_is_only_named() {
        let file = format!("/srv/crucible/secrets/files/{}", "0f".repeat(16));
        let said = format!("Use {} now", KeptKey { name: "MY_KEY".into(), file }.written());
        let user = Writer::User(Vec::new());
        assert_eq!(shown(&said, &user, true), "Use [MY\\_KEY](<key:MY_KEY>) now");
        assert!(names_any(&said, &[]) && !shown(&said, &Writer::Agent, true).contains(KEY));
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

    #[test]
    fn a_callout_is_set_apart() {
        let shown = |it: &str| shown(it, &Writer::Agent, true);
        assert_eq!(
            shown("So:\n\n> [!TIP]\n> See `a/b.rs`\nas well\n\nDone"),
            "So:\n\n~~~~callout-tip\n> [!TIP]\n> See `a/b.rs`\nas well\n~~~~\n\nDone"
        );
        assert_eq!(
            shown("`★ Insight ─────`\nOne\n`─────`\nDone"),
            "~~~~callout-insight\n`★ Insight ─────`\nOne\n`─────`\n~~~~\nDone"
        );
        for same in ["> A quotation", "```\n> [!TIP]\n```", "★ Insight"] {
            assert_eq!(shown(same), same);
        }
        assert!(edits("★ Insight ─────\nOne", &Writer::User(Vec::new()), true).is_empty());
    }
}
