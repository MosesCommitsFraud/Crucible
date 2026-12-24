//! Files and addresses that are mentioned in text.

use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    Web(String),
    File(Place),
    /// Another thread, by its id.
    Thread(String),
    /// A pull request or an issue as people write it: `#12`, or `owner/name#12` for one of another repository.
    Number(String),
}

/// A place in a file as compilers, agents and people write it: `src/main.rs:42`, `src/main.rs:42:7` or
/// `src/main.rs#L42`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub path: String,
    pub line: Option<usize>,
}

impl Place {
    /// Whether the whole text is such a place. It is not known whether there is such a file.
    pub fn read(text: &str) -> Option<Self> {
        let (path, line) = match text.split_once("#L") {
            Some((path, line)) => (path, Some(number(line)?)),
            None => {
                let (path, last) = numbered(text);
                let (path, first) = if last.is_some() { numbered(path) } else { (path, None) };
                (path, first.or(last))
            }
        };
        if path.contains(|it: char| it.is_whitespace() || "*?<>|\"'`$".contains(it)) || path.contains("://") {
            return None;
        }
        let name = path.rsplit(['/', '\\']).next()?;
        let ending = name.rsplit_once('.')?.1;
        let named = (1..=12).contains(&ending.len())
            && ending.chars().all(|it| it.is_ascii_alphanumeric())
            && ending.chars().any(|it| it.is_ascii_alphabetic());
        // Without a folder or a line, it may as well be a method or a domain.
        let sure = line.is_some() || name.len() < path.len();
        (named && sure).then(|| Self { path: path.into(), line })
    }
}

/// Splits off a number after a colon. Of `42-50`, the first one counts.
fn numbered(text: &str) -> (&str, Option<usize>) {
    match text.rsplit_once(':').map(|(path, line)| (path, number(line))) {
        Some((path, Some(line))) => (path, Some(line)),
        _ => (text, None),
    }
}

fn number(text: &str) -> Option<usize> {
    let first = text.split(['-', '–']).next()?;
    first.parse().ok().filter(|_| text.chars().all(|it| it.is_ascii_digit() || "-–L".contains(it)))
}

pub fn is_web(address: &str) -> bool {
    address.starts_with("https://") || address.starts_with("http://")
}

/// What is mentioned at this byte of a line, and from where to where.
pub fn link_at(line: &str, at: usize) -> Option<(Range<usize>, Link)> {
    let apart = |it: char| it.is_whitespace() || "\"'`<>|│".contains(it);
    let word = around(line, 0..line.len(), at, apart)?;
    if let Some(start) = ["https://", "http://"].iter().find_map(|it| line[word.clone()].find(it)) {
        let start = word.start + start;
        let mut address = line[start..word.end].trim_end_matches(END);
        // A bracket belongs to the address only if it was opened in it.
        let count = |it: &str, bracket| it.matches(bracket).count();
        while let Some(shorter) = address.strip_suffix(')').filter(|it| count(it, ')') >= count(it, '(')) {
            address = shorter.trim_end_matches(END);
        }
        let range = start..start + address.len();
        return range.contains(&at).then(|| (range, Link::Web(address.into())));
    }
    let place = |range: Range<usize>| {
        let text = line[range.clone()].trim_end_matches(END);
        let range = range.start..range.start + text.len();
        Place::read(text).filter(|_| range.contains(&at)).map(|it| (range, Link::File(it)))
    };
    place(word.clone()).or_else(|| place(around(line, word, at, |it| "()[]{}=,".contains(it))?))
}

/// What may follow on something without being a part of it.
const END: [char; 6] = ['.', ',', ';', ':', '!', '?'];

/// The part of `within` around `at` that nothing splits.
fn around(line: &str, within: Range<usize>, at: usize, apart: impl Fn(char) -> bool) -> Option<Range<usize>> {
    let here = line.get(at..within.end)?.chars().next()?;
    if apart(here) {
        return None;
    }
    let before = line.get(within.start..at)?;
    let start = before.char_indices().rev().find(|it| apart(it.1)).map_or(0, |(at, it)| at + it.len_utf8());
    let end = line[at..within.end].find(&apart).map_or(within.end, |it| at + it);
    Some(within.start + start..end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, line: Option<usize>) -> Option<Place> {
        Some(Place { path: path.into(), line })
    }

    #[test]
    fn places_are_told_from_other_code() {
        for (text, place) in [
            ("src/main.rs", file("src/main.rs", None)),
            ("src/main.rs:42", file("src/main.rs", Some(42))),
            ("main.rs:42:7", file("main.rs", Some(42))),
            ("src/main.rs:42-50", file("src/main.rs", Some(42))),
            ("src/main.rs#L42-L50", file("src/main.rs", Some(42))),
            ("app/(shop)/[id]/page.tsx", file("app/(shop)/[id]/page.tsx", None)),
            (r"C:\code\main.rs:3", file(r"C:\code\main.rs", Some(3))),
            (".github/.gitignore", file(".github/.gitignore", None)),
        ] {
            assert_eq!(Place::read(text), place, "{text}");
        }
        for text in [
            "main.rs",
            "foo.bar()",
            "and/or",
            "1.0/2.0",
            "std::process::exit",
            "a/b",
            "https://a.b/c.d",
            "src/*.rs",
            "cargo run src/main.rs",
            "localhost:3000",
            "",
            "12:30",
            "x/y.",
            "$HOME/a.b",
        ] {
            assert_eq!(Place::read(text), None, "{text}");
        }
    }

    #[test]
    fn a_line_mentions_files_and_addresses() {
        let find = |line: &str, at: &str| {
            let at = line.find(at).unwrap();
            link_at(line, at).map(|(range, link)| (line[range].to_owned(), link))
        };
        let web = |it: &str| Some((it.to_owned(), Link::Web(it.into())));
        let place = |text: &str, path: &str, line| {
            Some((text.to_owned(), Link::File(Place { path: path.into(), line: Some(line) })))
        };
        assert_eq!(
            find("  --> src/log/writer.rs:3:5", "log"),
            place("src/log/writer.rs:3:5", "src/log/writer.rs", 3)
        );
        assert_eq!(find("at run (/app/x.js:10:5)", "app"), place("/app/x.js:10:5", "/app/x.js", 10));
        assert_eq!(find("src/a.rs:7: error", "src"), place("src/a.rs:7", "src/a.rs", 7));
        assert_eq!(find("see (https://a.b/c_(d)), or", "b/"), web("https://a.b/c_(d)"));
        assert_eq!(find("see (https://a.b/c).", "b/"), web("https://a.b/c"));
        assert_eq!(find("Local: http://localhost:3000/", "3000"), web("http://localhost:3000/"));
        assert_eq!(find("ä src/ü.rs:1 ö", "ü"), place("src/ü.rs:1", "src/ü.rs", 1));
        for (line, at) in [("a  b", " "), ("src/a.rs:7", "7"), ("no link", "link"), ("(src/a.rs:1)", ")")] {
            assert_eq!(find(line, at).is_some(), at == "7", "{line}");
        }
        assert_eq!(link_at("ü", 1), None);
        assert_eq!(link_at("short", 9), None);
    }
}
