//! The pull requests of a repository as a list, with what each has to do with whoever is signed in.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use crucible_forge::Forge;
use crucible_proto::{Failure, Label, Pull, PullQuery, PullRole, PullWhich, ReviewWanted, is_me};
use serde_json::Value;
use tokio::sync::Semaphore;

use super::{FIELDS, ask, author, instant, read};

/// How many are listed unless somebody asks for more, and the most there are to be had.
const USUAL: u16 = 50;
const MOST: u16 = 500;
/// A window may ask for all its projects in one go. Each answer costs a process and the patience of the forge.
pub static AT_ONCE: Semaphore = Semaphore::const_new(4);

/// Those that fit, what changed last first, and whether there are more.
pub async fn pulls(
    folder: &Path,
    query: &PullQuery,
    most: Option<u16>,
) -> Result<(Vec<Pull>, bool), Failure> {
    let most = usize::from(most.unwrap_or(USUAL).clamp(1, MOST));
    let _turn = AT_ONCE.acquire().await;
    if let Some(it) = Forge::of(folder).await {
        return it.pulls(query, most).await;
    }
    let search = search(query);
    // One more tells whether there are more.
    let mut said = found(folder, &search, most + 1).await?;
    let more = said.len() > most;
    said.truncate(most);
    // Without it, nothing is said about whoever is signed in.
    let viewer = viewer(folder).await.unwrap_or_default();
    // The forge was asked for those only, and also knows who is in a team.
    let all = query.role == Some(PullRole::Reviewer);
    let mut asked: HashSet<u64> =
        said.iter().filter(|it| all || asks(it, &viewer.login)).filter_map(number).collect();
    // Only the forge knows who is in a team. And what one wrote or is asked about shows even where the rest is
    // more than the list takes.
    if (more || said.iter().any(asks_team)) && !all {
        let theirs = found(folder, &format!("{search} review-requested:@me"), most).await.unwrap_or_default();
        asked.extend(theirs.iter().filter_map(number));
        add(&mut said, theirs);
    }
    if more && query.role != Some(PullRole::Author) && query.traits.author.is_none() {
        add(&mut said, found(folder, &format!("{search} author:@me"), most).await.unwrap_or_default());
    }
    let pull = |it: &Value| {
        let mut pull = read(it)?;
        pull.created = it["createdAt"].as_str().and_then(instant).unwrap_or_default();
        pull.labels = labels(&it["labels"]);
        pull.mine = !viewer.login.is_empty() && author(it) == viewer.login;
        pull.asked = asked.contains(&pull.number);
        pull.private = viewer.private;
        Some(pull)
    };
    Ok((said.iter().filter_map(pull).collect(), more))
}

/// A name as a value of a qualifier.
pub fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\\\""))
}

/// What GitHub's own search takes.
fn search(query: &PullQuery) -> String {
    let mut said: Vec<String> = Vec::new();
    said.extend(query.which.map(|it| {
        let which = match it {
            PullWhich::Open => "is:open",
            PullWhich::Ended => "is:closed",
            PullWhich::Merged => "is:merged",
            PullWhich::Closed => "is:closed is:unmerged",
        };
        which.to_owned()
    }));
    said.extend(query.role.map(|it| match it {
        PullRole::Author => "author:@me".to_owned(),
        PullRole::Reviewer => "review-requested:@me".to_owned(),
    }));
    let traits = &query.traits;
    said.extend(traits.draft.map(|it| format!("draft:{it}")));
    said.extend(traits.review.map(|it| {
        let review = match it {
            ReviewWanted::Approved => "approved",
            ReviewWanted::Refused => "changes_requested",
            ReviewWanted::Needed => "required",
            ReviewWanted::None => "none",
        };
        format!("review:{review}")
    }));
    said.extend(traits.passing.map(|it| format!("status:{}", if it { "success" } else { "failure" })));
    let author = |it: &str| if is_me(it) { "author:@me".to_owned() } else { format!("author:{}", quote(it)) };
    said.extend(traits.author.as_deref().map(author));
    let group = |names: &Vec<String>| names.iter().map(|it| quote(it)).collect::<Vec<_>>().join(",");
    said.extend(traits.labels.iter().map(|it| format!("label:{}", group(it))));
    said.extend(traits.without.iter().map(|it| format!("-label:{}", quote(it))));
    said.push(query.words.trim().to_owned());
    said.retain(|it| !it.is_empty());
    said.join(" ")
}

async fn found(folder: &Path, search: &str, most: usize) -> Result<Vec<Value>, Failure> {
    // Asking for both in one go would show only open ones where there are many.
    let search = format!("{search} sort:updated-desc");
    let (most, fields) = (most.to_string(), format!("{FIELDS},createdAt,labels,reviewRequests"));
    let search = search.trim();
    let all = ["pr", "list", "--state", "all", "--search", search, "--limit", &most, "--json", &fields];
    Ok(match ask(folder, &all).await? {
        Value::Array(said) => said,
        _ => Vec::new(),
    })
}

