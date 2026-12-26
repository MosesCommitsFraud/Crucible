//! What the forge knows about a branch, asked through its own program: GitHub through `gh` here, the others in
//! `crucible_forge`.
//!
//! `gh` brings its own sign-in, so Crucible keeps no token. Without the program, without a sign-in or without a pull
//! request the answer is the same: there is none to show.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use crucible_forge::{Forge, Made};
use crucible_proto::{
    Changes, Check, CheckEnd, CheckState, Checks, Discussing, Discussion, Dropped, Failure, FailureKind,
    GithubYear, Guard, LineRemark, MergeAct, MergeBox, MergeState, Merging, Pull, PullDetail, PullEdit,
    PullFacet, PullOptions, PullState, Reason, Remark, Reviewed, Time, Verdict,
};
use serde_json::Value;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::storage::refused;

mod about;
mod acts;
mod artifacts;
mod list;
mod logs;
mod runs;
mod seen;
mod suggest;
mod take;

pub(crate) use about::remark;
pub use acts::act_on_pull;
pub use artifacts::artifacts;
pub use list::pulls;
pub(crate) use list::{AT_ONCE, labels, quote};
pub use logs::{Reader, log};
pub use take::take;

/// It asks a server, which may be slow, but not this slow.
const PATIENCE: Duration = Duration::from_secs(20);
const FIELDS: &str = "number,title,url,state,isDraft,statusCheckRollup,mergedAt,closedAt,\
                      baseRefName,headRefOid,mergeable,headRefName,author,updatedAt,additions,deletions,reviewDecision";
/// Nobody reads more than this of one text here, and it is sent to a window.
const LONGEST: usize = 60_000;

/// What is known about the pull request of a branch.
pub enum Seen {
    Pull(Box<Pull>),
    /// The forge says there is none, so one can be opened.
    Missing,
    /// Without the program, without a sign-in, or with a server that is not this forge's.
    Unknown,
}

/// The pull request of the branch checked out in `folder`.
pub async fn pull(folder: &Path) -> Seen {
    pull_with_checks(folder).await.0
}

/// The same with each of its checks, where they come with it. On GitHub they do.
pub async fn pull_with_checks(folder: &Path) -> (Seen, Option<Vec<Check>>) {
    match on_server(folder).await {
        Some(seen) => (seen, None),
        None => on_github(folder).await,
    }
}

/// Unless it is on GitHub.
async fn on_server(folder: &Path) -> Option<Seen> {
    let it = Forge::of(folder).await?;
    let Ok(Some(branch)) = crucible_git::branch(folder).await else { return Some(Seen::Unknown) };
    Some(match it.pull(&branch).await {
        Ok(Some(pull)) => Seen::Pull(Box::new(pull)),
        Ok(None) => Seen::Missing,
        Err(_) => Seen::Unknown,
    })
}

async fn on_github(folder: &Path) -> (Seen, Option<Vec<Check>>) {
    let Ok(output) = gh(folder, &["pr", "view", "--json", FIELDS], "").await else {
        return (Seen::Unknown, None);
    };
    if !output.status.success() {
        return (missing(&String::from_utf8_lossy(&output.stderr)), None);
    }
    let said: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
    match read(&said) {
        Some(it) => (Seen::Pull(Box::new(it)), Some(each_check(&said))),
        None => (Seen::Unknown, None),
    }
}

/// The program speaks English whatever the system speaks.
fn missing(said: &str) -> Seen {
    if said.contains("no pull requests found for branch") { Seen::Missing } else { Seen::Unknown }
}

/// How a pull request can be merged, on GitHub.
pub async fn merge_state(folder: &Path, number: u64) -> Option<MergeBox> {
    merge_box(&graph(folder, number, MERGE).await.ok()?)
}

async fn graph(folder: &Path, number: u64, query: &str) -> Result<Value, Failure> {
    let which = format!("number={number}");
    let asked = ["api", "graphql", "-F", "owner={owner}", "-F", "name={repo}", "-F", &which, "-f", query];
    ask(folder, &asked).await
}

/// How a pull request stands, and its text. On GitHub that is one question, and what `detail` asks beyond it stays empty.
pub async fn brief(folder: &Path, number: u64) -> Result<PullDetail, Failure> {
    match Forge::of(folder).await {
        Some(it) => it.pull_detail(number).await,
        None => Ok(read_detail(&view(folder, number).await?)),
    }
}

async fn view(folder: &Path, number: u64) -> Result<Value, Failure> {
    let fields =
        format!("{FIELDS},body,comments,reviews,reviewRequests,assignees,labels,milestone,createdAt");
    ask(folder, &["pr", "view", &number.to_string(), "--json", &fields]).await
}

pub async fn detail(folder: &Path, number: u64) -> Result<PullDetail, Failure> {
    Ok(detail_if_whole(folder, number).await?.0)
}

/// Says also whether all came that an agent is told about. What is missing is left out without a word.
pub async fn detail_if_whole(folder: &Path, number: u64) -> Result<(PullDetail, bool), Failure> {
    if let Some(it) = Forge::of(folder).await {
        return Ok((it.pull_detail(number).await?, false));
    }
    // Remarks on lines come from elsewhere, as does what the user may do. Without them the rest still says something.
    let rest = async {
        let all = tokio::join!(
            graph(folder, number, DISCUSSIONS),
            graph(folder, number, MERGE),
            graph(folder, number, about::QUERY),
            behind(folder, number),
            seen::seen(folder, number)
        );
        Ok(all)
    };
    // All at the same time, as somebody waits for it. If there is no such pull request the rest is given up.
    let (said, (talks, merge, about, behind, seen)) = tokio::try_join!(view(folder, number), rest)?;
    let mut detail = read_detail(&said);
    detail.viewed = seen;
    let mut whole = talks.is_ok() && about.is_ok();
    if let Ok(said) = talks {
        detail.discussions = discussions(&said);
        let lines = detail.discussions.iter().flat_map(|it| it.remarks.iter().cloned());
        detail.remarks.extend(lines);
    } else {
        let path = format!("repos/{{owner}}/{{repo}}/pulls/{number}/comments?per_page=100");
        if let Ok(said) = ask(folder, &["api", &path]).await {
            detail.remarks.extend(on_lines(&said));
        }
    }
    detail.remarks.sort_by_key(|it| it.at);
    detail.merge = merge.ok().and_then(|it| merge_box(&it)).map(Box::new);
    whole &= detail.merge.is_some();
    if let Ok(said) = about {
        about::add(&mut detail, &said);
    }
    if let Some(merge) = &mut detail.merge {
        merge.behind = behind;
    }
    let open = detail.pull.as_ref().is_some_and(|it| matches!(it.state, PullState::Open | PullState::Draft));
    // Runs only wait for the changes of others.
    if open && detail.can.rerun && detail.merge.as_ref().is_some_and(|it| it.foreign) {
        detail.can.allow_runs = runs::wait(folder, number).await;
    }
    Ok((detail, whole))
}

/// How many commits of the base its branch lacks. It is asked by itself, as GitHub refuses the whole question where
/// the commits of an old one are gone.
async fn behind(folder: &Path, number: u64) -> Option<u64> {
    const QUERY: &str = "query=query($owner: String!, $name: String!, $number: Int!, $head: String!) { \
        repository(owner: $owner, name: $name) { pullRequest(number: $number) { state \
        baseRef { compare(headRef: $head) { behindBy } } } } }";
    let (which, head) = (format!("number={number}"), format!("head=refs/pull/{number}/head"));
    let asked = [
        "api",
        "graphql",
        "-F",
        "owner={owner}",
        "-F",
        "name={repo}",
        "-F",
        &which,
        "-f",
        &head,
        "-f",
        QUERY,
    ];
    let said = ask(folder, &asked).await.ok()?;
    let pull = &said["data"]["repository"]["pullRequest"];
    pull["baseRef"]["compare"]["behindBy"].as_u64().filter(|_| pull["state"] == "OPEN")
}

