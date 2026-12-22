//! Why an agent asks for a secret, with the page where the user finds it as a link in the sentence.

/// What stands before the link, its address, and what stands after it.
#[derive(Debug, PartialEq, Eq)]
pub struct Parts<'a> {
    pub before: String,
    pub link: Option<&'a str>,
    pub after: &'a str,
}

/// Puts the link where the reason has it, else at the end. Without one of its own it is the only one in the reason.
pub fn parts<'a>(reason: &'a str, url: Option<&'a str>) -> Parts<'a> {
    let reason = reason.trim();
    let found = links(reason);
    let same = |one: &str, other: &str| one.trim_end_matches('/') == other.trim_end_matches('/');
    let only = || found.first().map(|it| it.1).filter(|first| found.iter().all(|it| same(it.1, first)));
    let Some(link) = url.or_else(only) else {
        return Parts { before: reason.to_owned(), link: None, after: "" };
    };
    let Some((at, there)) = found.into_iter().find(|it| same(it.1, link)) else {
        let gap = if reason.is_empty() { "" } else { " " };
        return Parts { before: format!("{reason}{gap}"), link: Some(link), after: "" };
    };
    let (before, after) = (&reason[..at], &reason[at + there.len()..]);
    // Of `[name](link)` only the name stays, and of `<link>` and a quoted one nothing around it.
    if let Some((head, name)) = before.strip_suffix("](").and_then(|it| it.rsplit_once('['))
        && let Some(rest) = after.strip_prefix(')')
    {
        let gap = if name.is_empty() { "" } else { " " };
        return Parts { before: format!("{head}{name}{gap}"), link: Some(link), after: rest };
    }
    let bare = |(open, close): (char, char)| before.strip_suffix(open).zip(after.strip_prefix(close));
    let bare = [('<', '>'), ('`', '`')].into_iter().find_map(bare);
    let (before, after) = bare.unwrap_or((before, after));
    Parts { before: before.to_owned(), link: Some(link), after }
}

/// Every address in the words, with its place.
fn links(words: &str) -> Vec<(usize, &str)> {
    let (mut all, mut at) = (Vec::new(), 0);
    while let Some(found) = ["https://", "http://"].iter().filter_map(|it| words[at..].find(it)).min() {
        let start = at + found;
        let rest = &words[start..];
        let ends = |it: char| it.is_whitespace() || "<>\"'`[]".contains(it);
        let mut link = &rest[..rest.find(ends).unwrap_or(rest.len())];
        // What ends a sentence is not part of it, and a bracket only if it was opened within.
        while let Some(last) = link.chars().next_back().filter(|it| ".,;:!?*_)".contains(*it)) {
            if last == ')' && link.matches('(').count() >= link.matches(')').count() {
                break;
            }
            link = &link[..link.len() - 1];
        }
        if !link.ends_with("//") {
            all.push((start, link));
        }
        at = start + link.len().max("http://".len());
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_link_stands_where_the_reason_has_it() {
        let check = |reason: &str, url: Option<&str>, said: (&str, Option<&str>, &str)| {
            let it = parts(reason, url);
            assert_eq!((it.before.as_str(), it.link, it.after), said, "{reason}");
        };
        let page = "https://example.com/keys";
        check("For the push", None, ("For the push", None, ""));
        check("For the push.", Some(page), ("For the push. ", Some(page), ""));
        check("Get it at https://example.com/keys.", None, ("Get it at ", Some(page), "."));
        check("(see https://example.com/keys)", None, ("(see ", Some(page), ")"));
        check("See [keys](https://example.com/keys) now", None, ("See keys ", Some(page), " now"));
        check("At <https://example.com/keys/>.", Some(page), ("At ", Some(page), "."));
        let wiki = "https://example.com/a_(b)";
        check("At https://example.com/a_(b), or not", None, ("At ", Some(wiki), ", or not"));
        let two = "https://a.example or https://b.example";
        check(two, None, (two, None, ""));
        check("https:// is no page", None, ("https:// is no page", None, ""));
    }
}
