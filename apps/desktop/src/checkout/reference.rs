//! What a user writes to name a pull request: its number, its address, or the command that checks it out. The forms
//! are those of T3 Code, see THIRD_PARTY_NOTICES.md.

/// A pull request the way it was named.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub number: u64,
    /// Without the command around it.
    pub said: String,
    /// The host and the repository of an address.
    pub place: Option<String>,
}

/// What each command is before it says which one.
const COMMANDS: [&[&str]; 14] = [
    &["gh", "pr", "checkout"],
    &["gh", "pr", "co"],
    &["gh", "co"],
    &["glab", "mr", "checkout"],
    &["az", "repos", "pr", "checkout", "--id"],
    &["fj", "pr", "checkout"],
    &["fj", "pr", "co"],
    &["gt", "pr", "checkout"],
    &["gt", "pr", "co"],
    &["tea", "pr", "checkout"],
    &["tea", "pr", "co"],
    &["tea", "pull", "checkout"],
    &["tea", "pulls", "checkout"],
    &["tea", "pulls", "co"],
];

/// What stands between the repository and the number, on each kind of server.
const BETWEEN: [&str; 5] = ["/-/merge_requests/", "/pull-requests/", "/pullrequest/", "/pulls/", "/pull/"];

impl Reference {
    pub fn read(typed: &str) -> Option<Self> {
        let words: Vec<_> = typed.split_whitespace().collect();
        let after = |command: &&[&str]| {
            let same = command.len() < words.len()
                && command.iter().zip(&words).all(|(it, word)| it.eq_ignore_ascii_case(word));
            same.then(|| words[command.len()..].join(" "))
        };
        let said = COMMANDS.iter().find_map(after).unwrap_or_else(|| typed.trim().to_owned());
        if let Some((place, number)) = page(&said) {
            return Some(Self { number, said, place: Some(place) });
        }
        let digits = said.strip_prefix('#').unwrap_or(&said);
        let number = whole(digits)?;
        Some(Self { number, said: digits.to_owned(), place: None })
    }

    /// Whether the one at this address is meant. A number alone means the one of the project.
    pub fn is_at(&self, url: &str) -> bool {
        let there = || page(url).map(|it| it.0);
        self.place.as_ref().is_none_or(|it| there().is_some_and(|there| there.eq_ignore_ascii_case(it)))
    }
}

/// Where the repository is and the number, from the address of a pull request.
fn page(url: &str) -> Option<(String, u64)> {
    let (scheme, rest) = url.split_once("://")?;
    if !["http", "https"].iter().any(|it| scheme.eq_ignore_ascii_case(it)) || rest.contains(' ') {
        return None;
    }
    let rest = rest.split(['?', '#']).next()?;
    let (place, after) = BETWEEN.into_iter().find_map(|it| rest.split_once(it))?;
    let number = whole(after.split('/').next()?)?;
    // The name of a server alone is no repository.
    place.split_once('/').is_some_and(|it| !it.1.is_empty()).then(|| (place.to_owned(), number))
}

fn whole(digits: &str) -> Option<u64> {
    let plain = !digits.is_empty() && digits.bytes().all(|it| it.is_ascii_digit());
    digits.parse().ok().filter(|it| plain && *it > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pull_request_is_named_in_many_ways() {
        let number = |typed: &str| Reference::read(typed).map(|it| (it.number, it.place));
        for typed in ["42", " #42 ", "gh pr checkout 42", "GH  pr co #42", "glab mr checkout 42"] {
            assert_eq!(number(typed), Some((42, None)), "{typed}");
        }
        for typed in ["az repos pr checkout --id 42", "tea pulls co 42", "fj pr checkout 42"] {
            assert_eq!(number(typed), Some((42, None)), "{typed}");
        }
        for (typed, place) in [
            ("https://github.com/o/r/pull/42", "github.com/o/r"),
            ("https://github.com/o/r/pull/42/files?w=1#diff", "github.com/o/r"),
            ("gh pr checkout https://github.com/o/r/pull/42", "github.com/o/r"),
            ("https://gitlab.com/a/b/c/-/merge_requests/42", "gitlab.com/a/b/c"),
            ("https://codeberg.org/o/r/pulls/42", "codeberg.org/o/r"),
            ("https://bitbucket.org/o/r/pull-requests/42", "bitbucket.org/o/r"),
            ("https://dev.azure.com/o/p/_git/r/pullrequest/42", "dev.azure.com/o/p/_git/r"),
        ] {
            assert_eq!(number(typed), Some((42, Some(place.to_owned()))), "{typed}");
        }
        for typed in ["", "#", "0", "gh pr checkout 0", "42a", "fix-42", "gh pr checkout 42 --force"] {
            assert_eq!(number(typed), None, "{typed}");
        }
        for typed in ["https://github.com/o/r/issues/42", "https://github.com/pull/42", "ftp://a/b/pull/1"] {
            assert_eq!(number(typed), None, "{typed}");
        }
    }

    #[test]
    fn an_address_means_only_the_one_that_is_there() {
        let there = "https://github.com/O/r/pull/42";
        assert!(Reference::read("#42").unwrap().is_at(there));
        assert!(Reference::read("https://github.com/o/r/pull/42/files").unwrap().is_at(there));
        assert!(!Reference::read("https://github.com/else/r/pull/42").unwrap().is_at(there));
    }
}