/// How a pull request can be merged, and what the repository allows.
const MERGE: &str = "query=query($owner: String!, $name: String!, $number: Int!) { \
    repository(owner: $owner, name: $name) { squashMergeAllowed mergeCommitAllowed rebaseMergeAllowed \
    deleteBranchOnMerge viewerDefaultMergeMethod pullRequest(number: $number) { mergeStateStatus \
    isCrossRepository isInMergeQueue autoMergeRequest { mergeMethod } viewerCanUpdateBranch \
    viewerCanEnableAutoMerge timelineItems(last: 1, itemTypes: [REMOVED_FROM_MERGE_QUEUE_EVENT]) { nodes { \
    ... on RemovedFromMergeQueueEvent { id createdAt reason } } } } } }";

fn dropped(said: &Value) -> Option<Dropped> {
    Some(Dropped {
        id: said["id"].as_str()?.to_owned(),
        at: said["createdAt"].as_str().and_then(instant)?,
        why: said["reason"].as_str().unwrap_or_default().to_owned(),
    })
}

fn merge_box(said: &Value) -> Option<MergeBox> {
    let repository = &said["data"]["repository"];
    let pull = &repository["pullRequest"];
    let state = match pull["mergeStateStatus"].as_str()? {
        "CLEAN" | "HAS_HOOKS" => MergeState::Clean,
        "UNSTABLE" => MergeState::Unstable,
        "BLOCKED" => MergeState::Blocked,
        "BEHIND" => MergeState::Behind,
        "DIRTY" => MergeState::Conflicts,
        "DRAFT" => MergeState::Draft,
        _ => MergeState::Unknown,
    };
    let way = |said: &Value| match said.as_str() {
        Some("SQUASH") => Some(Merging::Squash),
        Some("MERGE") => Some(Merging::Merge),
        Some("REBASE") => Some(Merging::Rebase),
        _ => None,
    };
    let allowed = [
        (Merging::Squash, "squashMergeAllowed"),
        (Merging::Merge, "mergeCommitAllowed"),
        (Merging::Rebase, "rebaseMergeAllowed"),
    ];
    let mut ways: Vec<_> = allowed
        .into_iter()
        .filter(|(_, it)| repository[*it].as_bool() == Some(true))
        .map(|it| it.0)
        .collect();
    if let Some(usual) = way(&repository["viewerDefaultMergeMethod"]) {
        ways.sort_by_key(|it| *it != usual);
    }
    let yes = |said: &Value| said.as_bool() == Some(true);
    Some(MergeBox {
        state,
        ways,
        auto: way(&pull["autoMergeRequest"]["mergeMethod"]),
        can_auto: yes(&pull["viewerCanEnableAutoMerge"]),
        can_update: yes(&pull["viewerCanUpdateBranch"]),
        behind: None,
        can_rebase: yes(&pull["viewerCanUpdateBranch"]),
        queued: yes(&pull["isInMergeQueue"]),
        dropped: dropped(&pull["timelineItems"]["nodes"][0]),
        deletes_branch: yes(&repository["deleteBranchOnMerge"]),
        foreign: yes(&pull["isCrossRepository"]),
    })
}

/// Merges a pull request of the repository, only while `head` is its last commit, or lets it be merged by itself,
/// or brings its branch up to date. A branch that other pull requests go into is not deleted, since they would be
/// closed with it.
pub async fn merge_on_page(
    folder: &Path,
    number: u64,
    head: &str,
    what: MergeAct,
    strip: bool,
) -> Result<(), Failure> {
    if let Some(it) = Forge::of(folder).await {
        return it.merge(number, head, what, strip).await;
    }
    let failed = |error: anyhow::Error| Failure::new(FailureKind::Internal, format!("{error:#}"));
    let name = number.to_string();
    let way = match what {
        MergeAct::StopAuto => return act_on(folder, &["pr", "merge", &name, "--disable-auto"]).await,
        MergeAct::Update => return act_on(folder, &["pr", "update-branch", &name]).await,
        MergeAct::UpdateByRebase => {
            return act_on(folder, &["pr", "update-branch", &name, "--rebase"]).await;
        }
        MergeAct::Merge { how, .. } | MergeAct::Auto(how) => how,
    };
    if head.is_empty() {
        return Err(Reason::Unknown.into());
    }
    let said = ask(folder, &["pr", "view", &name, "--json", FIELDS]).await?;
    let pull = read(&said).ok_or_else(|| Failure::from(Reason::Unknown))?;
    let body = if strip { stripped(folder, number, way).await? } else { None };
    let mut arguments = merging(&pull, head, way, body);
    if matches!(what, MergeAct::Auto(_)) {
        arguments.push("--auto".into());
    }
    act(folder, &arguments.iter().map(String::as_str).collect::<Vec<_>>(), "").await.map_err(failed)?;
    if let MergeAct::Merge { delete: true, .. } = what
        && !pull.branch.is_empty()
        // It is merged. A branch that stays is no reason to say otherwise.
        && let Err(error) = delete_branch(folder, number, &pull.branch).await
    {
        log::warn!("the branch of #{number} stays: {}", error.message);
    }
    Ok(())
}

/// Where the branch of a pull request is, `None` for this repository. A fork may have one that is called like one here.
fn fork(said: &Value) -> Result<Option<String>, Failure> {
    if said["isCrossRepository"].as_bool().ok_or(Reason::Unknown)? {
        let (owner, name) = (&said["headRepositoryOwner"]["login"], &said["headRepository"]["name"]);
        let known = |it: &Value| it.as_str().filter(|it| !it.is_empty()).map(str::to_owned);
        let (owner, name) = known(owner).zip(known(name)).ok_or(Reason::Unknown)?;
        return Ok(Some(format!("{owner}/{name}")));
    }
    Ok(None)
}

/// Deletes the branch of a pull request, unless others that are open go into it.
async fn delete_branch(folder: &Path, number: u64, branch: &str) -> Result<(), Failure> {
    let whose = "isCrossRepository,headRepository,headRepositoryOwner";
    let fork = fork(&ask(folder, &["pr", "view", &number.to_string(), "--json", whose]).await?)?;
    let onto = match &fork {
        Some(fork) => {
            let path = format!("repos/{fork}/pulls?state=open&base={}", in_path(branch));
            ask(folder, &["api", &path]).await?
        }
        None => ask(folder, &["pr", "list", "--base", branch, "--state", "open", "--json", "number"]).await?,
    };
    if onto.as_array().is_none_or(|it| !it.is_empty()) {
        return Err(Failure::new(FailureKind::Invalid, format!("other pull requests go into {branch}")));
    }
    let at = fork.as_deref().unwrap_or("{owner}/{repo}");
    let path = format!("repos/{at}/git/refs/heads/{}", in_path(branch));
    act_on(folder, &["api", "-X", "DELETE", &path]).await
}

async fn act_on(folder: &Path, arguments: &[&str]) -> Result<(), Failure> {
    act(folder, arguments, "")
        .await
        .map_err(|error| Failure::new(FailureKind::Internal, format!("{error:#}")))
}

/// A branch's name as a part of an address. Its slashes stay, since the address of a branch has them too.
fn in_path(name: &str) -> String {
    name.bytes()
        .map(|it| match it {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                (it as char).to_string()
            }
            _ => format!("%{it:02X}"),
        })
        .collect()
}

/// The discussions on lines of a pull request, with all that is said in them.
const DISCUSSIONS: &str = "query=query($owner: String!, $name: String!, $number: Int!) { \
    repository(owner: $owner, name: $name) { pullRequest(number: $number) { \
    reviewThreads(first: 100) { nodes { id isResolved isOutdated path line originalLine diffSide \
    comments(first: 100) { nodes { author { __typename login } body createdAt publishedAt id url viewerCanUpdate viewerCanReact \
    reactionGroups { content viewerHasReacted reactors { totalCount } } } } } } } } }";