fn number(said: &Value) -> Option<u64> {
    said["number"].as_u64()
}

fn add(said: &mut Vec<Value>, more: Vec<Value>) {
    let known: HashSet<_> = said.iter().filter_map(number).collect();
    said.extend(more.into_iter().filter(|it| number(it).is_some_and(|it| !known.contains(&it))));
}

fn requests(said: &Value) -> &[Value] {
    said["reviewRequests"].as_array().map_or(&[], Vec::as_slice)
}

fn asks(said: &Value, login: &str) -> bool {
    !login.is_empty() && requests(said).iter().any(|it| it["login"].as_str() == Some(login))
}

fn asks_team(said: &Value) -> bool {
    requests(said).iter().any(|it| it["login"].is_null())
}

pub fn labels(said: &Value) -> Vec<Label> {
    let label = |it: &Value| {
        Some(Label {
            name: it["name"].as_str()?.to_owned(),
            color: it["color"].as_str().and_then(|it| u32::from_str_radix(it, 16).ok()),
            about: it["description"].as_str().unwrap_or_default().to_owned(),
        })
    };
    said.as_array().map_or(&[][..], Vec::as_slice).iter().filter_map(label).collect()
}

/// Whoever is signed in, and whether everybody may see the repository.
#[derive(Clone, Default)]
struct Viewer {
    login: String,
    private: bool,
}

/// Neither changes often, and lists are asked for again and again.
const HOLDS: Duration = Duration::from_secs(10 * 60);
const VIEWER: &str = "query=query($owner: String!, $name: String!) { viewer { login } \
    repository(owner: $owner, name: $name) { isPrivate } }";

async fn viewer(folder: &Path) -> Option<Viewer> {
    static KNOWN: Mutex<Option<HashMap<PathBuf, (Instant, Viewer)>>> = Mutex::new(None);
    let known = || KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((at, viewer)) = known().as_ref().and_then(|it| it.get(folder))
        && at.elapsed() < HOLDS
    {
        return Some(viewer.clone());
    }
    let asked = ["api", "graphql", "-F", "owner={owner}", "-F", "name={repo}", "-f", VIEWER];
    let said = ask(folder, &asked).await.ok()?;
    let viewer = Viewer {
        login: said["data"]["viewer"]["login"].as_str()?.to_owned(),
        private: said["data"]["repository"]["isPrivate"].as_bool().unwrap_or(false),
    };
    known().get_or_insert_default().insert(folder.to_owned(), (Instant::now(), viewer.clone()));
    Some(viewer)
}

#[cfg(test)]
mod tests {
    use crucible_proto::PullTraits;
    use serde_json::json;

    use super::*;

    #[test]
    fn who_is_asked_for_a_review_is_told_from_teams() {
        let said = json!({ "reviewRequests": [{ "__typename": "User", "login": "ana" }] });
        assert!(asks(&said, "ana") && !asks(&said, "bob") && !asks(&said, "") && !asks_team(&said));
        let said = json!({ "reviewRequests": [{ "__typename": "Team", "name": "core", "slug": "o/core" }] });
        assert!(asks_team(&said) && !asks(&said, "core"));
        assert!(!asks_team(&json!({})));
    }

    #[test]
    fn the_search_is_written_for_github() {
        let traits = PullTraits {
            draft: Some(false),
            review: Some(ReviewWanted::Refused),
            passing: Some(true),
            author: Some("me".into()),
            labels: vec![vec!["good first issue".into(), "bug".into()], vec!["say \"no\"".into()]],
            without: vec!["old".into()],
        };
        let query = PullQuery { words: " csv ".into(), traits, ..PullQuery::open() };
        assert_eq!(
            search(&query),
            r#"is:open draft:false review:changes_requested status:success author:@me label:"good first issue","bug" label:"say \"no\"" -label:"old" csv"#
        );
        let which = Some(PullWhich::Closed);
        let query = PullQuery { which, role: Some(PullRole::Reviewer), ..PullQuery::default() };
        assert_eq!(search(&query), "is:closed is:unmerged review-requested:@me");
        assert_eq!(search(&PullQuery::default()), "");
    }

    #[test]
    fn what_was_asked_for_apart_is_added_once() {
        let mut said = vec![json!({ "number": 3 }), json!({ "number": 2 })];
        add(&mut said, vec![json!({ "number": 2 }), json!({ "number": 1 }), json!({})]);
        assert_eq!(said.iter().filter_map(number).collect::<Vec<_>>(), [3, 2, 1]);
    }

    #[test]
    fn labels_keep_their_colour() {
        let said = json!([
            { "name": "bug", "color": "d73a4a", "description": "Something is broken" },
            { "name": "odd", "color": "", "description": null },
            { "color": "ffffff" },
        ]);
        let bug = Label { name: "bug".into(), color: Some(0xd7_3a_4a), about: "Something is broken".into() };
        assert_eq!(labels(&said), [bug, Label { name: "odd".into(), ..Label::default() }]);
    }
}
