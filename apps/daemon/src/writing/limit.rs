//! Keeps what a model reads short, and what it wrote clean.

use serde_json::Value;

const EARLIER: &str = "[Earlier content truncated]\n\n";
const CUT: &str = "\n[Content truncated]\n";
/// The longest title of a thread.
const TITLE: usize = 120;

/// Where the letter with this number begins.
fn at(text: &str, letters: usize) -> usize {
    text.char_indices().nth(letters).map_or(text.len(), |it| it.0)
}

/// Leaves out what is too much at the end.
pub fn end(text: &str, most: usize) -> String {
    let cut = at(text, most);
    if cut == text.len() { text.to_owned() } else { format!("{}\n\n[truncated]", &text[..cut]) }
}

/// Leaves out what is too much in the middle: a message says at both ends what it wants.
pub fn middle(text: &str, most: usize) -> String {
    let letters = text.chars().count();
    if letters <= most {
        return text.to_owned();
    }
    let left = most.saturating_sub(CUT.len());
    let (head, tail) = (left.div_ceil(2), left / 2);
    format!("{}{CUT}{}", &text[..at(text, head)], &text[at(text, letters - tail)..])
}

/// What of a conversation says what it is about: the first message of the user, then the newest of both.
pub fn conversation(said: &[(bool, String)], most: usize, each: usize) -> String {
    let name = |users: bool| if users { "USER:\n" } else { "ASSISTANT:\n" };
    let first = said.iter().position(|it| it.0);
    let newest = |users: bool| said.iter().enumerate().rev().filter(move |it| it.1.0 == users).map(|it| it.0);
    let mut left = most.saturating_sub(EARLIER.len());
    let mut kept: Vec<Option<String>> = vec![None; said.len()];
    // Answers get what is left, but at least the newest one has a place.
    let spare = if said.iter().any(|it| !it.0) { each } else { 0 };
    for (at, reserve) in
        first.into_iter().chain(newest(true)).map(|it| (it, spare)).chain(newest(false).map(|it| (it, 0)))
    {
        let (users, text) = &said[at];
        let room = left.saturating_sub(reserve + name(*users).len() + 2).min(each);
        if kept[at].is_some() || room <= CUT.len() {
            continue;
        }
        let part = format!("{}{}", name(*users), middle(text.trim(), room));
        left = left.saturating_sub(part.chars().count() + 2);
        kept[at] = Some(part);
    }
    let whole =
        kept.iter().zip(said).all(|(it, said)| it.as_ref().is_some_and(|it| it.ends_with(said.1.trim())));
    let parts: Vec<String> = kept.into_iter().flatten().collect();
    format!("{}{}", if whole { "" } else { EARLIER }, parts.join("\n\n"))
}

/// The title of a thread as the model wrote it, or `None` if it is none.
pub fn title(written: &str) -> Option<String> {
    // Some put the whole answer into the title.
    let inner = serde_json::from_str::<Value>(written).ok();
    let written = inner.as_ref().and_then(|it| it["title"].as_str()).unwrap_or(written);
    let line = written.trim().lines().next()?.trim();
    let quoted = ['\'', '"', '`'].into_iter().find_map(|it| line.strip_prefix(it)?.strip_suffix(it));
    let line = quoted.filter(|it| !it.contains(['\'', '"', '`'])).unwrap_or(line);
    let title = line.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() || ["new thread", "title"].contains(&title.to_lowercase().as_str()) {
        return None;
    }
    let cut = at(&title, TITLE);
    Some(if cut == title.len() { title } else { format!("{}...", title[..at(&title, TITLE - 3)].trim_end()) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_texts_are_cut_where_it_hurts_least() {
        assert_eq!((end("äbc", 3), end("äbcd", 3)), ("äbc".into(), "äbc\n\n[truncated]".into()));
        let long = format!("{}{}", "a".repeat(50), "z".repeat(50));
        let cut = middle(&long, 41);
        assert_eq!(cut, format!("{}{CUT}{}", "a".repeat(10), "z".repeat(10)));
        assert_eq!(middle("short", 41), "short");
    }

    #[test]
    fn the_first_message_and_the_newest_stay() {
        let said = |users: bool, text: &str| (users, text.to_owned());
        let short = [said(true, "fix it"), said(false, "done")];
        assert_eq!(conversation(&short, 1000, 200), "USER:\nfix it\n\nASSISTANT:\ndone");
        let long: Vec<_> = (0..20)
            .flat_map(|it| {
                [said(true, &format!("ask {it} {}", "x".repeat(60))), said(false, &format!("answer {it}"))]
            })
            .collect();
        let kept = conversation(&long, 600, 100);
        assert!(kept.starts_with("[Earlier content truncated]\n\nUSER:\nask 0 "));
        assert!(kept.contains("ask 19 ") && kept.ends_with("ASSISTANT:\nanswer 19"));
        assert!(!kept.contains("ask 5 ") && kept.chars().count() <= 600);
    }

    #[test]
    fn a_title_is_one_clean_line() {
        let clean = |it: &str| title(it).unwrap_or_default();
        assert_eq!(clean("  \"Fix   the login\"  \nmore"), "Fix the login");
        assert_eq!(clean("{\"title\": \"Fix the login\"}"), "Fix the login");
        assert_eq!(clean("Say \"no\""), "Say \"no\"");
        assert_eq!((title(" \n"), title("New thread"), title("title")), (None, None, None));
        let long = clean(&"wörd ".repeat(40));
        assert!(long.ends_with("wörd...") || long.ends_with("..."));
        assert!(long.chars().count() <= 120);
    }
}