fn discussions(said: &Value) -> Vec<Discussion> {
    let threads = &said["data"]["repository"]["pullRequest"]["reviewThreads"]["nodes"];
    let discussion = |it: &Value| {
        let path = it["path"].as_str()?.to_owned();
        let line = ["line", "originalLine"].into_iter().find_map(|name| it[name].as_u64())?;
        let line = u32::try_from(line).ok()?;
        let comments = it["comments"]["nodes"].as_array().map_or(&[][..], Vec::as_slice);
        let remarks = comments
            .iter()
            .map(|said| Remark {
                author: said["author"]["login"].as_str().unwrap_or_default().to_owned(),
                // One of a review was made long before anybody else could see it.
                at: ["publishedAt", "createdAt"]
                    .into_iter()
                    .find_map(|it| said[it].as_str().and_then(instant))
                    .unwrap_or_default(),
                body: said["body"].as_str().unwrap_or_default().chars().take(LONGEST).collect(),
                on: Some((path.clone(), line)),
                ..about::remark(said)
            })
            .filter(|it| !it.body.trim().is_empty())
            .collect::<Vec<_>>();
        if remarks.is_empty() {
            return None;
        }
        Some(Discussion {
            id: it["id"].as_str()?.to_owned(),
            path,
            line,
            removed: it["diffSide"] == "LEFT",
            settled: it["isResolved"].as_bool().unwrap_or(false),
            outdated: it["isOutdated"].as_bool().unwrap_or(false),
            remarks,
        })
    };
    let mut all: Vec<_> =
        threads.as_array().map_or(&[][..], Vec::as_slice).iter().filter_map(discussion).collect();
    all.sort_by(|a, b| (&a.path, a.line).cmp(&(&b.path, b.line)));
    all
}

/// Who may be asked or assigned, and the labels and open milestones of the repository. What cannot be asked stays
/// empty, since the rest still helps.
pub async fn options(folder: &Path) -> Result<PullOptions, Failure> {
    if let Some(it) = Forge::of(folder).await {
        return it.options().await;
    }
    let list = |said: &Value, field: &str| -> Vec<String> {
        let all = said.as_array().map_or(&[][..], Vec::as_slice).iter();
        all.filter_map(|it| it[field].as_str()).map(str::to_owned).collect()
    };
    let people = ask(folder, &["api", "repos/{owner}/{repo}/assignees?per_page=100"]).await?;
    let labels = ask(folder, &["label", "list", "--limit", "200", "--json", "name,color,description"]).await;
    let labels = labels.unwrap_or_default();
    let milestones = ask(folder, &["api", "repos/{owner}/{repo}/milestones?state=open&per_page=100"]).await;
    Ok(PullOptions {
        people: list(&people, "login"),
        labels: list(&labels, "name"),
        milestones: milestones.map(|it| list(&it, "title")).unwrap_or_default(),
        tags: list::labels(&labels),
    })
}

/// What the user may mean who writes `words`.
pub async fn suggest(
    folder: &Path,
    what: crucible_proto::Suggest,
    words: &str,
) -> Result<crucible_proto::Suggested, Failure> {
    match Forge::of(folder).await {
        Some(it) => it.suggest(what, words).await,
        None => suggest::suggest(folder, what, words).await,
    }
}

/// Gives the pull request a reviewer, an assignee, a label or a milestone, or takes it away.
pub async fn edit(folder: &Path, number: u64, change: &PullEdit) -> Result<(), Failure> {
    if let Some(it) = Forge::of(folder).await {
        return it.edit(number, change).await;
    }
    act(folder, &["pr", "edit", &number.to_string(), &edit_flag(change)?], "")
        .await
        .map_err(|error| Failure::new(FailureKind::Internal, format!("{error:#}")))
}

/// The flag of `gh pr edit` for it, with the name joined to it so that no name is taken as an option.
pub(crate) fn edit_flag(change: &PullEdit) -> Result<String, Failure> {
    let name = change.name.trim();
    let free = change.facet == PullFacet::Milestone && !change.on;
    // `gh` takes a comma between two names.
    if !free && (name.is_empty() || name.contains(['\n', '\r', ','])) {
        return Err(Reason::Unknown.into());
    }
    let (add, remove) = match change.facet {
        PullFacet::Reviewers => ("--add-reviewer", "--remove-reviewer"),
        PullFacet::Assignees => ("--add-assignee", "--remove-assignee"),
        PullFacet::Labels => ("--add-label", "--remove-label"),
        PullFacet::Milestone => ("--milestone", "--remove-milestone"),
    };
    Ok(match (change.on, free) {
        (_, true) => remove.to_owned(),
        (true, false) => format!("{add}={name}"),
        (false, false) => format!("{remove}={name}"),
    })
}

/// Answers a discussion on lines, or settles or reopens it.
pub async fn discuss(folder: &Path, discussion: &str, act: &Discussing) -> Result<(), Failure> {
    if let Some(it) = Forge::of(folder).await {
        return it.discuss(discussion, act).await;
    }
    let id = format!("id={discussion}");
    // Raw, so that `gh` reads no file for a text that starts with `@`.
    let mut asked = vec!["api", "graphql", "-f", &id];
    let body;
    let query = match act {
        Discussing::Answer(text) => {
            body = format!("body={text}");
            asked.extend(["-f", &body]);
            "query=mutation($id: ID!, $body: String!) { \
                addPullRequestReviewThreadReply(input: {pullRequestReviewThreadId: $id, body: $body}) { comment { id } } }"
        }
        Discussing::Settle => {
            "query=mutation($id: ID!) { resolveReviewThread(input: {threadId: $id}) { thread { id } } }"
        }
        Discussing::Reopen => {
            "query=mutation($id: ID!) { unresolveReviewThread(input: {threadId: $id}) { thread { id } } }"
        }
    };
    asked.extend(["-f", query]);
    let said = ask(folder, &asked).await?;
    // GraphQL says what went wrong in what it answers.
    match said["errors"].as_array().and_then(|it| it.first()) {
        Some(error) => Err(refusal(error["message"].as_str().unwrap_or("GitHub refused it"))),
        None => Ok(()),
    }
}

/// Remarks on lines of the changes, as the API of GitHub lists them.
fn on_lines(said: &Value) -> Vec<Remark> {
    let list = said.as_array().map_or(&[][..], Vec::as_slice);
    let remark = |it: &Value| {
        let line = ["line", "original_line"].into_iter().find_map(|name| it[name].as_u64())?;
        Some(Remark {
            author: it["user"]["login"].as_str().unwrap_or_default().to_owned(),
            at: it["created_at"].as_str().and_then(instant).unwrap_or_default(),
            body: it["body"].as_str().unwrap_or_default().chars().take(LONGEST).collect(),
            on: Some((it["path"].as_str()?.to_owned(), u32::try_from(line).ok()?)),
            ..Remark::default()
        })
    };
    list.iter().filter_map(remark).filter(|it| !it.body.trim().is_empty()).collect()
}

/// How long what the forge said about guarding a branch holds. It is asked whenever the window looks at what
/// is to be committed, which is often.
const GUARD_HOLDS: Duration = Duration::from_secs(10 * 60);

type Guards = HashMap<(PathBuf, String), (Instant, Option<Guard>)>;

/// Whether the forge guards the branch, and how. A branch it does not have, a forge it cannot ask or one that does
/// not say: `None`.
pub async fn guard(folder: &Path, branch: &str) -> Option<Guard> {
    static KNOWN: OnceLock<Mutex<Guards>> = OnceLock::new();
    let known = KNOWN.get_or_init(Mutex::default);
    let place = (folder.to_path_buf(), branch.to_owned());
    let held = known.lock().unwrap_or_else(PoisonError::into_inner).get(&place).copied();
    if let Some((_, guard)) = held.filter(|it| it.0.elapsed() < GUARD_HOLDS) {
        return guard;
    }
    let guard = ask_guard(folder, branch).await;
    known.lock().unwrap_or_else(PoisonError::into_inner).insert(place, (Instant::now(), guard));
    guard
}

