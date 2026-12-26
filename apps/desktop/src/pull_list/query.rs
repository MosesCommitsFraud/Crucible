//! What is typed into the search for pull requests: words, and qualifiers as GitHub knows them.

use std::ops::Range;

use crucible_proto::{PullTraits, ReviewWanted, is_me};

/// GitHub's own qualifiers that the list cannot apply. They are left out rather than taken for labels with a colon, so
/// that a search copied from there still finds something.
const LEFT_OUT: &str = "archived assignee base closed commenter comments created head in interactions involves \
    language linked mentions merged milestone no org project reactions repo review-involves review-requested \
    reviewed-by sort state team team-review-requested team-review-requested-user updated user \
    user-review-requested";
/// How many labels a search names at most.
const MOST: usize = 10;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Asked {
    pub words: String,
    pub traits: PullTraits,
}

/// Where a quoted part that starts at `from` ends, if it does. `\"` is a quote in it, unless the part could end there.
fn quoted_end(text: &str, from: usize) -> Option<usize> {
    let mut before = None;
    for (at, it) in text[from + 1..].char_indices() {
        let at = from + 1 + at;
        if it == '"' {
            let after = text[at + 1..].chars().next();
            if before != Some('\\') || after.is_none_or(|it| it.is_whitespace() || it == ',') {
                return Some(at + 1);
            }
        }
        before = Some(it);
    }
    None
}

/// The parts of `text` between those that `splits` says part them, quoted ones whole. A quote that is never closed
/// parts them too.
fn parts(text: &str, splits: fn(char) -> bool) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let (mut at, mut from) = (0, None);
    while let Some(it) = text[at..].chars().next() {
        let next = match it {
            '"' => quoted_end(text, at),
            it if splits(it) => None,
            it => Some(at + it.len_utf8()),
        };
        match next {
            Some(next) => {
                from.get_or_insert(at);
                at = next;
            }
            None => {
                found.extend(from.take().map(|from| from..at));
                at += it.len_utf8();
            }
        }
    }
    found.extend(from.map(|from| from..at));
    found
}

/// Without the quotes around it.
fn unquoted(text: &str) -> String {
    let (mut said, mut at) = (String::new(), 0);
    while let Some(it) = text[at..].chars().next() {
        match (it, quoted_end(text, at).filter(|_| it == '"')) {
            (_, Some(end)) => {
                said.push_str(&text[at + 1..end - 1].replace("\\\"", "\""));
                at = end;
            }
            ('"', None) => at += 1,
            (it, None) => {
                said.push(it);
                at += it.len_utf8();
            }
        }
    }
    said.trim().to_owned()
}

fn list(text: &str) -> Vec<String> {
    let names = parts(text, |it| it == ',').into_iter().map(|it| unquoted(&text[it]));
    names.filter(|it| !it.is_empty()).take(MOST).collect()
}

/// The words to look for one by one, those in quotes together.
pub fn terms(words: &str) -> Vec<String> {
    let all = parts(words, char::is_whitespace).into_iter().map(|it| unquoted(&words[it]));
    all.filter(|it| !it.trim().is_empty()).collect()
}

/// `-label:bug` is `(true, "label", "bug")`.
fn qualifier(part: &str) -> Option<(bool, &str, &str)> {
    let (negated, rest) = part.strip_prefix('-').map_or((false, part), |it| (true, it));
    let (key, value) = rest.split_once(':')?;
    let fits = key.starts_with(|it: char| it.is_ascii_alphabetic())
        && key.chars().all(|it| it.is_ascii_alphanumeric() || it == '_' || it == '-');
    (fits && !unquoted(value).is_empty()).then_some((negated, key, value))
}

pub fn read(text: &str) -> Asked {
    let mut asked = Asked::default();
    let mut words = Vec::new();
    // Two different authors: no pull request has both, so neither counts.
    let mut authors: Vec<String> = Vec::new();
    for part in parts(text, char::is_whitespace).into_iter().map(|it| &text[it]) {
        if !take(part, &mut asked.traits, &mut authors) {
            words.push(part);
        }
    }
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b) || is_me(a) && is_me(b);
    let one = authors.first().filter(|one| authors.iter().all(|it| same(it, one)));
    asked.traits.author = one.cloned();
    asked.traits.labels.truncate(MOST);
    asked.traits.without.truncate(MOST);
    asked.words = words.join(" ");
    asked
}

