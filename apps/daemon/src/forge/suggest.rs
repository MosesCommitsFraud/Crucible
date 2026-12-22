//! What the user may mean while they write: people, labels, issues and pull requests on GitHub.

use std::path::Path;

use crucible_proto::{Failure, Person, PullState, Reason, Reference, Suggest, Suggested};
use serde_json::Value;

use super::{ask, list};

const PEOPLE: &str = "query=query($owner: String!, $name: String!, $words: String) { \
    repository(owner: $owner, name: $name) { mentionableUsers(first: 50, query: $words) { nodes { login name } } } }";

const LABELS: &str = "query=query($owner: String!, $name: String!, $words: String) { \
    repository(owner: $owner, name: $name) { labels(first: 100, query: $words) { nodes { name color description } } } }";

const FOUND: &str = "query=query($search: String!) { search(query: $search, type: ISSUE, first: 50) { nodes { \
    __typename ... on Issue { number title state } ... on PullRequest { number title state } } } }";

const NUMBERED: &str = "query=query($owner: String!, $name: String!, $number: Int!) { \
    repository(owner: $owner, name: $name) { issueOrPullRequest(number: $number) { \
    __typename ... on Issue { number title state } ... on PullRequest { number title state } } } }";

pub async fn suggest(folder: &Path, what: Suggest, words: &str) -> Result<Suggested, Failure> {
    match what {
        Suggest::People => {
            let said = of_repository(folder, words, PEOPLE).await?;
            let people = nodes(&said["mentionableUsers"]).iter().filter_map(person).collect();
            Ok(Suggested { people, ..Suggested::default() })
        }
        Suggest::Labels => {
            let said = of_repository(folder, words, LABELS).await?;
            Ok(Suggested { labels: list::labels(&said["labels"]["nodes"]), ..Suggested::default() })
        }
        Suggest::References('#') => {
            let search = format!("search={}", search(words));
            let found = ["api", "graphql", "-F", &search, "-f", FOUND];
            let (named, said) = tokio::join!(numbered(folder, words), ask(folder, &found));
            let mut references: Vec<_> = named.into_iter().collect();
            let said = said?;
            let more = nodes(&said["data"]["search"]).iter().filter_map(reference);
            let first = references.first().map(|it| it.number);
            references.extend(more.filter(|it| Some(it.number) != first));
            Ok(Suggested { references, ..Suggested::default() })
        }
        Suggest::References(_) => Err(Reason::NotOffered.into()),
    }
}

async fn of_repository(folder: &Path, words: &str, query: &str) -> Result<Value, Failure> {
    let words = format!("words={words}");
    // Only what `-F` gives is filled in by `gh`, and the user's words are left as they are.
    let asked = ["api", "graphql", "-F", "owner={owner}", "-F", "name={repo}", "-f", &words, "-f", query];
    Ok(ask(folder, &asked).await?["data"]["repository"].take())
}

/// The one with this number, which a search would not find. There may be none.
async fn numbered(folder: &Path, words: &str) -> Option<Reference> {
    let number: u32 = words.parse().ok()?;
    let number = format!("number={number}");
    let asked = ["api", "graphql", "-F", "owner={owner}", "-F", "name={repo}", "-F", &number, "-f", NUMBERED];
    reference(&ask(folder, &asked).await.ok()?["data"]["repository"]["issueOrPullRequest"])
}

/// The words stand between quotation marks, so that none of them asks for something else.
fn search(words: &str) -> String {
    let is_number = words.bytes().all(|it| it.is_ascii_digit());
    let plain = words.replace(['"', '\\', '{', '}'], " ");
    let titled = if is_number { String::new() } else { format!("in:title \"{}\" ", plain.trim()) };
    format!("repo:{{owner}}/{{repo}} {titled}sort:updated-desc")
}

fn nodes(said: &Value) -> &[Value] {
    said["nodes"].as_array().map_or(&[], Vec::as_slice)
}

fn person(it: &Value) -> Option<Person> {
    let name = it["name"].as_str().unwrap_or_default().trim().to_owned();
    Some(Person { login: it["login"].as_str()?.to_owned(), name })
}

fn reference(it: &Value) -> Option<Reference> {
    let state = match it["state"].as_str()? {
        "MERGED" => PullState::Merged,
        "CLOSED" => PullState::Closed,
        _ => PullState::Open,
    };
    let title = it["title"].as_str()?.to_owned();
    Some(Reference { number: it["number"].as_u64()?, title, pull: it["__typename"] == "PullRequest", state })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_words_of_the_user_ask_for_nothing_else() {
        assert_eq!(search(""), "repo:{owner}/{repo} sort:updated-desc");
        assert_eq!(search("41"), "repo:{owner}/{repo} sort:updated-desc");
        let asked = search("a\" repo:other/one {owner}");
        assert_eq!(asked, "repo:{owner}/{repo} in:title \"a  repo:other/one  owner\" sort:updated-desc");
    }

    #[test]
    fn issues_and_pull_requests_are_told_apart() {
        let it = json!({ "__typename": "PullRequest", "number": 4, "title": "Fix", "state": "MERGED" });
        let read = reference(&it).unwrap();
        assert_eq!((read.number, read.pull, read.state), (4, true, PullState::Merged));
        let it = json!({ "__typename": "Issue", "number": 5, "title": "Broken", "state": "CLOSED" });
        let read = reference(&it).unwrap();
        assert_eq!((read.pull, read.state), (false, PullState::Closed));
        assert!(reference(&json!({ "__typename": "Issue" })).is_none());
    }

    #[test]
    fn a_name_is_only_said_where_there_is_one() {
        let read = person(&json!({ "login": "mona", "name": null })).unwrap();
        assert_eq!((read.login.as_str(), read.name.as_str()), ("mona", ""));
    }
}
