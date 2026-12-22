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
    let mut fence = Fence::default();
    for line in lines(text) {
        let written = &text[line.clone()];
        match fence.pass(written) {
            Passed::Text => in_line(text, line, &mut found),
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

fn in_line(text: &str, line: Range<usize>, found: &mut Vec<InputEdit>) {
    let mut at = line.start;
    while let Some(letter) = text[at..line.end].chars().next() {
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
                at = inner + closes(&text[inner..line.end], ticks).map_or(0, |it| it + ticks);
            }
            '$' => found.push(InputEdit::insert(start, "\\")),
            _ => {}
        }
    }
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
    }
}
