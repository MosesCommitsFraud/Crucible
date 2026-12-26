//! What a new branch is called: first after the message, then the way a model puts it.

use crucible_proto::{Naming, ThreadId, Writing};

/// The longest name, without the prefix.
const LENGTH: usize = 64;
/// What the clients begin a name with that they make up.
const OWN: &str = "crucible/";

/// Latin letters that are another one with something added.
const FOLDED: [(&str, &str); 15] = [
    ("àáâãåāăą", "a"),
    ("çćĉċč", "c"),
    ("ďđð", "d"),
    ("èéêëēĕėęě", "e"),
    ("ĝğġģ", "g"),
    ("ìíîïĩīĭįı", "i"),
    ("ĺļľŀł", "l"),
    ("ñńņňŋ", "n"),
    ("òóôõøōŏő", "o"),
    ("ŕŗř", "r"),
    ("śŝşšș", "s"),
    ("ţťŧț", "t"),
    ("ùúûũūŭůűų", "u"),
    ("ýÿŷ", "y"),
    ("źżž", "z"),
];

/// Turns words into something that can be the name of a branch, or a part of one.
fn fragment(words: &str) -> String {
    let mut name = String::new();
    for letter in words.trim().to_lowercase().chars() {
        match letter {
            'a'..='z' | '0'..='9' | '_' => name.push(letter),
            'ä' | 'æ' => name.push_str("ae"),
            'ö' | 'œ' => name.push_str("oe"),
            'ü' => name.push_str("ue"),
            'ß' => name.push_str("ss"),
            '\'' | '"' | '`' => {}
            '/' => {
                name.truncate(name.trim_end_matches(['-', '/', '_']).len());
                name.push('/');
            }
            _ => match FOLDED.iter().find(|it| it.0.contains(letter)) {
                Some((_, plain)) => name.push_str(plain),
                None if name.ends_with(['-', '/']) => {}
                None => name.push('-'),
            },
        }
    }
    let ends = ['-', '/', '_'];
    let name = name.trim_matches(ends);
    // Only plain letters are left.
    name[..name.len().min(LENGTH)].trim_end_matches(ends).to_owned()
}

/// The branch for a commit that is called like this.
pub fn feature(subject: &str) -> String {
    let name = fragment(subject);
    match name.as_str() {
        "" => "feature/update".to_owned(),
        name if name.contains('/') => name.to_owned(),
        name => format!("feature/{name}"),
    }
}

/// Puts the prefix in front that the user chose, as far as Git takes it.
fn prefixed(prefix: &str, name: &str) -> String {
    let parts = prefix.split('/').map(|part| {
        let plain = part.split(|it: char| !it.is_ascii_alphanumeric() && it != '_');
        plain.filter(|it| !it.is_empty()).collect::<Vec<_>>().join("-")
    });
    let parts: Vec<String> = parts.filter(|it| !it.is_empty()).chain([name.to_owned()]).collect();
    parts.join("/")
}

/// The issue that a client named the branch for.
pub fn issue(branch: &str) -> Option<u64> {
    let (number, _) = branch.strip_prefix(OWN)?.strip_prefix("issue-")?.split_once('-')?;
    number.parse().ok()
}

/// Whether nobody chose this name: a client made it up from the first message. One that says which issue it is for
/// stays as it is, because the pull request closes that one. `Issue 2 of the list` makes the same name, but means none.
pub fn made_up(branch: &str, thread: ThreadId, said: &str) -> bool {
    let id = thread.to_string();
    branch.strip_prefix(OWN).is_some_and(|it| it.ends_with(&id[id.len() - 6..]))
        && issue(branch).is_none_or(|it| !is_about(said, it))
}

/// Whether a message begins the way the clients begin the one for an issue.
fn is_about(said: &str, issue: u64) -> bool {
    let rest = said.trim_start().strip_prefix(&format!("Issue #{issue}"));
    rest.is_some_and(|it| !it.starts_with(|it: char| it.is_ascii_digit()))
}

/// A name that nobody can take for one of an issue.
fn without_issue(name: String) -> String {
    match name.strip_prefix(OWN).and_then(|it| it.strip_prefix("issue-")) {
        Some(rest) if issue(&name).is_some() => format!("{OWN}{rest}"),
        _ => name,
    }
}

/// The made up name with the prefix that the user chose, which stays if no model can say it better.
pub fn plain(branch: &str, writing: &Writing) -> String {
    without_issue(match branch.strip_prefix(OWN) {
        Some(rest) if writing.naming == Naming::Prefix => prefixed(&writing.prefix, rest),
        _ => branch.to_owned(),
    })
}

