//! What a thread is about if its message only names issues and pull requests by their address.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use crucible_forge::Remote;

/// So many are looked up at most, and so long each may take. Nobody waits longer for a title.
const MOST: usize = 2;
const PATIENCE: Duration = Duration::from_secs(3);
const LONGEST_TITLE: usize = 300;
const LONGEST_BODY: usize = 1200;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Linked {
    address: String,
    pull: bool,
    number: u64,
}

/// The title and the beginning of the text of each, for a model.
pub async fn look_up(said: &str, root: &Path) -> Option<String> {
    let addresses = addresses(said);
    if addresses.is_empty() {
        return None;
    }
    let origin = crucible_git::origin(root).await.ok()??;
    let home = Remote::read(&origin)?;
    let mut found = Vec::new();
    for it in all(&addresses, &home).into_iter().take(MOST) {
        let subject = tokio::time::timeout(PATIENCE, subject(&it, root)).await.ok().flatten();
        found.push(match subject {
            Some((title, body)) => {
                let cut = |text: &str, most| text.chars().take(most).collect::<String>();
                let (title, body) = (cut(&title, LONGEST_TITLE), cut(&body, LONGEST_BODY));
                format!("{}\n{}", it.address, serde_json::json!({ "title": title, "body": body }))
            }
            None => format!("{}: unavailable", it.address),
        });
    }
    (!found.is_empty()).then(|| found.join("\n\n"))
}

/// The numbers of the pull requests among them that are in this repository.
pub fn pulls(addresses: &[String], home: &Remote) -> Vec<u64> {
    all(addresses, home).into_iter().filter(|it| it.pull).map(|it| it.number).collect()
}

async fn subject(of: &Linked, root: &Path) -> Option<(String, String)> {
    if of.pull {
        let detail = crate::forge::detail(root, of.number).await.ok()?;
        return Some((detail.pull?.title, detail.body));
    }
    let detail = crate::issues::detail(root, of.number).await.ok()?;
    Some((detail.issue?.title, detail.body))
}

/// Each address once, without what follows a `?` or `#` and without the end of a sentence.
fn addresses(said: &str) -> Vec<String> {
    let mut known = BTreeSet::new();
    let ends = |it: char| it.is_whitespace() || "<>|\"')]`".contains(it);
    let begins = said.match_indices("https://").map(|(at, _)| said[at..].split(ends).next().unwrap_or(""));
    let bare = begins.map(|it| {
        it.split(['?', '#']).next().unwrap_or(it).trim_end_matches(['.', ',', ':', ';', '!', '*', '/'])
    });
    bare.filter(|it| known.insert(it.to_owned())).map(str::to_owned).collect()
}

/// Each once, also if it is written in more than one way.
fn all(addresses: &[String], home: &Remote) -> Vec<Linked> {
    let mut known = BTreeSet::new();
    let linked = addresses.iter().filter_map(|it| linked(it, home));
    linked.filter(|it| known.insert((it.pull, it.number))).collect()
}

/// Only what is on the server of the project, as the user is signed in to that.
fn linked(address: &str, home: &Remote) -> Option<Linked> {
    let (host, path) = address.strip_prefix("https://")?.split_once('/')?;
    let (first, rest) = path.split_at_checked(home.path.len())?;
    if !host.eq_ignore_ascii_case(&home.host) || !first.eq_ignore_ascii_case(&home.path) {
        return None;
    }
    let mut parts = rest.strip_prefix('/')?.trim_start_matches("-/").split('/');
    let pull = match parts.next()? {
        "issues" | "work_items" => false,
        "pull" | "merge_requests" => true,
        _ => return None,
    };
    Some(Linked { address: address.to_owned(), pull, number: parts.next()?.parse().ok()? })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issues_and_pull_requests_of_the_project_are_recognized() {
        let said = "Fix https://github.com/acme/Harbor/issues/12#issuecomment-1, see \
            (https://github.com/acme/harbor/pull/7/files?w=1) and https://github.com/acme/harbor/issues/12. \
            Not https://github.com/acme/harbor-two/issues/3, https://example.org/acme/harbor/issues/4 or \
            https://github.com/acme/harbor/blob/main/a.rs";
        let home = Remote::read("git@github.com:acme/harbor.git").unwrap();
        let found = all(&addresses(said), &home);
        assert_eq!(found.iter().map(|it| (it.pull, it.number)).collect::<Vec<_>>(), [(false, 12), (true, 7)]);
        let home = Remote::read("https://git.example.org/tools/crane.git").unwrap();
        let merge = linked("https://git.example.org/tools/crane/-/merge_requests/5", &home).unwrap();
        assert!(merge.pull && merge.number == 5);
        // The path may end inside of a letter.
        assert_eq!(linked("https://git.example.org/tools/cran\u{e9}", &home), None);
    }
}
