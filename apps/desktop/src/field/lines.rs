//! What each line of a message is while it is typed: a heading, an item of a list, a line of code and so on.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Bullet,
    /// With what the item counts.
    Number,
    Task(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Words,
    Heading(u8),
    Quote,
    Item {
        sign: Sign,
        /// How many items it lies in.
        depth: usize,
    },
    Rule,
    /// Begins or ends a block of code.
    Fence {
        opens: bool,
    },
    Code,
}

/// Where a line begins, where its words begin behind what makes it a list and such, and where it ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub kind: Kind,
    pub start: usize,
    pub body: usize,
    pub end: usize,
}

impl Line {
    /// Whether what stands before the words is drawn in another way.
    pub fn has_sign(&self) -> bool {
        matches!(self.kind, Kind::Heading(_) | Kind::Quote | Kind::Item { .. })
    }
}

/// The letter of a fence and how many there are of it.
type Fence = (char, usize);

fn fence(line: &str) -> Option<(Fence, &str)> {
    let letter = line.chars().next().filter(|it| matches!(it, '`' | '~'))?;
    let rest = line.trim_start_matches(letter);
    let length = line.len() - rest.len();
    (length >= 3 && !rest.contains('`')).then_some(((letter, length), rest.trim()))
}

/// The language that stands behind the fence.
pub fn language(line: &str) -> Option<&str> {
    fence(line).map(|it| it.1.split_whitespace().next().unwrap_or_default())
}

/// The same marks that close what `line` opens.
pub fn closing(line: &str) -> Option<String> {
    fence(line).map(|((letter, length), _)| letter.to_string().repeat(length))
}

/// How long the blanks are at the start.
fn blanks(text: &str) -> usize {
    text.len() - text.trim_start_matches([' ', '\t']).len()
}

/// The sign of an item and how long it is with the blanks around it.
fn item(line: &str) -> Option<(Sign, usize)> {
    let indent = blanks(line);
    let rest = &line[indent..];
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let (sign, length) = match rest.as_bytes().get(digits)? {
        b'-' | b'*' | b'+' if digits == 0 => (Sign::Bullet, 1),
        b'.' | b')' if (1..=9).contains(&digits) => (Sign::Number, digits + 1),
        _ => return None,
    };
    let space = blanks(&rest[length..]);
    if space == 0 {
        return None;
    }
    let body = indent + length + space;
    let task =
        line[body..].strip_prefix('[').and_then(|it| it.split_at_checked(1)).filter(|_| sign == Sign::Bullet);
    if let Some((mark @ (" " | "x" | "X"), after)) = task
        && let Some(after) = after.strip_prefix(']')
        && (after.is_empty() || blanks(after) > 0)
    {
        return Some((Sign::Task(mark != " "), body + 3 + blanks(after)));
    }
    Some((sign, body))
}

/// How deep the words of an item stand, where a tab counts as four.
fn column(text: &str) -> usize {
    text.chars().map(|it| if it == '\t' { 4 } else { 1 }).sum()
}

pub fn lines(text: &str) -> Vec<Line> {
    let mut found = Vec::new();
    let mut code: Option<Fence> = None;
    // How far the words of the items around stand to the right.
    let mut around: Vec<usize> = Vec::new();
    let mut start = 0;
    for line in text.split('\n') {
        let end = start + line.len();
        let (kind, body) = if let Some((letter, length)) = code {
            let closes =
                fence(line).is_some_and(|it| it.0.0 == letter && it.0.1 >= length && it.1.is_empty());
            if closes {
                code = None;
                (Kind::Fence { opens: false }, 0)
            } else {
                (Kind::Code, 0)
            }
        } else if let Some((sign, _)) = fence(line) {
            code = Some(sign);
            (Kind::Fence { opens: true }, 0)
        } else if matches!(line.trim_end(), "---" | "***" | "___") {
            (Kind::Rule, 0)
        } else if let Some((sign, body)) = item(line) {
            let indent = column(&line[..blanks(line)]);
            around.retain(|it| *it <= indent);
            let depth = around.len();
            let mark = if matches!(sign, Sign::Task(_)) { line.find('[').unwrap_or(body) } else { body };
            around.push(column(&line[..mark]));
            (Kind::Item { sign, depth }, body)
        } else {
            let level = line.bytes().take_while(|it| *it == b'#').count();
            if (1..=6).contains(&level) && blanks(&line[level..]) > 0 {
                (Kind::Heading(level as u8), level + blanks(&line[level..]))
            } else if let Some(rest) = line.strip_prefix('>')
                && blanks(rest) > 0
            {
                (Kind::Quote, 2)
            } else {
                (Kind::Words, 0)
            }
        };
        // An empty line does not end a list.
        if !matches!(kind, Kind::Item { .. }) && !line.trim().is_empty() {
            around.clear();
        }
        found.push(Line { kind, start, body: start + body, end });
        start = end + 1;
    }
    found
}

/// The line that `at` is in.
pub fn line_at(lines: &[Line], at: usize) -> usize {
    lines.partition_point(|it| it.end < at).min(lines.len().saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str) -> Vec<Kind> {
        lines(text).into_iter().map(|it| it.kind).collect()
    }

    #[test]
    fn lines_are_known_by_how_they_begin() {
        let item = |sign, depth| Kind::Item { sign, depth };
        let text = "# One\n#42\n> Said\n---\n- a\n  - b\n    1. c\n\n- [x] d\n- [ ]\n12) e\n-no";
        let expected = [
            Kind::Heading(1),
            Kind::Words,
            Kind::Quote,
            Kind::Rule,
            item(Sign::Bullet, 0),
            item(Sign::Bullet, 1),
            item(Sign::Number, 2),
            Kind::Words,
            item(Sign::Task(true), 0),
            item(Sign::Task(false), 0),
            item(Sign::Number, 0),
            Kind::Words,
        ];
        assert_eq!(kinds(text), expected);
        let bodies: Vec<_> = lines(text).iter().map(|it| text[it.body..it.end].to_owned()).collect();
        assert_eq!(bodies, ["One", "#42", "Said", "---", "a", "b", "c", "", "d", "", "e", "-no"]);
    }

    #[test]
    fn nothing_is_a_list_inside_of_code() {
        let text = "```rust\n- a\n~~~\n```\n- b";
        let (open, close) = (Kind::Fence { opens: true }, Kind::Fence { opens: false });
        let item = Kind::Item { sign: Sign::Bullet, depth: 0 };
        assert_eq!(kinds(text), [open, Kind::Code, Kind::Code, close, item]);
        assert_eq!(kinds("```\nstill typed"), [open, Kind::Code]);
        assert_eq!((language("```rust x"), language("text")), (Some("rust"), None));
        assert_eq!(closing("~~~~js").as_deref(), Some("~~~~"));
    }

    #[test]
    fn a_place_belongs_to_one_line() {
        let found = lines("ab\n\nc");
        assert_eq!([0, 2, 3, 4, 5].map(|it| line_at(&found, it)), [0, 0, 1, 2, 2]);
    }
}
