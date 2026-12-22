//! The colours in the text of a theme, so that a long one can be found through.

use std::ops::Range;

use super::super::vscode::string;

/// A longer text is shown plain, since it is gone through at every key.
const LONGEST: usize = 20_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Name,
    String,
    Number,
    Word,
}

pub fn parts(json: &str) -> Vec<(Range<usize>, Part)> {
    let mut parts = Vec::new();
    if json.len() > LONGEST {
        return parts;
    }
    let mut at = 0;
    while let Some(letter) = json[at..].chars().next() {
        let rest = &json[at..];
        let part = match letter {
            '"' => string(rest).map(|long| {
                let named = rest[long..].trim_start().starts_with(':');
                (long, if named { Part::Name } else { Part::String })
            }),
            '-' | '0'..='9' => number(rest).map(|long| (long, Part::Number)),
            _ => ["true", "false", "null"]
                .iter()
                .find(|it| rest.starts_with(**it))
                .map(|it| (it.len(), Part::Word)),
        };
        match part {
            Some((long, part)) => {
                parts.push((at..at + long, part));
                at += long;
            }
            None => at += letter.len_utf8(),
        }
    }
    parts
}

/// How long the number at the start is.
fn number(rest: &str) -> Option<usize> {
    let digits = |from: usize| from + rest[from..].bytes().take_while(u8::is_ascii_digit).count();
    let sign = usize::from(rest.starts_with('-'));
    let mut end = digits(sign);
    if end == sign {
        return None;
    }
    if rest[end..].starts_with('.') && digits(end + 1) > end + 1 {
        end = digits(end + 1);
    }
    if rest[end..].starts_with(['e', 'E']) {
        let sign = usize::from(rest[end + 1..].starts_with(['+', '-']));
        let power = digits(end + 1 + sign);
        if power > end + 1 + sign {
            end = power;
        }
    }
    Some(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_told_apart_into_its_parts() {
        let json = r#"{"a\"b" : "ü", "n": [-1.5e+3, 2., true], "open"#;
        let found: Vec<_> = parts(json).into_iter().map(|(at, part)| (&json[at], part)).collect();
        assert_eq!(
            found,
            [
                (r#""a\"b""#, Part::Name),
                ("\"ü\"", Part::String),
                ("\"n\"", Part::Name),
                ("-1.5e+3", Part::Number),
                ("2", Part::Number),
                ("true", Part::Word),
            ]
        );
        assert_eq!(parts(&"1 ".repeat(LONGEST)), []);
    }
}