/// Whether a part of the search says what a pull request has to be like. Otherwise it is a word to look for.
fn take(part: &str, traits: &mut PullTraits, authors: &mut Vec<String>) -> bool {
    let Some((negated, name, raw)) = qualifier(part) else { return false };
    let value = unquoted(raw);
    let (key, low) = (name.to_ascii_lowercase(), value.to_lowercase());
    match key.as_str() {
        "label" => {
            let names = list(raw);
            if names.is_empty() {
                return false;
            }
            if negated { traits.without.extend(names) } else { traits.labels.push(names) }
        }
        "author" => authors.extend((!negated).then_some(value)),
        "draft" => match low.as_str() {
            "true" | "false" => {
                traits.draft = Some((low == "true") != negated);
            }
            _ => return false,
        },
        // Of what else GitHub knows here, the state is chosen in the menu.
        "is" => {
            if low == "draft" {
                traits.draft = Some(!negated);
            }
        }
        "review" => {
            let review = match low.as_str() {
                "approved" => ReviewWanted::Approved,
                "changes_requested" | "changes-requested" => ReviewWanted::Refused,
                "required" | "review-required" => ReviewWanted::Needed,
                "none" => ReviewWanted::None,
                _ => return false,
            };
            if !negated {
                traits.review = Some(review);
            }
        }
        "status" | "checks" => {
            let passing = match low.as_str() {
                "success" | "passing" => true,
                "failure" | "failing" => false,
                _ => return false,
            };
            if !negated {
                traits.passing = Some(passing);
            }
        }
        _ if LEFT_OUT.split_whitespace().any(|it| it == key) => {}
        "type" if low == "pr" && !negated => {}
        // An address is something to look for. Anything else is a label with a colon in its name.
        _ if value.starts_with('/') => return false,
        _ => {
            let names =
                list(raw).into_iter().map(|it| if it.contains(':') { it } else { format!("{name}:{it}") });
            let names: Vec<_> = names.collect();
            if names.is_empty() {
                return false;
            }
            if negated { traits.without.extend(names) } else { traits.labels.push(names) }
        }
    }
    true
}

/// The search without the parts that say what `about` finds in them, since the menu says otherwise now.
pub fn without(text: &str, about: fn(&PullTraits) -> bool) -> String {
    let mut left = text.to_owned();
    for part in parts(text, char::is_whitespace).into_iter().rev() {
        if about(&read(&text[part.clone()]).traits) {
            let rest = left[part.end..].trim_start().to_owned();
            left.truncate(part.start);
            left.push_str(&rest);
        }
    }
    left.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(text: &str) -> Vec<Vec<String>> {
        read(text).traits.labels
    }

    #[test]
    fn qualifiers_are_told_from_words() {
        let asked = read(
            "fix  label:bug author:@me the -label:\"good first issue\" draft:false review:approved checks:failing",
        );
        assert_eq!(asked.words, "fix the");
        let traits = asked.traits;
        assert_eq!(traits.labels, [["bug"]]);
        assert_eq!(traits.without, ["good first issue"]);
        assert_eq!(traits.author.as_deref(), Some("@me"));
        assert_eq!((traits.draft, traits.review), (Some(false), Some(ReviewWanted::Approved)));
        assert_eq!(traits.passing, Some(false));
        assert_eq!(
            read("#41 time 12:30"),
            Asked { words: "#41 time 12:30".into(), traits: PullTraits::default() }
        );
    }

    #[test]
    fn labels_may_have_spaces_commas_and_colons() {
        assert_eq!(labels(r#"label:"a b",c"#), [["a b", "c"]]);
        assert_eq!(labels(r#"label:"a\"b""#), [[r#"a"b"#]]);
        assert_eq!(labels("area:ui,api"), [["area:ui", "area:api"]]);
        assert_eq!(labels("label:a label:b"), [["a"], ["b"]]);
        // One that is not closed yet says nothing on its own.
        assert_eq!(read(r#"label:"a b"#).words, r#"label: a b"#);
    }

    #[test]
    fn what_github_knows_and_the_list_does_not_is_left_out() {
        let asked = read("is:open is:pr repo:o/r sort:updated-desc type:pr export");
        assert_eq!(asked, Asked { words: "export".into(), traits: PullTraits::default() });
        assert_eq!(read("https://example.org/pull/1").words, "https://example.org/pull/1");
        assert_eq!(read("is:draft").traits.draft, Some(true));
        assert_eq!(read("author:ana author:bob").traits.author, None);
        assert_eq!(read("author:me author:@ME").traits.author.as_deref(), Some("me"));
    }

    #[test]
    fn a_choice_in_the_menu_takes_the_place_of_what_was_typed() {
        let text = "export draft:true  label:bug is:draft csv";
        assert_eq!(without(text, |it| it.draft.is_some()), "export label:bug csv");
        assert_eq!(without(text, |it| it.passing.is_some()), text);
    }
}
