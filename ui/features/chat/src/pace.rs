//! Shows what the agent writes in finished pieces, so that nobody reads words that still move.

use crucible_proto::{ItemId, ItemKind, Time, TurnState};
use serde::{Deserialize, Serialize};

use crate::Chat;

/// When what the agent writes is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pace {
    /// All of it once it is done.
    Whole,
    /// Each paragraph and each block of code as soon as it is finished.
    #[default]
    Pieces,
}

/// So long nothing new has to come until what is there is shown as it is, in milliseconds. An agent that stops in the
/// middle of a sentence should not look as if it had said nothing.
const STILL: Time = 800;

/// The text that is being written.
#[derive(Debug)]
pub(crate) struct Writing {
    item: ItemId,
    /// How much of it is shown.
    shown: usize,
    /// How long it was when last looked at, and since when.
    long: usize,
    since: Time,
}

impl Chat {
    /// Shows what is finished by now. Returns whether that is new, and after how long it has to be called again even
    /// if nothing comes.
    pub fn keep_pace(&mut self, pace: Pace, now: Time) -> (bool, Option<Time>) {
        let Some((item, text)) = self.newest_text() else {
            let was = self.writing.take().is_some();
            if was {
                self.arrange();
            }
            return (was, None);
        };
        let long = text.len();
        // An agent that waits for the user has said what it wanted to.
        let done = if self.waits() {
            long
        } else if pace == Pace::Pieces {
            finished(text)
        } else {
            0
        };
        let before = self.writing.take().filter(|it| it.item == item);
        let new = before.is_none();
        let mut writing = before.unwrap_or(Writing { item, shown: 0, long, since: now });
        if writing.long != long {
            (writing.long, writing.since) = (long, now);
        }
        let shown = writing.shown;
        let left = (writing.since + STILL).saturating_sub(now);
        let still = pace == Pace::Pieces && left == 0;
        writing.shown = if still { long } else { shown.max(done).min(long) };
        let (more, nothing) = (writing.shown != shown, shown == 0);
        let waits = pace == Pace::Pieces && writing.shown < long;
        self.writing = Some(writing);
        if new || (more && nothing) {
            self.arrange();
        }
        (new || more, waits.then_some(left))
    }

    fn waits(&self) -> bool {
        let last = self.conversation.as_ref().and_then(|it| it.1.turns.last());
        last.is_some_and(|it| it.state == TurnState::Waiting)
    }

    /// What the agent writes at the moment.
    fn newest_text(&self) -> Option<(ItemId, &str)> {
        let last = self.conversation.as_ref()?.1.items.last().filter(|_| self.working())?;
        match &last.kind {
            ItemKind::Text { text } => Some((last.id, text)),
            _ => None,
        }
    }

    /// How much of a text is shown.
    pub(crate) fn shown_of<'a>(&self, item: ItemId, text: &'a str) -> &'a str {
        match &self.writing {
            Some(it) if it.item == item => text.get(..it.shown).unwrap_or(text),
            _ => text,
        }
    }

    /// The text of which nothing is shown yet.
    pub(crate) fn held_back(&self) -> Option<ItemId> {
        self.writing.as_ref().filter(|it| it.shown == 0).map(|it| it.item)
    }
}

/// A block of code that has begun.
struct Fence {
    sign: u8,
    long: usize,
    indent: usize,
    /// One that began on the line of a list's item ends with it, at a line that is indented less than this.
    least: usize,
}

/// How much of a text that is still being written stands: all up to the last blank line, the last block of code or
/// the last whole item of a list. A heading waits for what comes below it.
pub(crate) fn finished(text: &str) -> usize {
    let (mut done, mut start) = (0, 0);
    let mut fence: Option<Fence> = None;
    let mut heading = false;
    for whole in text.split_inclusive('\n') {
        let end = start + whole.len();
        let line = whole.trim_end();
        if !whole.ends_with('\n') {
            // It may still become something else, but a new item ends the one before it.
            if fence.is_none() && !heading && item(line).is_some_and(|it| it.content < line.len()) {
                done = start;
            }
            break;
        }
        if fence.as_ref().is_some_and(|it| !line.is_empty() && indent(line).1 < it.least) {
            fence = None;
        }
        match &fence {
            Some(open) => {
                let (at, wide) = indent(line);
                let same = line[at..].bytes().take_while(|it| *it == open.sign).count();
                if same >= open.long && wide <= open.indent + 3 && at + same == line.len() {
                    fence = None;
                    done = end;
                }
            }
            None => {
                let item = item(line);
                if item.is_some() && !heading {
                    done = start;
                }
                if let Some(open) = opens(line, item) {
                    (fence, heading) = (Some(open), false);
                } else if line.is_empty() {
                    done = if heading { done } else { end };
                } else {
                    if !heading && line.starts_with('#') && is_heading(line) {
                        done = start;
                    }
                    heading = is_heading(line);
                }
            }
        }
        start = end;
    }
    done
}