async fn ask_guard(folder: &Path, branch: &str) -> Option<Guard> {
    if let Some(it) = Forge::of(folder).await {
        return it.guard(branch).await;
    }
    if branch.is_empty() || branch.starts_with('-') || branch.contains(['?', '#', ' ']) {
        return None;
    }
    let said = ask(folder, &["api", &format!("repos/{{owner}}/{{repo}}/branches/{branch}")]).await.ok()?;
    // Rules of the repository are read by anybody who may push, the protection itself only by its admins.
    let rules = ask(folder, &["api", &format!("repos/{{owner}}/{{repo}}/rules/branches/{branch}")]).await;
    guarded(&said, rules.as_ref().ok())
}

fn guarded(branch: &Value, rules: Option<&Value>) -> Option<Guard> {
    let rules = rules.and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let pulls_only = rules.iter().any(|it| it["type"] == "pull_request")
        || branch["protection"]["required_pull_request_reviews"].is_object();
    let protected = branch["protected"].as_bool().unwrap_or(false);
    (protected || pulls_only).then_some(Guard { pulls_only })
}

pub(crate) async fn ask(folder: &Path, arguments: &[&str]) -> Result<Value, Failure> {
    let said = told(folder, arguments).await?;
    serde_json::from_slice(&said).map_err(|error| Failure::new(FailureKind::Internal, format!("gh: {error}")))
}

async fn told(folder: &Path, arguments: &[&str]) -> Result<Vec<u8>, Failure> {
    let failed = |said: String| Failure::new(FailureKind::Internal, said);
    let output = match gh(folder, arguments, "").await {
        Ok(output) => output,
        Err(error) => {
            if let Some(failure) = error.downcast_ref::<Failure>() {
                return Err(failure.clone());
            }
            let missing = error.downcast_ref::<std::io::Error>();
            let missing = missing.is_some_and(|it| it.kind() == std::io::ErrorKind::NotFound);
            return Err(if missing { Reason::NoForgeProgram.into() } else { failed(format!("{error:#}")) });
        }
    };
    if !output.status.success() {
        return Err(refusal(&String::from_utf8_lossy(&output.stderr)));
    }
    Ok(output.stdout)
}

/// Sends a review as of the commit `head`, so that it is about what the user saw.
pub async fn review(
    folder: &Path,
    number: u64,
    head: &str,
    verdict: Verdict,
    body: &str,
    remarks: &[LineRemark],
) -> Result<(), Failure> {
    if let Some(it) = Forge::of(folder).await {
        return it.review(number, head, verdict, body, remarks).await;
    }
    let input = review_input(head, verdict, body, remarks).to_string();
    let path = format!("repos/{{owner}}/{{repo}}/pulls/{number}/reviews");
    let output = gh(folder, &["api", "--method", "POST", &path, "--input", "-"], &input)
        .await
        .map_err(|error| Failure::new(FailureKind::Internal, format!("{error:#}")))?;
    if output.status.success() {
        return Ok(());
    }
    // GitHub says why in what it answers, `gh` only that it failed.
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
    let mut said = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    let errors = answer["errors"].as_array().map_or(&[][..], Vec::as_slice);
    for it in errors.iter().filter_map(|it| it.as_str().or(it["message"].as_str())) {
        said.push_str(&format!(" {it}"));
    }
    Err(refusal(&said))
}

fn review_input(head: &str, verdict: Verdict, body: &str, remarks: &[LineRemark]) -> Value {
    let event = match verdict {
        Verdict::Comment => "COMMENT",
        Verdict::Approve => "APPROVE",
        Verdict::RequestChanges => "REQUEST_CHANGES",
    };
    let comments: Vec<Value> = remarks
        .iter()
        .map(|it| {
            let side = if it.removed { "LEFT" } else { "RIGHT" };
            let mut comment =
                serde_json::json!({ "path": it.path, "body": it.text, "line": it.to, "side": side });
            if it.from < it.to {
                comment["start_line"] = it.from.into();
                comment["start_side"] = side.into();
            }
            comment
        })
        .collect();
    serde_json::json!({ "commit_id": head, "event": event, "body": body, "comments": comments })
}

/// How much of what a pull request changes goes to the window, in bytes.
const MOST_PATCH: usize = 4_000_000;

/// What a pull request changes, as Git writes it. A very large one ends after a whole file.
/// With `commit` only what that one of its commits changes.
pub async fn diff(folder: &Path, number: u64, commit: Option<&str>) -> Result<Changes, Failure> {
    if commit.is_some_and(|it| it.is_empty() || !it.bytes().all(|it| it.is_ascii_hexdigit())) {
        return Err(Reason::Unknown.into());
    }
    if let Some(it) = Forge::of(folder).await {
        return match commit {
            Some(commit) => it.commit_diff(commit).await,
            None => it.diff(number).await,
        };
    }
    let number = number.to_string();
    let path = commit.map(|it| format!("repos/{{owner}}/{{repo}}/commits/{it}"));
    let asked = match &path {
        Some(path) => vec!["api", path, "-H", "Accept: application/vnd.github.diff"],
        None => vec!["pr", "diff", &number, "--color", "never"],
    };
    let output = gh(folder, &asked, "")
        .await
        .map_err(|error| Failure::new(FailureKind::Internal, format!("{error:#}")))?;
    if !output.status.success() {
        return Err(refusal(&String::from_utf8_lossy(&output.stderr)));
    }
    Ok(bounded(String::from_utf8_lossy(&output.stdout).into_owned(), MOST_PATCH))
}

fn bounded(patch: String, most: usize) -> Changes {
    if patch.len() <= most {
        return Changes { patch, ..Changes::default() };
    }
    // Where the last file begins that starts within the bound.
    let starts = patch.match_indices("\ndiff --git ").map(|(at, _)| at + 1);
    let end = starts.take_while(|it| *it <= most).last().unwrap_or(0);
    Changes { patch: patch[..end].to_owned(), cut: true, ..Changes::default() }
}

fn refusal(said: &str) -> Failure {
    if said.contains("gh auth login") {
        return Reason::NoForgeLogin.into();
    }
    let foreign = ["known GitHub host", "no git remotes found", "not a git repository"];
    if foreign.iter().any(|it| said.contains(it)) {
        return Reason::NoForge.into();
    }
    Failure::new(FailureKind::Internal, format!("gh: {}", said.trim()))
}

/// Who is signed in at GitHub.
pub async fn account() -> Option<String> {
    let said = gh(&std::env::temp_dir(), &["api", "user", "--jq", ".login"], "").await.ok()?;
    let name = String::from_utf8_lossy(&said.stdout).trim().to_owned();
    (said.status.success() && !name.is_empty()).then_some(name)
}

/// What somebody did during the last year, by weeks.
const YEAR: &str = "query=query{viewer{login contributionsCollection{contributionCalendar{totalContributions weeks{contributionDays{date contributionCount}}}}}}";

/// What whoever is signed in did during the last year.
pub async fn year() -> Result<GithubYear, Failure> {
    let said = ask(&std::env::temp_dir(), &["api", "graphql", "-f", YEAR]).await?;
    read_year(&said).ok_or_else(|| Reason::Unknown.into())
}

fn read_year(said: &Value) -> Option<GithubYear> {
    let viewer = &said["data"]["viewer"];
    let calendar = &viewer["contributionsCollection"]["contributionCalendar"];
    let weeks = calendar["weeks"].as_array()?;
    let days: Vec<_> = weeks.iter().filter_map(|it| it["contributionDays"].as_array()).flatten().collect();
    Some(GithubYear {
        login: viewer["login"].as_str()?.to_owned(),
        total: calendar["totalContributions"].as_u64().unwrap_or_default(),
        first: days.first()?["date"].as_str()?.to_owned(),
        days: days.iter().map(|it| it["contributionCount"].as_u64().unwrap_or_default()).collect(),
    })
}

