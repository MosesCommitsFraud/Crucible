//! Numbers of issues and pull requests in what was written, made into links.

use std::borrow::Cow;

/// GitHub leads from the address of an issue to the pull request if the number is one.
/// `page` is the one that the words belong to. Others than GitHub write other addresses.
pub fn linked<'a>(said: &'a str, page: &str) -> Cow<'a, str> {
    let github = page.split_once("/pull/").or_else(|| page.split_once("/issues/"));
    let Some((repository, _)) = github else { return said.into() };
    if !said.contains('#') {
        return said.into();
    }
    let mut out = String::with_capacity(said.len() + 80);
    let mut fence = None;
    for line in said.split_inclusive('\n') {
        let start = line.trim_start();
        // Only as many signs as at its beginning end it, with nothing behind them.
        let mark = ['`', '~'].into_iter().find_map(|it| {
            let after = start.trim_start_matches(it);
            let long = start.len() - after.len();
            (long >= 3).then_some((it, long, after.trim().is_empty()))
        });
        match (fence, mark) {
            (None, Some((it, long, _))) => fence = Some((it, long)),
            (Some((open, least)), Some((it, long, true))) if open == it && long >= least => fence = None,
            (None, None) => {
                of_line(line, repository, &mut out);
                continue;
            }
            _ => {}
        }
        out.push_str(line);
    }
    out.into()
}

/// Where in what was written stands what is at `at` once its numbers are links. It has to be before the first of
/// them in its line.
pub fn origin(said: &str, page: &str, at: usize) -> usize {
    let (mut start, mut before) = (0, 0);
    for line in said.split_inclusive('\n') {
        let end = start + line.len();
        let after = linked(&said[..end], page).len();
        if at < after {
            return end.min(start + (at - before));
        }
        (start, before) = (end, after);
    }
    said.len()
}

fn of_line(line: &str, repository: &str, out: &mut String) {
    // Within code and within the words or the address of a link they stay as they are.
    let (mut code, mut brackets) = (false, 0_u32);
    let mut before = ' ';
    let mut rest = line;
    while let Some(it) = rest.chars().next() {
        let free = !code && brackets == 0 && (before.is_whitespace() || "(,;:".contains(before));
        if it == '#' && free {
            let (number, after) =
                rest[1..].split_at(rest[1..].bytes().take_while(u8::is_ascii_digit).count());
            if !number.is_empty()
                && !after.starts_with(|it: char| it.is_alphanumeric() || it == '_' || it == '-')
            {
                out.push_str(&format!("[#{number}]({repository}/issues/{number})"));
                (rest, before) = (after, '0');
                continue;
            }
        }
        match it {
            '`' => code = !code,
            '[' => brackets += 1,
            ']' => brackets = brackets.saturating_sub(1),
            _ => {}
        }
        // The address after the words of a link.
        if it == '(' && before == ']' {
            let end = rest.find(')').map_or(rest.len(), |it| it + 1);
            out.push_str(&rest[..end]);
            (rest, before) = (&rest[end..], ')');
            continue;
        }
        out.push(it);
        before = it;
        rest = &rest[it.len_utf8()..];
    }
}

#[cfg(test)]
mod tests {
    use super::{linked, origin};

    const PAGE: &str = "https://github.com/a/b/pull/7";

    #[test]
    fn a_number_becomes_a_link() {
        assert_eq!(linked("Closes #37.", PAGE), "Closes [#37](https://github.com/a/b/issues/37).");
        assert_eq!(linked("(#1, #2)", PAGE).matches("/issues/").count(), 2);
        assert_eq!(linked("ä #4", PAGE), "ä [#4](https://github.com/a/b/issues/4)");
    }

    #[test]
    fn a_place_is_found_again_among_links() {
        let said = "Closes #37 and #4\n\n- [ ] a #5\n- [ ] b\n";
        let shown = linked(said, PAGE);
        for (shown, place) in shown.match_indices("[ ]").zip(said.match_indices("[ ]")) {
            assert_eq!(origin(said, PAGE, shown.0), place.0);
        }
    }

    #[test]
    fn code_links_headings_and_other_words_stay() {
        for said in [
            "`#3`",
            "```\n#3\n```\n",
            "````\n```\n#3\n```\n#3\n````\n",
            "```\n#3\n```a\n#3\n```\n",
            "[see #3](https://a.b/#4)",
            "# 3 things",
            "#3a",
            "a#3",
            "ä#3",
            "#",
        ] {
            assert_eq!(linked(said, PAGE), said);
        }
        assert_eq!(linked("#3", "https://gitlab.com/a/b/-/merge_requests/7"), "#3");
    }
}