/// The name a model wrote, the way the user wants names to be.
pub fn written(answer: &str, writing: &Writing) -> Option<String> {
    let name = match writing.naming {
        // Git says whether it is one.
        Naming::Own => answer.trim().to_owned(),
        Naming::Kind => without_issue(fragment(answer)),
        Naming::Prefix => match fragment(answer) {
            name if name.is_empty() => name,
            name => without_issue(prefixed(&writing.prefix, &name)),
        },
    };
    (!name.is_empty()).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ways(naming: Naming, prefix: &str) -> Writing {
        Writing { naming, prefix: prefix.into(), ..Writing::default() }
    }

    #[test]
    fn a_branch_for_a_commit_is_named_after_it() {
        assert_eq!(feature("Export notes: as CSV"), "feature/export-notes-as-csv");
        assert_eq!(feature("docs/Say more"), "docs/say-more");
        assert_eq!(feature("検索"), "feature/update");
    }

    #[test]
    fn a_name_is_plain_and_short() {
        assert_eq!(fragment("  \"Fix the Login!\" "), "fix-the-login");
        assert_eq!(fragment("feat / Müllers café -- größer"), "feat/muellers-cafe-groesser");
        assert_eq!(fragment("/.-fix//it-/"), "fix/it");
        assert_eq!(fragment("検索"), "");
        let long = fragment(&"word ".repeat(30));
        assert!(long.len() <= 64 && !long.ends_with('-'));
    }

    #[test]
    fn the_user_says_how_branches_are_named() {
        let own = |naming, prefix: &str| written("Add Search", &ways(naming, prefix)).unwrap();
        assert_eq!(own(Naming::Prefix, "crucible"), "crucible/add-search");
        assert_eq!(own(Naming::Prefix, " My Team// x/"), "My-Team/x/add-search");
        assert_eq!(own(Naming::Prefix, " / "), "add-search");
        assert_eq!(written("Feat/Add Search", &ways(Naming::Kind, "no")).unwrap(), "feat/add-search");
        assert_eq!(written(" me/ABC-1_x\n", &ways(Naming::Own, "no")).unwrap(), "me/ABC-1_x");
        for naming in [Naming::Prefix, Naming::Kind, Naming::Own] {
            assert_eq!(written(" ", &ways(naming, "crucible")), None);
        }
    }

    #[test]
    fn only_a_made_up_name_is_replaced() {
        let thread = ThreadId::new();
        let id = thread.to_string();
        let end = &id[id.len() - 6..];
        let own = format!("crucible/fix-it-{end}");
        assert!(made_up(&own, thread, "") && !made_up(&own, ThreadId::new(), ""));
        for other in [format!("crucible/issue-7-crash-{end}"), format!("task/fix-{end}"), "main".into()] {
            assert!(!made_up(&other, thread, "Issue #7: Crash"), "{other}");
        }
        assert!(made_up(&format!("crucible/issue-tracker-{end}"), thread, "Issue tracker"));
        assert_eq!(
            (issue("crucible/issue-7-crash"), issue("feature/issue-7-x"), issue("crucible/issue-7")),
            (Some(7), None, None)
        );
        assert_eq!(plain(&own, &ways(Naming::Prefix, "me")), format!("me/fix-it-{end}"));
        assert_eq!(plain(&own, &ways(Naming::Kind, "me")), own);
    }

    #[test]
    fn words_of_a_message_are_no_issue() {
        let thread = ThreadId::new();
        let id = thread.to_string();
        let own = format!("crucible/issue-2-of-the-list-{}", &id[id.len() - 6..]);
        for said in ["Issue 2 of the list: the menu flickers", "Issue #21: Crash", "Issue #2nd"] {
            assert_eq!(made_up(&own, thread, said), said != "Issue #2nd", "{said}");
        }
        // The prefix is the same unless the user chose another.
        for naming in [Naming::Prefix, Naming::Kind] {
            assert_eq!(issue(&plain(&own, &ways(naming, "crucible"))), None);
        }
        assert_eq!(written("Issue 2 menu", &ways(Naming::Prefix, "crucible")).unwrap(), "crucible/2-menu");
        assert_eq!(written("Issue 2 menu", &ways(Naming::Prefix, "me")).unwrap(), "me/issue-2-menu");
    }
}