/// Makes a repository, such as `owner/name`, on GitHub.
pub async fn make(name: &str, private: bool) -> Result<Made, Failure> {
    let folder = std::env::temp_dir();
    // Not an option, whatever it begins with.
    let name = format!("github.com/{name}");
    let seen = if private { "--private" } else { "--public" };
    act(&folder, &["repo", "create", &name, seen], "").await.map_err(refused)?;
    let said = ask(&folder, &["repo", "view", &name, "--json", "nameWithOwner,url,sshUrl"]).await?;
    let field = |name: &str| said[name].as_str().unwrap_or_default().to_owned();
    let page = field("url");
    Ok(Made { name: field("nameWithOwner"), https: format!("{page}.git"), ssh: field("sshUrl"), page })
}

/// Opens one for `branch`, which is on the server already.
pub async fn open(
    folder: &Path,
    branch: &str,
    onto: &str,
    title: &str,
    body: &str,
    draft: bool,
) -> Result<(), Failure> {
    if let Some(it) = Forge::of(folder).await {
        return it.open(branch, onto, title, body, draft).await;
    }
    let mut arguments =
        vec!["pr", "create", "--head", branch, "--base", onto, "--title", title, "--body-file", "-"];
    arguments.extend(draft.then_some("--draft"));
    act(folder, &arguments, body).await.map_err(refused)
}

/// Says something about it. Elsewhere than on GitHub an issue may have the same number.
pub async fn comment(folder: &Path, number: u64, body: &str) -> Result<(), Failure> {
    if body.trim().is_empty() {
        return Err(Reason::Unknown.into());
    }
    if let Some(it) = Forge::of(folder).await {
        return it.comment(number, body).await;
    }
    let number = number.to_string();
    act(folder, &["pr", "comment", &number, "--body-file", "-"], body).await.map_err(refused)
}

pub async fn ready(folder: &Path, number: u64) -> Result<(), Failure> {
    if let Some(it) = Forge::of(folder).await {
        return it.ready(number).await;
    }
    act(folder, &["pr", "ready", &number.to_string()], "").await.map_err(refused)
}

/// Merges it only if `head` is still its last commit. The forge keeps that rule, so nothing comes in between.
pub async fn merge(folder: &Path, number: u64, head: &str, how: Merging, strip: bool) -> Result<(), Failure> {
    if let Some(it) = Forge::of(folder).await {
        return it.merge(number, head, MergeAct::Merge { how, delete: false }, strip).await;
    }
    let body = if strip { stripped(folder, number, how).await? } else { None };
    merge_seen(folder, number, head, how, body).await.map_err(refused)
}

async fn merge_seen(
    folder: &Path,
    number: u64,
    head: &str,
    how: Merging,
    body: Option<String>,
) -> Result<()> {
    ensure!(!head.is_empty(), "the last commit of the pull request is not known");
    let Seen::Pull(pull) = pull(folder).await else { bail!("the pull request was not found") };
    ensure!(pull.number == number, "the branch has another pull request now");
    let arguments = merging(&pull, head, how, body);
    act(folder, &arguments.iter().map(String::as_str).collect::<Vec<_>>(), "").await
}

/// What GitHub would write below the title of the merge.
const WORDS: &str = "query=query($owner: String!, $name: String!, $number: Int!, $way: PullRequestMergeMethod!) { \
    repository(owner: $owner, name: $name) { pullRequest(number: $number) { isMergeQueueEnabled \
    viewerMergeBodyText(mergeType: $way) } } }";

/// The same without the lines that name an agent as an author, if there are any. Nothing is merged if it cannot be
/// asked, since they would be in there then.
async fn stripped(folder: &Path, number: u64, how: Merging) -> Result<Option<String>, Failure> {
    let way = match how {
        Merging::Squash => "way=SQUASH",
        Merging::Merge => "way=MERGE",
        // The commits stay as they are.
        Merging::Rebase => return Ok(None),
    };
    let number = format!("number={number}");
    let asked = ["api", "graphql", "-F", "owner={owner}", "-F", "name={repo}", "-F", &number, "-f", way];
    let asked: Vec<_> = asked.into_iter().chain(["-f", WORDS]).collect();
    Ok(left(&ask(folder, &asked).await?))
}

fn left(said: &Value) -> Option<String> {
    let pull = &said["data"]["repository"]["pullRequest"];
    let usual = pull["viewerMergeBodyText"].as_str()?;
    // A queue writes its own words, whatever one says.
    let left = crucible_git::without_credits(usual);
    (pull["isMergeQueueEnabled"] != true && left != usual).then_some(left)
}

/// Without a `body` GitHub writes what the repository wants there.
fn merging(pull: &Pull, head: &str, how: Merging, body: Option<String>) -> Vec<String> {
    let way = match how {
        Merging::Squash => "--squash",
        Merging::Merge => "--merge",
        Merging::Rebase => "--rebase",
    };
    let number = pull.number.to_string();
    let mut arguments: Vec<String> =
        ["pr", "merge", &number, way, "--match-head-commit", head].map(str::to_owned).into();
    arguments.extend(body.into_iter().flat_map(|it| ["--body".into(), it]));
    arguments
}

pub(crate) async fn act(folder: &Path, arguments: &[&str], input: &str) -> Result<()> {
    let output = gh(folder, arguments, input).await?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        bail!("gh: {}", said.trim());
    }
    Ok(())
}

/// As whom the server of the folder is asked, if the user wants that to be somebody else than usual.
async fn known(folder: &Path) -> Result<Vec<(&'static str, String)>, Failure> {
    if crate::hosts::nothing_set() {
        return Ok(Vec::new());
    }
    let address = crucible_git::origin(folder).await.ok().flatten();
    let remote = address.and_then(|it| crucible_forge::Remote::read(&it));
    let (host, path) = remote.as_ref().map_or(("github.com", ""), |it| (it.name(), it.path.as_str()));
    crate::hosts::known(host, path).await
}

async fn gh(folder: &Path, arguments: &[&str], input: &str) -> Result<Output> {
    let mut command = Command::new("gh");
    match crucible_git::git_dir(folder).await {
        // It waits for the network, and a worktree it works in could not be deleted. Opening a pull request looks at the files.
        Ok(dir) if !arguments.starts_with(&["pr", "create"]) => {
            command.current_dir(std::env::temp_dir()).env("GIT_DIR", dir)
        }
        _ => command.current_dir(folder),
    };
    command
        .envs(known(folder).await?)
        .args(arguments)
        // It must never wait for an answer nobody gives.
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(crucible_forge::AT_ONCE);
    let mut child = command.spawn().context("gh")?;
    let mut writer = child.stdin.take().context("gh takes no input")?;
    let answer = async {
        // One that does not read it says why in its answer.
        let _ = writer.write_all(input.as_bytes()).await;
        drop(writer);
        child.wait_with_output().await
    };
    Ok(tokio::time::timeout(PATIENCE, answer).await.context("gh did not answer")??)
}

fn read(said: &Value) -> Option<Pull> {
    let state = match (said["state"].as_str()?, said["isDraft"].as_bool().unwrap_or(false)) {
        ("MERGED", _) => PullState::Merged,
        ("CLOSED", _) => PullState::Closed,
        (_, true) => PullState::Draft,
        _ => PullState::Open,
    };
    Some(Pull {
        number: said["number"].as_u64()?,
        title: said["title"].as_str().unwrap_or_default().to_owned(),
        url: said["url"].as_str()?.to_owned(),
        state,
        checks: checks(said["statusCheckRollup"].as_array().map_or(&[], Vec::as_slice)),
        ended: ["mergedAt", "closedAt"].into_iter().find_map(|it| said[it].as_str().and_then(instant)),
        base: said["baseRefName"].as_str().unwrap_or_default().to_owned(),
        head: said["headRefOid"].as_str().unwrap_or_default().to_owned(),
        conflicts: said["mergeable"].as_str() == Some("CONFLICTING"),
        branch: said["headRefName"].as_str().unwrap_or_default().to_owned(),
        author: author(said),
        updated: said["updatedAt"].as_str().and_then(instant).unwrap_or_default(),
        added: said["additions"].as_u64().unwrap_or_default(),
        removed: said["deletions"].as_u64().unwrap_or_default(),
        review: said["reviewDecision"].as_str().and_then(reviewed),
        ..Pull::default()
    })
}