/// Where the words of a line begin, and in which column that is.
fn indent(line: &str) -> (usize, usize) {
    let mut wide = 0;
    for (at, sign) in line.bytes().enumerate() {
        match sign {
            b' ' => wide += 1,
            b'\t' => wide += 4 - wide % 4,
            _ => return (at, wide),
        }
    }
    (line.len(), wide)
}

/// The item of a list that begins on a line.
#[derive(Clone, Copy)]
struct Begun {
    /// Where its words begin, and in which column.
    content: usize,
    column: usize,
}

fn item(line: &str) -> Option<Begun> {
    let (at, wide) = indent(line);
    let rest = &line[at..];
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let long = match rest.as_bytes().get(digits)? {
        b'-' | b'*' | b'+' if digits == 0 => 1,
        b'.' | b')' if (1..=9).contains(&digits) => digits + 1,
        _ => return None,
    };
    let (gap, column) = indent(&rest[long..]);
    (gap > 0).then_some(Begun { content: at + long + gap, column: wide + long + column })
}

fn opens(line: &str, item: Option<Begun>) -> Option<Fence> {
    let (at, indent, least) = match item {
        Some(it) => (it.content, it.column, it.column),
        None => {
            let (at, wide) = indent(line);
            (at, wide, 0)
        }
    };
    let rest = &line[at..];
    let sign = rest.bytes().next().filter(|it| matches!(it, b'`' | b'~'))?;
    let long = rest.bytes().take_while(|it| *it == sign).count();
    // Three signs that end on the same line are only words in the font of code.
    let words = sign == b'`' && rest[long..].contains('`');
    (long >= 3 && !words).then_some(Fence { sign, long, indent, least })
}

/// A heading, or a line of bold words that stands for one.
fn is_heading(line: &str) -> bool {
    let line = line.trim_start_matches(' ');
    let signs = line.bytes().take_while(|it| *it == b'#').count();
    if (1..=6).contains(&signs) {
        return line[signs..].is_empty() || line[signs..].starts_with([' ', '\t']);
    }
    let bold = line.strip_suffix(':').unwrap_or(line);
    let bold = bold.strip_prefix("**").and_then(|it| it.strip_suffix("**"));
    bold.is_some_and(|it| !it.is_empty() && !it.contains("**"))
}

#[cfg(test)]
mod tests {
    use super::finished;

    #[track_caller]
    fn stands(text: &str, done: &str) {
        assert_eq!(&text[..finished(text)], done);
    }

    #[test]
    fn a_paragraph_stands_once_a_blank_line_follows() {
        stands("The first", "");
        stands("The first\nstill the first", "");
        stands("The first.\n\nThe sec", "The first.\n\n");
        stands("The first.\r\n\r\nThe sec", "The first.\r\n\r\n");
        stands("One.\n  \t\nTwo.\n\n", "One.\n  \t\nTwo.\n\n");
    }

    #[test]
    fn a_block_of_code_stands_once_it_is_closed() {
        stands("So:\n\n```rust\nfn main() {}\n\nlet", "So:\n\n");
        stands("```rust\nfn main() {}\n```\nAnd", "```rust\nfn main() {}\n```\n");
        stands("````md\n```\ninner\n```\n\n", "");
        stands("~~~\n```\n\n~~~\nx", "~~~\n```\n\n~~~\n");
        // Only words that look like code.
        stands("```npm test``` runs.\n\nMore", "```npm test``` runs.\n\n");
    }

    #[test]
    fn an_item_stands_once_the_next_one_begins() {
        stands("- one\n- two\n- ", "- one\n");
        stands("- one\n- two\n- th", "- one\n- two\n");
        stands("1. one\n2. two\n", "1. one\n");
        // A minus alone may still become a line across.
        stands("one\n-", "");
        // Code in an item ends with the item.
        stands("- ```\n  a\n\n  b\n- next\n", "- ```\n  a\n\n  b\n");
    }

    #[test]
    fn a_heading_waits_for_what_is_below_it() {
        stands("Done.\n\n## Next\n\n", "Done.\n\n");
        stands("Done.\n## Next\n", "Done.\n");
        stands("## Next\n\nWords.\n\nMo", "## Next\n\nWords.\n\n");
        stands("**Next:**\n\n- one\n- tw", "**Next:**\n\n- one\n");
        stands("#nothing\n\nx", "#nothing\n\n");
    }

    #[test]
    fn any_beginning_of_a_text_can_be_cut() {
        let text = "# Überschrift\n\n- ä\n\t- ```\n\t  ö\n\t  ```\n1) ü\n\n~~~x\n🦀\n~~~\n**Ende**\n\nJa.";
        let mut before = 0;
        for (at, _) in text.char_indices() {
            let done = finished(&text[..at]);
            assert!(text.is_char_boundary(done) && done <= at, "{at}");
            assert!(done >= before, "{at}: {done} after {before}");
            before = done;
        }
    }
}
