//! Markdown with formulas, which are drawn or stay as they were written.

use std::ops::Range;

use crucible_theme::font;
use rune_kit::markdown::{InputEdit, InputTransform};
use rune_kit::{Markdown, math};

use crate::Look;

/// What the code of a formula is said to be written in where it is not to be drawn.
const SOURCE: &str = "tex";

impl Look {
    /// What stands outside of a conversation, such as a file or the notes of a release.
    pub fn markdown(&self, said: &str) -> Markdown {
        let shown = Markdown::new(said)
            .selectable(true)
            .scroll_wide(true)
            .style(self.theme.markdown().body_font(font::UI));
        if self.math || !math::may_have_math(said) {
            return shown;
        }
        shown.input_transform(InputTransform::new(as_source).key(SOURCE))
    }
}

/// What has to change in a text so that nothing in it is taken for a formula.
pub fn as_source(text: &str) -> Vec<InputEdit> {
    let mut found = Vec::new();
    if !math::may_have_math(text) {
        return found;
    }
    let (mut fence, mut indented) = (Fence::default(), Indented::default());
    // Where the code between ticks ends that goes on in the next line.
    let mut past = 0;
    for line in lines(text) {
        let written = &text[line.clone()];
        if fence.0.is_none() && indented.pass(written) {
            continue;
        }
        match fence.pass(written) {
            Passed::Text => past = in_line(text, line.start.max(past)..line.end, &mut found),
            Passed::Code => {}
            Passed::Begins => {
                let sign = written.trim_start_matches([' ', '\t', '>']);
                let language = sign.trim_start_matches(['`', '~']).trim_start();
                let word = language.split(char::is_whitespace).next().unwrap_or_default();
                if math::is_math_fence(Some(word)) {
                    let at = line.end - language.len();
                    found.push(InputEdit::new(at..at + word.len(), SOURCE));
                }
            }
        }
    }
    found
}

/// Whether lines are code because they are indented. In a list they belong to one of its points.
struct Indented {
    /// The last line was empty, or code.
    apart: bool,
    listed: bool,
}

impl Default for Indented {
    fn default() -> Self {
        Self { apart: true, listed: false }
    }
}

impl Indented {
    fn pass(&mut self, line: &str) -> bool {
        let words = line.trim_start();
        let deep = line.starts_with("    ") || line.starts_with('\t');
        if words.is_empty() {
            self.apart = true;
        } else if !deep || !self.apart || self.listed {
            let number = words.trim_start_matches(|it: char| it.is_ascii_digit());
            let point = words.starts_with(['-', '*', '+']) || number.len() < words.len();
            let sign = if number.len() < words.len() { number } else { words };
            let point =
                point && (sign.starts_with(['-', '*', '+', '.', ')'])) && sign[1..].starts_with([' ', '\t']);
            self.listed = point || self.listed && (!self.apart || line.starts_with([' ', '\t']));
            self.apart = false;
        } else {
            return true;
        }
        false
    }
}

/// Where the code between ticks ends that begins here, at the latest before an empty line.
fn closes_later(text: &str, ticks: usize) -> Option<usize> {
    let rest = lines(text).skip(1).find(|it| {
        let line = &text[it.clone()];
        line.trim().is_empty() || fenced(line).is_some()
    });
    closes(&text[..rest.map_or(text.len(), |it| it.start)], ticks)
}

/// Goes through what is left of a line and says up to where the text is known then.
fn in_line(text: &str, line: Range<usize>, found: &mut Vec<InputEdit>) -> usize {
    let mut at = line.start;
    while let Some(letter) = text.get(at..line.end).and_then(|it| it.chars().next()) {
        let start = at;
        at += letter.len_utf8();
        match letter {
            '\\' => {
                let next = text[at..line.end].chars().next();
                at += next.map_or(0, char::len_utf8);
                // Without formulas these are brackets that begin no link.
                match next {
                    Some('(') => found.push(InputEdit::new(start..at, "(")),
                    Some('[') => found.push(InputEdit::new(start..at, "&#91;")),
                    _ => {}
                }
            }
            '`' => {
                let ticks = 1 + text[at..line.end].chars().take_while(|it| *it == '`').count();
                let inner = start + ticks;
                at = inner + closes_later(&text[inner..], ticks).map_or(0, |it| it + ticks);
            }
            '$' => found.push(InputEdit::insert(start, "\\")),
            _ => {}
        }
    }
    at
}

/// What a line is to the code blocks of its text.
pub enum Passed {
    Text,
    Code,
    /// The code begins with the next line.
    Begins,
}

/// The code block that a text is in while its lines are gone through, by the sign it began with.
#[derive(Default)]
pub struct Fence(Option<(char, usize)>);

impl Fence {
    pub fn pass(&mut self, line: &str) -> Passed {
        match (self.0, fenced(line)) {
            (Some(open), mark) => {
                let ends = mark.is_some_and(|it| it.0 == open.0 && it.1 >= open.1);
                if ends && line.trim_matches([' ', '\t', '>', open.0]).is_empty() {
                    self.0 = None;
                }
                Passed::Code
            }
            (None, Some(mark)) => {
                self.0 = Some(mark);
                Passed::Begins
            }
            (None, None) => Passed::Text,
        }
    }
}

/// The lines without what ends them.
pub fn lines(text: &str) -> impl Iterator<Item = Range<usize>> {
    let mut at = 0;
    text.split_inclusive('\n').map(move |line| {
        let start = at;
        at += line.len();
        start..start + line.trim_end_matches(['\n', '\r']).len()
    })
}

/// The sign of a code block at the beginning of a line, even in a list or a quotation.
pub fn fenced(line: &str) -> Option<(char, usize)> {
    let line = line.trim_start_matches([' ', '\t', '>']);
    let sign = line.chars().next().filter(|it| matches!(it, '`' | '~'))?;
    let count = line.chars().take_while(|it| *it == sign).count();
    (count >= 3 && !(sign == '`' && line[count..].contains('`'))).then_some((sign, count))
}

/// Where code between so many ticks ends.
pub fn closes(rest: &str, ticks: usize) -> Option<usize> {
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

#[cfg(test)]
mod tests {
    use super::as_source;

    #[test]
    fn formulas_stay_as_they_were_written() {
        let shown = |text: &str| {
            let mut shown = text.to_owned();
            for it in as_source(text).into_iter().rev() {
                shown.replace_range(it.range, &it.replacement);
            }
            shown
        };
        assert_eq!(shown("So $x^2$ and \\(y\\)"), "So \\$x^2\\$ and (y\\)");
        assert_eq!(shown("$$\na\n$$"), "\\$\\$\na\n\\$\\$");
        assert_eq!(shown("> ```math\n> $a$\n> ```\n$b$"), "> ```tex\n> $a$\n> ```\n\\$b\\$");
        for same in ["It costs \\$5", "Run `echo $HOME`", "```sh\necho $HOME\n```", "Mathe"] {
            assert_eq!(shown(same), same);
        }
        // Code may also be indented or go on in the next line.
        for same in ["Run:\n\n    echo $HOME\n\n    echo $USER", "\techo $HOME", "Run `echo\n$HOME` now"] {
            assert_eq!(shown(same), same);
        }
        assert_eq!(shown("Pay\n    $5"), "Pay\n    \\$5");
        assert_eq!(shown("- a\n\n    $5"), "- a\n\n    \\$5");
        assert_eq!(shown("A ` and\n\n$b$ ` c"), "A ` and\n\n\\$b\\$ ` c");
        assert_eq!(shown("`a\nb` $c"), "`a\nb` \\$c");
    }
}