fn author(said: &Value) -> String {
    said["author"]["login"].as_str().unwrap_or_default().to_owned()
}

fn reviewed(said: &str) -> Option<Reviewed> {
    match said {
        "APPROVED" => Some(Reviewed::Approved),
        "CHANGES_REQUESTED" => Some(Reviewed::Refused),
        "REVIEW_REQUIRED" => Some(Reviewed::Needed),
        _ => None,
    }
}

fn read_detail(said: &Value) -> PullDetail {
    let list = |name: &str| said[name].as_array().map_or(&[][..], Vec::as_slice);
    let cut = |it: &Value| it.as_str().unwrap_or_default().chars().take(LONGEST).collect::<String>();
    let comments = list("comments").iter().map(|it| (it, "createdAt"));
    let reviews = list("reviews").iter().map(|it| (it, "submittedAt"));
    let remarks = comments.chain(reviews).map(|(it, at)| Remark {
        author: author(it),
        at: it[at].as_str().and_then(instant).unwrap_or_default(),
        body: cut(&it["body"]),
        review: it["state"].as_str().and_then(reviewed),
        dismissed: it["state"] == "DISMISSED",
        reviews: at == "submittedAt",
        ..about::remark(it)
    });
    // A review that only holds comments on lines says nothing here.
    let mut remarks: Vec<_> =
        remarks.filter(|it| !it.body.trim().is_empty() || it.review.is_some() || it.dismissed).collect();
    remarks.sort_by_key(|it| it.at);
    // A team that is asked has a name and no login.
    let names = |list: &str, field: &str| -> Vec<String> {
        let names = said[list].as_array().map_or(&[][..], Vec::as_slice).iter();
        names.filter_map(|it| it[field].as_str().or(it["name"].as_str())).map(str::to_owned).collect()
    };
    PullDetail {
        pull: read(said).map(|it| {
            let created = said["createdAt"].as_str().and_then(instant).unwrap_or_default();
            Box::new(Pull { created, labels: list::labels(&said["labels"]), ..it })
        }),
        body: cut(&said["body"]),
        checks: each_check(said),
        remarks,
        discussions: Vec::new(),
        reviewers: names("reviewRequests", "login"),
        assignees: names("assignees", "login"),
        labels: names("labels", "name"),
        milestone: said["milestone"]["title"].as_str().filter(|it| !it.is_empty()).map(str::to_owned),
        ..PullDetail::default()
    }
}

/// Failed ones come first.
fn each_check(said: &Value) -> Vec<Check> {
    let all = said["statusCheckRollup"].as_array().map_or(&[][..], Vec::as_slice);
    let mut checks: Vec<_> = all.iter().filter_map(check).collect();
    checks.sort_by_key(|it| it.state);
    checks
}

fn check(said: &Value) -> Option<Check> {
    let url = ["detailsUrl", "targetUrl"].into_iter().find_map(|it| said[it].as_str());
    Some(Check {
        name: ["name", "context"].into_iter().find_map(|it| said[it].as_str())?.to_owned(),
        state: outcome(said),
        url: url.filter(|it| it.starts_with("https://")).map(str::to_owned),
        exact: match said["conclusion"].as_str() {
            Some("SKIPPED") => Some(CheckEnd::Skipped),
            Some("CANCELLED") => Some(CheckEnd::Cancelled),
            Some("NEUTRAL") => Some(CheckEnd::Neutral),
            Some("ACTION_REQUIRED") => Some(CheckEnd::Waits),
            _ => None,
        },
    })
}

/// A moment as GitHub writes it, `2026-12-20T09:03:12Z`, in milliseconds since 1970.
pub(crate) fn instant(said: &str) -> Option<Time> {
    let said = said.strip_suffix('Z')?;
    let (day, time) = said.split_once('T')?;
    let mut day = day.split('-').map(str::parse::<i64>);
    let (year, month, date) = (day.next()?.ok()?, day.next()?.ok()?, day.next()?.ok()?);
    let mut time = time.split(':');
    let (hour, minute) = (time.next()?.parse::<i64>().ok()?, time.next()?.parse::<i64>().ok()?);
    let second = time.next()?.split('.').next()?.parse::<i64>().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&date) {
        return None;
    }
    // Days since 1970 of a date in the Gregorian calendar, after Howard Hinnant's `days_from_civil`.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + date - 1;
    let of_era = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    let days = era * 146_097 + of_era - 719_468;
    let seconds = days * 86_400 + hour * 3600 + minute * 60 + second;
    Time::try_from(seconds * 1000).ok()
}

fn checks(all: &[Value]) -> Checks {
    let mut checks = Checks::default();
    for it in all {
        match outcome(it) {
            CheckState::Passed => checks.passed += 1,
            CheckState::Pending => checks.pending += 1,
            CheckState::Failed => checks.failed += 1,
        }
    }
    checks
}

/// A check run says how it ended once it is done; a status of a commit says only its state.
fn outcome(check: &Value) -> CheckState {
    let said = match check["conclusion"].as_str().filter(|it| !it.is_empty()) {
        Some(conclusion) => conclusion,
        None if check["status"].as_str().is_some_and(|it| it != "COMPLETED") => "PENDING",
        None => check["state"].as_str().unwrap_or("PENDING"),
    };
    match said {
        "SUCCESS" | "NEUTRAL" | "SKIPPED" => CheckState::Passed,
        "PENDING" | "EXPECTED" | "QUEUED" | "IN_PROGRESS" => CheckState::Pending,
        _ => CheckState::Failed,
    }
}

#[cfg(test)]
mod tests {
    use crucible_proto::PullQuery;
    use serde_json::json;

    use super::*;

    #[test]
    fn a_year_is_read_day_by_day() {
        let said = json!({ "data": { "viewer": { "login": "ana", "contributionsCollection": { "contributionCalendar": {
            "totalContributions": 15,
            "weeks": [
                { "contributionDays": [
                    { "date": "2025-12-21", "contributionCount": 0 },
                    { "date": "2025-12-22", "contributionCount": 3 },
                ] },
                { "contributionDays": [{ "date": "2025-12-23", "contributionCount": 12 }] },
            ],
        } } } } });
        let year = read_year(&said).unwrap();
        assert_eq!((&*year.login, &*year.first, year.total), ("ana", "2025-12-21", 15));
        assert_eq!(year.days, [0, 3, 12]);
        assert_eq!(read_year(&json!({ "data": { "viewer": null } })), None);
    }

