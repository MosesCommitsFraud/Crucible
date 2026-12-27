//! The pull requests of a repository as a list, with what each has to do with whoever is signed in.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

use crucible_forge::Forge;
use crucible_proto::{
    Checks, Failure, Label, Pull, PullQuery, PullRole, PullWhich, Reason, ReviewWanted, is_me,
};
use serde_json::Value;
use tokio::sync::Semaphore;

use super::{ask, author, instant, read};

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
    let held = PLACES.lock().unwrap_or_else(PoisonError::into_inner).get(folder).cloned();
    let mut place = match held {
        Some(it) => it,
        None => Place::ask(folder).await?,
    };
    let mut page = page(folder, &place, query, most, None).await?;
    let named = |page: &Value| page["repository"]["nameWithOwner"].as_str().map(str::to_owned);
    // It was renamed, or the folder has another server by now.
    if named(&page).is_some_and(|it| it != place.name) {
        place = Place::ask(folder).await?;
        page = self::page(folder, &place, query, most, None).await?;
    }
    let mut said = nodes(&page["all"]);
    // One more tells whether there are more.
    while said.len() <= most
        && let Some(after) = next(&page["all"])
    {
        let further = self::page(folder, &place, query, most + 1 - said.len(), Some(&after)).await?;
        said.extend(nodes(&further["all"]));
        page["all"] = further["all"].clone();
    }
    let more = said.len() > most;
    said.truncate(most);
    // Only the forge knows who is in a team. And what one wrote or is asked about shows even where the rest is more
    // than the list takes.
    let (theirs, own) = (nodes(&page["asked"]), nodes(&page["own"]));
    let all = query.role == Some(PullRole::Reviewer);
    let asked: HashSet<u64> = theirs.iter().filter_map(number).collect();
    add(&mut said, theirs);
    add(&mut said, own);
    let viewer = page["viewer"]["login"].as_str().unwrap_or_default();
    let private = page["repository"]["isPrivate"].as_bool().unwrap_or(false);
    let pull = |it: &Value| {
        let mut pull = read(it)?;
        pull.checks = counted(&it["statusCheckRollup"]["contexts"]);
        pull.created = it["createdAt"].as_str().and_then(instant).unwrap_or_default();
        pull.labels = labels(&it["labels"]["nodes"]);
        pull.mine = !viewer.is_empty() && author(it) == viewer;
        pull.asked = all || asked.contains(&pull.number);
        pull.private = private;
        (pull.began, pull.landed) = (began(it), landed(it));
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

/// What the list shows of each.
const FIELDS: &str = "number title url state isDraft mergedAt closedAt createdAt \
    updatedAt baseRefName headRefOid headRefName mergeable additions deletions reviewDecision author { login } \
    labels(first: 50) { nodes { name color description } }";
/// Its checks are only counted, as there may be dozens of each.
const CHECKS: &str = "statusCheckRollup { contexts(first: 1) { checkRunCountsByState { state count } \
    statusContextCountsByState { state count } } }";
/// Where a branch began, and what became of it. The checks are left out then, as both together take too long.
const LINES: &str =
    "mergeCommit { oid } commits(first: 1) { nodes { commit { parents(first: 1) { nodes { oid } } } } }";
/// The forge gives no more in one go.
const PAGE: usize = 100;

/// All that the list needs in one question, or what comes after it.
async fn page(
    folder: &Path,
    place: &Place,
    query: &PullQuery,
    most: usize,
    after: Option<&str>,
) -> Result<Value, Failure> {
    let search = format!("repo:{} is:pr {}", place.name, search(query));
    let first = format!("first={}", if after.is_some() { most } else { most + 1 }.min(PAGE));
    let part = |name: &str, variable: &str, after: &str| {
        format!(
            "{name}: search(type: ISSUE, query: ${variable}, first: $first{after}) {{ nodes {{ ...It }} \
             pageInfo {{ hasNextPage endCursor }} }} "
        )
    };
    let mut given = String::from("$owner: String!, $name: String!, $first: Int!, $all: String!");
    let mut asked = part("all", "all", if after.is_some() { ", after: $after" } else { "" });
    let mut texts = vec![format!("all={search} sort:updated-desc")];
    if let Some(after) = after {
        given.push_str(", $after: String!");
        texts.push(format!("after={after}"));
    } else if !query.began {
        let mut also = |name: &str, whose: &str| {
            given.push_str(&format!(", ${name}: String!"));
            asked.push_str(&part(name, name, ""));
            texts.push(format!("{name}={search} {whose} sort:updated-desc"));
        };
        if query.role != Some(PullRole::Reviewer) {
            also("asked", "review-requested:@me");
        }
        if query.role != Some(PullRole::Author) && query.traits.author.is_none() {
            also("own", "author:@me");
        }
    }
    let more = if query.began { LINES } else { CHECKS };
    let query =
        format!("query=query({given}) {{ {ABOUT} {asked}}} fragment It on PullRequest {{ {FIELDS} {more} }}");
    let mut arguments = place.arguments();
    arguments.extend(["-F", &first]);
    // Raw, since `gh` puts names of its own into what looks like a place for them.
    arguments.extend(texts.iter().flat_map(|it| ["-f", it]));
    arguments.extend(["-f", &query]);
    let mut said = ask(folder, &arguments).await?;
    Ok(said["data"].take())
}

/// The commit before the first one of the branch.
fn began(said: &Value) -> Option<String> {
    let first = &said["commits"]["nodes"][0]["commit"];
    first["parents"]["nodes"][0]["oid"].as_str().map(str::to_owned)
}

fn landed(said: &Value) -> Option<String> {
    said["mergeCommit"]["oid"].as_str().map(str::to_owned)
}

fn nodes(found: &Value) -> Vec<Value> {
    found["nodes"].as_array().cloned().unwrap_or_default()
}

fn next(found: &Value) -> Option<String> {
    let page = &found["pageInfo"];
    page["endCursor"].as_str().filter(|_| page["hasNextPage"] == true).map(str::to_owned)
}

/// How the checks of a commit stand, which the forge has counted.
fn counted(contexts: &Value) -> Checks {
    let mut checks = Checks::default();
    for of in ["checkRunCountsByState", "statusContextCountsByState"] {
        for it in contexts[of].as_array().map_or(&[][..], Vec::as_slice) {
            let count = it["count"].as_u64().and_then(|it| u32::try_from(it).ok()).unwrap_or_default();
            match it["state"].as_str().unwrap_or_default() {
                "SUCCESS" | "NEUTRAL" | "SKIPPED" => checks.passed += count,
                "PENDING" | "EXPECTED" | "QUEUED" | "IN_PROGRESS" | "WAITING" => checks.pending += count,
                _ => checks.failed += count,
            }
        }
    }
    checks
}

fn number(said: &Value) -> Option<u64> {
    said["number"].as_u64()
}

fn add(said: &mut Vec<Value>, more: Vec<Value>) {
    let known: HashSet<_> = said.iter().filter_map(number).collect();
    said.extend(more.into_iter().filter(|it| number(it).is_some_and(|it| !known.contains(&it))));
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

const ABOUT: &str = "viewer { login } repository(owner: $owner, name: $name) { nameWithOwner isPrivate }";

/// A repository as the forge calls it. Each list says whether that still holds.
#[derive(Clone)]
struct Place {
    name: String,
    /// `gh` asks its usual server otherwise.
    host: Option<String>,
}

static PLACES: LazyLock<Mutex<HashMap<PathBuf, Place>>> = LazyLock::new(Mutex::default);

impl Place {
    async fn ask(folder: &Path) -> Result<Self, Failure> {
        let address = crucible_git::origin(folder).await.ok().flatten();
        let host = address.and_then(|it| own_server(crucible_forge::Remote::read(&it)?.name()));
        let mut place = Self { name: String::new(), host };
        let query = format!("query=query($owner: String!, $name: String!) {{ {ABOUT} }}");
        let mut arguments = place.arguments();
        arguments.extend(["-f", &query]);
        let said = ask(folder, &arguments).await?;
        let name = said["data"]["repository"]["nameWithOwner"].as_str();
        place.name = name.ok_or_else(|| Failure::from(Reason::Unknown))?.to_owned();
        let mut places = PLACES.lock().unwrap_or_else(PoisonError::into_inner);
        places.insert(folder.to_owned(), place.clone());
        Ok(place)
    }

    fn arguments(&self) -> Vec<&str> {
        let mut all = vec!["api", "graphql"];
        all.extend(self.host.iter().flat_map(|it| ["--hostname", it]));
        all.extend(["-F", "owner={owner}", "-F", "name={repo}"]);
        all
    }
}

/// The server of a company. Names without a dot, and such as `github.com-work`, stand for another one in the settings
/// of SSH.
fn own_server(host: &str) -> Option<String> {
    let usual = host.starts_with("github.com") || host == "ssh.github.com" || !host.contains('.');
    (!usual).then(|| host.to_owned())
}

#[cfg(test)]
mod tests {
    use crucible_proto::PullTraits;
    use serde_json::json;

    use super::*;

    #[tokio::test]
    #[ignore = "needs an installed and signed in gh, and asks GitHub"]
    async fn the_installed_gh_lists_the_pull_requests_of_this_repository() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        for (most, name) in [(50, "first"), (50, "again"), (120, "in two pages")] {
            let began = std::time::Instant::now();
            let (found, more) = pulls(here, &PullQuery::ended(), Some(most)).await.unwrap();
            println!("{name}: {} in {} ms", found.len(), began.elapsed().as_millis());
            assert!(more && found.len() >= usize::from(most));
            assert!(found.iter().any(|it| it.checks.passed > 0) && found.iter().all(|it| it.created > 0));
            let numbers: HashSet<_> = found.iter().map(|it| it.number).collect();
            assert_eq!(numbers.len(), found.len());
        }
    }

    #[test]
    fn checks_are_counted_by_how_they_stand() {
        let some = |state: &str, count: u32| json!({ "state": state, "count": count });
        let said = json!({
            "checkRunCountsByState": [
                some("SUCCESS", 40), some("SKIPPED", 2), some("FAILURE", 1), some("TIMED_OUT", 1), some("QUEUED", 3),
                some("WAITING", 1), some("CANCELLED", 0),
            ],
            "statusContextCountsByState": [some("SUCCESS", 1), some("EXPECTED", 1), some("ERROR", 1)],
        });
        assert_eq!(counted(&said), Checks { passed: 43, failed: 3, pending: 5 });
        assert_eq!(counted(&Value::Null), Checks::default());
    }

    #[test]
    fn only_the_server_of_a_company_is_named() {
        for usual in ["github.com", "ssh.github.com", "github.com-work", "work"] {
            assert_eq!(own_server(usual), None);
        }
        assert_eq!(own_server("git.example.org").as_deref(), Some("git.example.org"));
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
    fn a_branch_began_before_its_first_commit() {
        let first = json!({ "commit": { "parents": { "nodes": [{ "oid": "a1" }] } } });
        let said = json!({ "mergeCommit": { "oid": "b2" }, "commits": { "nodes": [first] } });
        assert_eq!((began(&said), landed(&said)), (Some("a1".into()), Some("b2".into())));
        // It is not merged, and its branch has nothing before it.
        let said = json!({ "mergeCommit": null, "commits": { "nodes": [] } });
        assert_eq!((began(&said), landed(&said)), (None, None));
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