    #[test]
    fn a_pull_request_is_read_with_how_its_checks_went() {
        let run = |status: &str, conclusion: &str| json!({ "__typename": "CheckRun", "status": status, "conclusion": conclusion, "name": "a" });
        let status = |state: &str| json!({ "__typename": "StatusContext", "state": state, "context": "b" });
        let said = json!({
            "number": 372, "title": "Lay out", "url": "https://example.org/pull/372", "state": "OPEN", "isDraft": false,
            "baseRefName": "main", "headRefOid": "c0ffee", "mergeable": "CONFLICTING",
            "statusCheckRollup": [
                run("COMPLETED", "SUCCESS"), run("COMPLETED", "SKIPPED"), run("QUEUED", ""), run("IN_PROGRESS", ""),
                run("COMPLETED", "FAILURE"), run("COMPLETED", "CANCELLED"), status("SUCCESS"), status("PENDING"),
                status("ERROR"),
            ],
        });
        let pull = read(&said).unwrap();
        assert_eq!((pull.number, pull.title.as_str(), pull.state), (372, "Lay out", PullState::Open));
        assert_eq!(pull.checks, Checks { passed: 3, failed: 3, pending: 3 });
        assert_eq!((pull.base.as_str(), pull.head.as_str(), pull.conflicts), ("main", "c0ffee", true));

        let squash = merging(&pull, "c0ffee", Merging::Squash, Some("* One".into())).join("|");
        assert_eq!(squash, "pr|merge|372|--squash|--match-head-commit|c0ffee|--body|* One");
        let rebase = merging(&pull, "c0ffee", Merging::Rebase, None).join("|");
        assert_eq!(rebase, "pr|merge|372|--rebase|--match-head-commit|c0ffee");
    }

    #[test]
    fn the_branch_of_a_fork_is_not_taken_for_one_of_the_repository() {
        let said = |foreign: bool, name: Value| json!({ "isCrossRepository": foreign, "headRepository": name, "headRepositoryOwner": { "login": "eve" } });
        assert_eq!(fork(&said(true, json!({ "name": "r" }))).unwrap().as_deref(), Some("eve/r"));
        assert_eq!(fork(&said(false, json!({ "name": "r" }))).unwrap(), None);
        // A fork that is gone, and an answer that does not say it.
        assert!(fork(&said(true, Value::Null)).is_err() && fork(&json!({})).is_err());
    }

    #[test]
    fn only_a_merge_that_would_name_an_agent_gets_other_words() {
        let said = |body: &str, queue: bool| {
            let pull = json!({ "isMergeQueueEnabled": queue, "viewerMergeBodyText": body });
            json!({ "data": { "repository": { "pullRequest": pull } } })
        };
        let credited = "* One\n\nCo-authored-by: Claude <noreply@anthropic.com>";
        assert_eq!(left(&said(credited, false)).as_deref(), Some("* One"));
        assert_eq!((left(&said(credited, true)), left(&said("* One", false))), (None, None));
    }

    #[test]
    fn a_pull_request_tells_its_checks_and_what_was_said_about_it() {
        let by = |login: &str| json!({ "login": login });
        let detail = read_detail(&json!({
            "body": "Why",
            "statusCheckRollup": [
                { "name": "Rules", "status": "COMPLETED", "conclusion": "SUCCESS", "detailsUrl": "https://a.example/1" },
                { "context": "deploy", "state": "PENDING", "targetUrl": "file:///etc/passwd" },
                { "name": "Tests", "status": "COMPLETED", "conclusion": "FAILURE", "detailsUrl": "" },
            ],
            "comments": [{ "author": by("ada"), "body": "Later", "createdAt": "1970-01-01T00:00:09Z" }],
            "reviews": [
                { "author": by("bob"), "body": "", "state": "APPROVED", "submittedAt": "1970-01-01T00:00:05Z" },
                { "author": by("bob"), "body": "", "state": "COMMENTED", "submittedAt": "1970-01-01T00:00:06Z" },
            ],
        }));
        assert_eq!(detail.body, "Why");
        let checks: Vec<_> = detail.checks.iter().map(|it| (it.name.as_str(), it.url.as_deref())).collect();
        assert_eq!(checks, [("Tests", None), ("deploy", None), ("Rules", Some("https://a.example/1"))]);
        let remarks: Vec<_> = detail.remarks.iter().map(|it| (it.author.as_str(), it.review)).collect();
        assert_eq!(remarks, [("bob", Some(Reviewed::Approved)), ("ada", None)]);
    }

    #[test]
    fn discussions_on_lines_hold_their_answers_and_whether_they_are_settled() {
        let said = |login: &str, body: &str, at: &str| json!({ "author": { "login": login }, "body": body, "createdAt": at });
        let mut late = said("bob", "Done", "1970-01-01T00:00:06Z");
        late["publishedAt"] = "1970-01-01T00:00:09Z".into();
        let said = json!({ "data": { "repository": { "pullRequest": { "reviewThreads": { "nodes": [
            { "id": "T2", "isResolved": true, "isOutdated": true, "path": "src/b.rs", "line": null, "originalLine": 3, "diffSide": "LEFT",
              "comments": { "nodes": [said("ana", "Gone since", "1970-01-01T00:00:08Z")] } },
            { "id": "T1", "isResolved": false, "isOutdated": false, "path": "src/a.rs", "line": 12,
              "comments": { "nodes": [said("ana", "Rename it", "1970-01-01T00:00:07Z"), late] } },
            { "id": "T3", "isResolved": false, "isOutdated": false, "path": "src/c.rs", "line": 1,
              "comments": { "nodes": [said("bob", " ", "1970-01-01T00:00:09Z")] } },
        ] } } } } });
        let found = discussions(&said);
        let ids: Vec<_> = found.iter().map(|it| (it.id.as_str(), it.line, it.settled, it.outdated)).collect();
        assert_eq!(ids, [("T1", 12, false, false), ("T2", 3, true, true)]);
        assert_eq!((found[0].removed, found[1].removed), (false, true));
        let answers: Vec<_> = found[0].remarks.iter().map(|it| (it.author.as_str(), it.at)).collect();
        assert_eq!(answers, [("ana", 7_000), ("bob", 9_000)]);
        assert_eq!(found[0].remarks[1].on, Some(("src/a.rs".to_owned(), 12)));
    }

    #[test]
    fn who_and_what_a_pull_request_has_is_read() {
        let said = json!({
            "reviewRequests": [{ "login": "ana" }, { "name": "core-team" }],
            "assignees": [{ "login": "bob" }],
            "labels": [{ "name": "bug" }, { "name": "ui" }],
            "milestone": { "title": "v1" },
        });
        let detail = read_detail(&said);
        assert_eq!(detail.reviewers, ["ana", "core-team"]);
        assert_eq!(
            (detail.assignees, detail.labels),
            (vec!["bob".to_owned()], vec!["bug".to_owned(), "ui".to_owned()])
        );
        assert_eq!(detail.milestone.as_deref(), Some("v1"));
        assert_eq!(read_detail(&json!({ "milestone": null })).milestone, None);
    }

    #[test]
    fn a_change_of_a_pull_request_takes_no_name_for_an_option() {
        let change = |facet, name: &str, on| edit_flag(&PullEdit { facet, name: name.into(), on });
        assert_eq!(change(PullFacet::Labels, "--repo=x", true).unwrap(), "--add-label=--repo=x");
        assert_eq!(change(PullFacet::Reviewers, " ana ", false).unwrap(), "--remove-reviewer=ana");
        assert_eq!(change(PullFacet::Milestone, "v1", true).unwrap(), "--milestone=v1");
        assert_eq!(change(PullFacet::Milestone, "", false).unwrap(), "--remove-milestone");
        assert!(change(PullFacet::Assignees, " ", true).is_err());
        assert!(change(PullFacet::Labels, "a\nb", true).is_err());
        assert!(change(PullFacet::Reviewers, "ana,bob", true).is_err());
    }

    #[test]
    fn a_branch_is_guarded_as_far_as_the_forge_says() {
        let open = json!({ "protected": false, "protection": { "enabled": false } });
        assert_eq!(guarded(&open, Some(&json!([]))), None);
        let protected = json!({ "protected": true, "protection": { "enabled": true } });
        assert_eq!(guarded(&protected, None), Some(Guard { pulls_only: false }));
        let reviewed = json!({ "protected": true, "protection": { "required_pull_request_reviews": {} } });
        assert_eq!(guarded(&reviewed, None), Some(Guard { pulls_only: true }));
        // A rule of the repository holds without the branch itself being protected.
        let rules = json!([{ "type": "deletion" }, { "type": "pull_request" }]);
        assert_eq!(guarded(&open, Some(&rules)), Some(Guard { pulls_only: true }));
    }

    #[test]
    fn remarks_on_lines_say_where_they_belong() {
        let said = json!([
            { "user": { "login": "ana" }, "body": "Rename it", "path": "src/a.rs", "line": 12, "created_at": "1970-01-01T00:00:07Z" },
            { "user": { "login": "ana" }, "body": "Gone since", "path": "src/b.rs", "line": null, "original_line": 3, "created_at": "1970-01-01T00:00:08Z" },
            { "user": { "login": "bob" }, "body": " ", "path": "src/c.rs", "line": 1 },
            { "user": { "login": "bob" }, "body": "No place" },
        ]);
        let remarks = on_lines(&said);
        let found: Vec<_> = remarks.iter().map(|it| (it.body.as_str(), it.on.clone(), it.at)).collect();
        let a = ("Rename it", Some(("src/a.rs".to_owned(), 12)), 7_000);
        let b = ("Gone since", Some(("src/b.rs".to_owned(), 3)), 8_000);
        assert_eq!(found, [a, b]);
    }

    #[test]
    fn a_review_says_where_each_remark_belongs() {
        let remarks = [
            LineRemark { path: "a.rs".into(), removed: false, from: 3, to: 3, text: "one".into() },
            LineRemark { path: "b.rs".into(), removed: true, from: 4, to: 6, text: "more".into() },
        ];
        let said = review_input("c0ffee", Verdict::RequestChanges, "Please", &remarks);
        assert_eq!(said["commit_id"], "c0ffee");
        assert_eq!(said["event"], "REQUEST_CHANGES");
        assert_eq!(said["body"], "Please");
        assert_eq!(
            said["comments"][0],
            serde_json::json!({ "path": "a.rs", "body": "one", "line": 3, "side": "RIGHT" })
        );
        let range = serde_json::json!({
            "path": "b.rs", "body": "more", "line": 6, "side": "LEFT", "start_line": 4, "start_side": "LEFT"
        });
        assert_eq!(said["comments"][1], range);
        assert_eq!(review_input("c", Verdict::Approve, "", &[])["event"], "APPROVE");
    }

    #[test]
    fn a_large_diff_ends_after_a_whole_file() {
        let patch = "diff --git a/a b/a\n+1\ndiff --git a/b b/b\n+22222\n".to_owned();
        assert_eq!(bounded(patch.clone(), 1000), Changes { patch: patch.clone(), ..Changes::default() });
        let cut = bounded(patch, 30);
        assert!(cut.cut);
        assert_eq!(cut.patch, "diff --git a/a b/a\n+1\n");
    }

    #[test]
    fn why_the_forge_does_not_answer_is_known() {
        let why = |said: &str| refusal(said).reason;
        let login = "To get started with GitHub CLI, please run:  gh auth login";
        assert_eq!(why(login), Some(Reason::NoForgeLogin));
        assert_eq!(why("no git remotes found"), Some(Reason::NoForge));
        let foreign = "none of the git remotes configured for this repository point to a known GitHub host.";
        assert_eq!(why(foreign), Some(Reason::NoForge));
        assert_eq!(refusal("HTTP 502\n").message, "gh: HTTP 502");
    }

    #[test]
    fn only_a_branch_the_forge_knows_about_is_without_one() {
        let none = "no pull requests found for branch \"fix/logger\"";
        assert!(matches!(missing(none), Seen::Missing));
        let foreign = "none of the git remotes configured for this repository point to a known GitHub host.";
        assert!(matches!(missing(foreign), Seen::Unknown));
        assert!(matches!(
            missing("To get started with GitHub CLI, please run:  gh auth login"),
            Seen::Unknown
        ));
    }

    /// Asks GitHub about the branch this checkout is on, which only reads:
    /// `cargo test -p crucibled -- --ignored installed_gh`. Prints what it found, as that depends on the branch.
    #[tokio::test]
    #[ignore = "needs an installed and signed in gh and a branch with a pull request"]
    async fn the_installed_gh_reads_the_pull_request_of_this_branch() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let Seen::Pull(pull) = pull(here).await else { panic!("this branch has a pull request") };
        println!("{pull:?}");
        assert!(pull.url.contains(&format!("/pull/{}", pull.number)));
        let (all, _) = pulls(here, &PullQuery::open(), None).await.unwrap();
        assert!(all.iter().any(|it| it.number == pull.number), "{all:?}");
        assert!(pulls(here, &PullQuery::ended(), None).await.unwrap().0.iter().all(|it| it.ended.is_some()));
        println!("{:?}", detail(here, pull.number).await.unwrap().checks);
    }

    #[test]
    fn what_stands_before_a_merge_is_read_as_the_forge_says_it() {
        let said = json!({ "data": { "repository": {
            "squashMergeAllowed": true, "mergeCommitAllowed": false, "rebaseMergeAllowed": true,
            "deleteBranchOnMerge": true, "viewerDefaultMergeMethod": "REBASE",
            "pullRequest": { "mergeStateStatus": "BEHIND", "isCrossRepository": true, "isInMergeQueue": false,
                "autoMergeRequest": { "mergeMethod": "SQUASH" }, "viewerCanUpdateBranch": true,
                "viewerCanEnableAutoMerge": false } } } });
        let merge = merge_box(&said).unwrap();
        assert_eq!(merge.state, MergeState::Behind);
        assert_eq!(merge.ways, [Merging::Rebase, Merging::Squash]);
        assert_eq!(merge.auto, Some(Merging::Squash));
        assert!(
            merge.can_update && !merge.can_auto && !merge.queued && merge.deletes_branch && merge.foreign
        );
        let unknown =
            json!({ "data": { "repository": { "pullRequest": { "mergeStateStatus": "SOMETHING" } } } });
        let merge = merge_box(&unknown).unwrap();
        assert_eq!((merge.state, merge.ways.len(), merge.auto), (MergeState::Unknown, 0, None));
        assert!(merge_box(&json!({})).is_none());
    }

    #[test]
    fn a_branch_is_named_in_an_address_as_it_is() {
        assert_eq!(in_path("fix/a-b_c.d"), "fix/a-b_c.d");
        assert_eq!(in_path("a#b %c"), "a%23b%20%25c");
        assert_eq!(in_path("ä"), "%C3%A4");
    }

    #[test]
    fn a_draft_is_one_until_it_is_merged_or_closed() {
        let state = |state: &str, draft: bool| {
            let said = json!({ "number": 1, "url": "u", "state": state, "isDraft": draft });
            read(&said).map(|it| (it.state, it.checks))
        };
        assert_eq!(state("OPEN", true), Some((PullState::Draft, Checks::default())));
        assert_eq!(state("MERGED", true).unwrap().0, PullState::Merged);
        assert_eq!(state("CLOSED", false).unwrap().0, PullState::Closed);
        assert_eq!(read(&json!({ "message": "no pull requests found" })), None);
    }

    #[test]
    fn when_it_was_merged_is_read_as_github_writes_it() {
        assert_eq!(instant("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(instant("2000-03-01T00:00:01Z"), Some(951_868_801_000));
        assert_eq!(instant("2026-12-20T09:03:12Z"), Some(1_797_757_392_000));
        assert_eq!(instant("2024-02-29T23:59:59.5Z"), Some(1_709_251_199_000));
        assert_eq!(instant("2026-12-20T09:03:12+01:00"), None);
        assert_eq!(instant(""), None);
        let said = json!({ "number": 1, "url": "u", "state": "MERGED", "mergedAt": "1970-01-01T00:00:01Z",
            "closedAt": "1970-01-01T00:00:02Z" });
        assert_eq!(read(&said).unwrap().ended, Some(1000));
        let open = json!({ "number": 1, "url": "u", "state": "OPEN", "mergedAt": null, "closedAt": null });
        assert_eq!(read(&open).unwrap().ended, None);
    }
}
