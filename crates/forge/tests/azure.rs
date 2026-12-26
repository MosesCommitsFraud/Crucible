//! What is asked of Azure DevOps, with a small server that stands in for it.

#![allow(clippy::unwrap_used)]

mod server;

use std::path::Path;

use crucible_forge::Azure;
use crucible_proto::{
    CheckState, Checks, Discussing, Guard, IssueAct, IssueQuery, IssueRole, LineRemark, MergeAct, MergeState,
    Merging, PullAct, PullEdit, PullFacet, PullQuery, PullRole, PullState, Reason, Reviewed, RunAct,
    RunState, Verdict,
};
use serde_json::{Value, json};
use server::{Server, said};

const HEADER: &str = "Authorization: Bearer pass";

struct Stand {
    azure: Azure,
    base: String,
    server: Server,
}

async fn server(answers: Vec<(String, Value)>) -> Stand {
    let short = |path: &str| {
        // Everything but this comes with a version, which is of no interest.
        let path = path.strip_prefix("/work/").unwrap();
        let path = path.strip_suffix("api-version=7.1").unwrap_or(path).trim_end_matches(['?', '&']);
        path.replace("My%20App/_apis/git/repositories/app", "{R}").replace("My%20App/_apis", "{P}")
    };
    let server = Server::new(answers, HEADER, short).await;
    let base = format!("{}/work", server.base);
    let azure = Azure::through(base.clone(), HEADER.into(), Path::new("."), "My App", "app");
    Stand { azure, base, server }
}

impl Stand {
    fn changed(&self) -> Vec<(String, Value)> {
        self.server.changed()
    }
}

fn all(of: Value) -> Value {
    json!({ "count": of.as_array().unwrap().len(), "value": of })
}

fn person(name: &str) -> Value {
    json!({ "displayName": name, "id": format!("id-{name}"), "uniqueName": format!("{name}@work.org") })
}

fn pull(number: u64, title: &str, status: &str) -> Value {
    let vote = |name: &str, vote: i64| {
        let mut it = person(name);
        it["vote"] = vote.into();
        it
    };
    json!({
        "pullRequestId": number, "title": title, "status": status, "isDraft": false, "description": "Why",
        "createdBy": person("anna"), "creationDate": "2026-12-20T09:00:00.1234567Z",
        "sourceRefName": "refs/heads/fix", "targetRefName": "refs/heads/main", "mergeStatus": "succeeded",
        "lastMergeSourceCommit": { "commitId": "abc" }, "labels": [{ "id": "1", "name": "bug", "active": true }],
        "reviewers": [vote("ben", 10), vote("cleo", 0)],
        "repository": { "id": "r1", "name": "app", "project": { "id": "p1", "name": "My App" } },
    })
}

const RULES: &str = "GET {P}/policy/evaluations?artifactId=vstfs%3A%2F%2F%2FCodeReview%2FCodeReviewId%2Fp1%2F7&api-version=7.1-preview.1";

fn rules() -> Value {
    let rule = |kind: &str, status: &str, blocks: bool, settings: Value, context: Value| {
        json!({ "status": status, "context": context, "configuration": {
            "isEnabled": true, "isDeleted": false, "isBlocking": blocks, "settings": settings,
            "type": { "id": kind, "displayName": "Kind" } } })
    };
    let build = "0609b952-1397-4640-95ec-e00a01b2c241";
    let build_of = |id: u64, name: &str| json!({ "buildId": id, "buildDefinitionName": name });
    all(json!([
        rule(build, "approved", true, json!({ "displayName": "lint" }), build_of(4, "ci")),
        rule(build, "rejected", false, json!({ "displayName": null }), build_of(5, "unit")),
        rule(
            build,
            "queued",
            false,
            json!({ "displayName": "by hand", "manualQueueOnly": true }),
            Value::Null
        ),
        // The number of reviewers.
        rule("fa4e907d-c16b-4a4c-9dfa-4906e5d171dd", "queued", true, json!({}), Value::Null),
        rule(
            "fa4e907d-c16b-4a4c-9dfa-4916e5d171ab",
            "approved",
            true,
            json!({ "allowSquash": true, "allowRebase": true, "allowNoFastForward": false }),
            Value::Null
        ),
    ]))
}

fn statuses() -> Value {
    let status = |name: &str, state: &str| json!({ "context": { "name": name, "genre": "x" }, "state": state, "targetUrl": "https://x.org/1" });
    all(json!([status("deploy", "pending"), status("deploy", "succeeded"), status("scan", "notSet")]))
}

#[tokio::test]
async fn the_open_one_of_a_branch_comes_first_and_not_that_of_a_fork() {
    let mut theirs = pull(9, "Theirs", "active");
    theirs["forkSource"] = json!({ "name": "refs/heads/fix" });
    let server = server(vec![
        said(
            "GET {R}/pullrequests?$top=50&searchCriteria.status=all&searchCriteria.sourceRefName=refs%2Fheads%2Ffix",
            all(json!([theirs, pull(8, "Old", "abandoned"), pull(7, "Fix", "active")])),
        ),
        said(RULES, rules()),
        said("GET {R}/pullrequests/7/statuses", statuses()),
    ])
    .await;
    let pull = server.azure.pull("fix").await.unwrap().unwrap();
    assert_eq!((pull.number, pull.state, pull.head.as_str()), (7, PullState::Open, "abc"));
    assert_eq!((pull.branch.as_str(), pull.base.as_str(), pull.conflicts), ("fix", "main", false));
    assert_eq!(pull.url, format!("{}/My%20App/_git/app/pullrequest/7", server.base));
    assert_eq!(pull.checks, Checks { passed: 2, failed: 1, pending: 1 });
    assert_eq!(pull.review, Some(Reviewed::Approved));
}

#[tokio::test]
async fn those_that_ended_come_from_two_lists() {
    let at = |mut it: Value, day: &str| {
        it["closedDate"] = format!("2026-12-{day}T09:00:00Z").into();
        it
    };
    let server = server(vec![
        said(
            "GET {R}/pullrequests?$top=50&searchCriteria.status=completed",
            all(json!([at(pull(7, "Fix", "completed"), "18")])),
        ),
        said(
            "GET {R}/pullrequests?$top=50&searchCriteria.status=abandoned",
            all(json!([at(pull(8, "Old", "abandoned"), "19")])),
        ),
    ])
    .await;
    let (pulls, more) = server.azure.pulls(&PullQuery::ended(), 30).await.unwrap();
    assert!(!more);
    let read: Vec<_> = pulls.iter().map(|it| (it.number, it.state)).collect();
    assert_eq!(read, [(8, PullState::Closed), (7, PullState::Merged)]);
}

#[tokio::test]
async fn a_list_says_what_the_user_has_to_do_and_is_looked_through_here_for_words() {
    let mut mine = pull(8, "Faster search", "active");
    mine["createdBy"] = person("cleo");
    mine["reviewers"] = json!([]);
    let server = server(vec![
        said(
            "GET _apis/connectionData?api-version=7.1-preview.1",
            json!({ "authenticatedUser": person("cleo") }),
        ),
        said(
            "GET {R}/pullrequests?$top=50&searchCriteria.status=active",
            all(json!([pull(7, "Fix the search", "active"), mine, pull(9, "Docs", "active")])),
        ),
        said(
            "GET {R}/pullrequests?$top=50&searchCriteria.status=active&searchCriteria.creatorId=id-cleo",
            all(json!([mine])),
        ),
    ])
    .await;
    let of = async |query: PullQuery, most: usize| {
        let (pulls, more) = server.azure.pulls(&query, most).await.unwrap();
        (pulls.iter().map(|it| (it.number, it.mine, it.asked)).collect::<Vec<_>>(), more)
    };
    let search = PullQuery { words: "SEARCH".into(), ..PullQuery::open() };
    assert_eq!(of(search.clone(), 30).await, (vec![(7, false, true), (8, true, false)], false));
    assert_eq!(of(search, 1).await, (vec![(7, false, true)], true));
    // What is in quotes is there as it stands.
    for (words, found) in
        [("\"the search\" fix", vec![7]), ("\"search the\"", vec![]), ("\"faster se", vec![8])]
    {
        let (pulls, _) =
            server.azure.pulls(&PullQuery { words: words.into(), ..PullQuery::open() }, 30).await.unwrap();
        assert_eq!(pulls.iter().map(|it| it.number).collect::<Vec<_>>(), found, "{words}");
    }
    let own = PullQuery { role: Some(PullRole::Author), ..PullQuery::open() };
    assert_eq!(of(own, 30).await, (vec![(8, true, false)], false));
}

#[tokio::test]
async fn a_pull_request_tells_what_was_said_and_how_it_can_be_merged() {
    let comment = |body: &str, kind: &str, minute: u32| {
        json!({ "id": 1, "content": body, "commentType": kind, "author": person("ben"),
                "publishedDate": format!("2026-12-20T09:{minute:02}:00Z") })
    };
    let property = |value: &str| json!({ "$type": "System.String", "$value": value });
    let vote = |result: &str, by: Value, minute: u32| {
        let mut talk = json!({ "id": 3, "publishedDate": format!("2026-12-20T09:{minute:02}:00Z"),
            "comments": [comment("voted", "system", minute)], "identities": { "1": person("cleo") }, "properties": by });
        talk["properties"]["CodeReviewThreadType"] = property("VoteUpdate");
        talk["properties"]["CodeReviewVoteResult"] = property(result);
        talk
    };
    let line = json!({ "id": 2, "status": "fixed", "comments": [comment("Why this?", "text", 2), comment("Because", "text", 3)],
        "threadContext": { "filePath": "/src/a.rs", "rightFileStart": { "line": 11 }, "rightFileEnd": { "line": 12 } } });
    let talks = json!([
        { "id": 1, "comments": [comment("Looks good", "text", 1)], "threadContext": null },
        line,
        vote("10", json!({ "CodeReviewVotedByIdentity": property("1") }), 4),
        vote("-5", json!({ "CodeReviewVotedByDisplayName": property("dora") }), 5),
        vote("0", json!({ "CodeReviewVotedByIdentity": property("1") }), 6),
    ]);
    let server = server(vec![
        said("GET {R}/pullrequests/7", pull(7, "Fix", "active")),
        said("GET {R}/pullrequests/7/threads", all(talks)),
        said(RULES, rules()),
        said("GET {R}/pullrequests/7/statuses", statuses()),
    ])
    .await;
    let detail = server.azure.pull_detail(7).await.unwrap();
    assert_eq!((detail.body.as_str(), detail.labels), ("Why", vec!["bug".into()]));
    assert_eq!(detail.reviewers, ["ben", "cleo"]);
    let checks: Vec<_> = detail.checks.iter().map(|it| (it.name.as_str(), it.state)).collect();
    use CheckState::{Failed, Passed, Pending};
    assert_eq!(checks.len(), 4);
    for wanted in [("unit", Failed), ("scan", Pending), ("lint", Passed), ("deploy", Passed)] {
        assert!(checks.contains(&wanted), "{checks:?}");
    }
    let unit = detail.checks.iter().find(|it| it.name == "unit").unwrap();
    assert_eq!(unit.url, Some(format!("{}/My%20App/_build/results?buildId=5", server.base)));
    let remarks: Vec<_> =
        detail.remarks.iter().map(|it| (it.author.as_str(), it.body.as_str(), it.review)).collect();
    assert_eq!(
        remarks,
        [
            ("ben", "Looks good", None),
            ("ben", "Why this?", None),
            ("ben", "Because", None),
            ("cleo", "", Some(Reviewed::Approved)),
            ("dora", "", Some(Reviewed::Refused)),
        ]
    );
    let talk = &detail.discussions[0];
    assert_eq!(
        (talk.id.as_str(), talk.path.as_str(), talk.line, talk.settled),
        ("7/2", "src/a.rs", 12, true)
    );
    let merge = detail.merge.unwrap();
    // Nobody was asked for the review that the branch wants.
    assert_eq!((merge.state, merge.can_auto, merge.auto), (MergeState::Blocked, true, None));
    assert_eq!(merge.ways, [Merging::Squash, Merging::Rebase]);
}

#[tokio::test]
async fn it_merges_only_what_was_seen() {
    let server = server(vec![
        said("GET {R}/pullrequests/7", pull(7, "Fix", "active")),
        said(
            "GET _apis/connectionData?api-version=7.1-preview.1",
            json!({ "authenticatedUser": { "id": "me" } }),
        ),
        said("PATCH {R}/pullrequests/7", json!({})),
    ])
    .await;
    let merge = MergeAct::Merge { how: Merging::Squash, delete: true };
    let failure = server.azure.merge(7, "old", merge, true).await.unwrap_err();
    assert_eq!(failure.reason, Some(Reason::PullMoved));
    server.azure.merge(7, "abc", merge, true).await.unwrap();
    server.azure.merge(7, "abc", MergeAct::Auto(Merging::Merge), true).await.unwrap();
    server.azure.merge(7, "abc", MergeAct::StopAuto, true).await.unwrap();
    assert_eq!(
        server.azure.merge(7, "abc", MergeAct::Update, true).await.unwrap_err().reason,
        Some(Reason::NotOffered)
    );
    let to = |body: Value| ("PATCH {R}/pullrequests/7".to_owned(), body);
    assert_eq!(
        server.changed(),
        [
            to(
                json!({ "status": "completed", "lastMergeSourceCommit": { "commitId": "abc" }, "completionOptions": {
                "mergeStrategy": "squash", "deleteSourceBranch": true, "mergeCommitMessage": "Fix (#7)" } })
            ),
            to(json!({ "autoCompleteSetBy": { "id": "me" }, "completionOptions": {
                "mergeStrategy": "noFastForward", "deleteSourceBranch": false } })),
            to(json!({ "autoCompleteSetBy": { "id": "00000000-0000-0000-0000-000000000000" } })),
        ]
    );
}

#[tokio::test]
async fn a_review_is_sent_with_its_vote_last() {
    let server = server(vec![
        said("GET {R}/pullrequests/7", pull(7, "Fix", "active")),
        said(
            "GET _apis/connectionData?api-version=7.1-preview.1",
            json!({ "authenticatedUser": { "id": "me" } }),
        ),
        said("POST {R}/pullrequests/7/threads", json!({})),
        said("PUT {R}/pullrequests/7/reviewers/me", json!({})),
        said("POST {R}/pullrequests/7/threads/2/comments", json!({})),
        said("PATCH {R}/pullrequests/7/threads/2", json!({})),
    ])
    .await;
    let remark = |removed| LineRemark { path: "src/a.rs".into(), from: 3, to: 5, removed, text: "No".into() };
    let remarks = [remark(false), remark(true)];
    server.azure.review(7, "abc", Verdict::RequestChanges, "Almost", &remarks).await.unwrap();
    server.azure.discuss("7/2", &Discussing::Answer("Done".into())).await.unwrap();
    server.azure.discuss("7/2", &Discussing::Settle).await.unwrap();
    assert!(server.azure.discuss("7/../2", &Discussing::Settle).await.is_err());
    let threads = || "POST {R}/pullrequests/7/threads".to_owned();
    let talk = |body: &str| json!([{ "parentCommentId": 0, "content": body, "commentType": "text" }]);
    let (from, to) = (json!({ "line": 3, "offset": 1 }), json!({ "line": 5, "offset": 1 }));
    assert_eq!(
        server.changed(),
        [
            (
                threads(),
                json!({ "comments": talk("No"), "status": "active", "threadContext": {
                "filePath": "/src/a.rs", "rightFileStart": from, "rightFileEnd": to } })
            ),
            (
                threads(),
                json!({ "comments": talk("No"), "status": "active", "threadContext": {
                "filePath": "/src/a.rs", "leftFileStart": from, "leftFileEnd": to } })
            ),
            (threads(), json!({ "comments": talk("Almost"), "status": "active" })),
            ("PUT {R}/pullrequests/7/reviewers/me".into(), json!({ "id": "me", "vote": -5 })),
            (
                "POST {R}/pullrequests/7/threads/2/comments".into(),
                json!({ "content": "Done", "parentCommentId": 1, "commentType": "text" })
            ),
            ("PATCH {R}/pullrequests/7/threads/2".into(), json!({ "status": "fixed" })),
        ]
    );
}

#[tokio::test]
async fn people_come_from_the_team_of_the_project() {
    let members = json!([{ "identity": person("ben") }, { "identity": person("cleo") }]);
    let server = server(vec![
        said("GET _apis/projects/My%20App", json!({ "defaultTeam": { "id": "t1" } })),
        said("GET _apis/projects/My%20App/teams/t1/members?$top=100", all(members)),
        said("GET {P}/wit/tags", all(json!([{ "name": "bug" }]))),
        said("PUT {R}/pullrequests/7/reviewers/id-ben", json!({})),
        said("GET {R}/pullrequests/7/reviewers", all(json!([person("eve")]))),
        said("DELETE {R}/pullrequests/7/reviewers/id-eve", json!("")),
        said("POST {R}/pullrequests/7/labels", json!({})),
        said("DELETE {R}/pullrequests/7/labels/a%20b", json!("")),
        said("GET {R}", json!({ "id": "r1" })),
        said(
            "GET {P}/git/policy/configurations?repositoryId=r1&refName=refs%2Fheads%2Fmain",
            all(json!([{ "isEnabled": true, "isBlocking": true, "isDeleted": false }])),
        ),
    ])
    .await;
    let options = server.azure.options().await.unwrap();
    assert_eq!((options.people, options.labels), (vec!["ben".into(), "cleo".into()], vec!["bug".into()]));
    let edit = |facet, name: &str, on| PullEdit { facet, name: name.into(), on };
    for change in [
        edit(PullFacet::Reviewers, "ben", true),
        edit(PullFacet::Reviewers, "eve", false),
        edit(PullFacet::Labels, "bug", true),
        edit(PullFacet::Labels, "a b", false),
    ] {
        server.azure.edit(7, &change).await.unwrap();
    }
    let refused = server.azure.edit(7, &edit(PullFacet::Milestone, "v1", true)).await.unwrap_err();
    assert_eq!(refused.reason, Some(Reason::NotOffered));
    assert_eq!(server.changed().len(), 4);
    assert_eq!(server.azure.guard("main").await, Some(Guard { pulls_only: true }));
    assert_eq!(server.azure.guard("other").await, None);
}

fn git(folder: &Path, arguments: &[&str]) -> String {
    let name =
        ["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "-c", "commit.gpgsign=false"];
    let output =
        std::process::Command::new("git").current_dir(folder).args(name).args(arguments).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

#[tokio::test]
async fn git_compares_what_the_last_push_changed() {
    let folder = tempfile::tempdir().unwrap();
    let there = folder.path();
    git(there, &["init", "--quiet"]);
    let commits: Vec<String> = ["one\n", "two\n", "three\n"]
        .iter()
        .map(|content| {
            std::fs::write(there.join("file"), content).unwrap();
            git(there, &["add", "file"]);
            git(there, &["commit", "--quiet", "--message", "x"]);
            git(there, &["rev-parse", "HEAD"])
        })
        .collect();
    let round = |id: u64, head: &str| json!({ "id": id, "commonRefCommit": { "commitId": commits[0] }, "sourceRefCommit": { "commitId": head } });
    let rounds = all(json!([round(2, &commits[2]), round(1, &commits[1])]));
    let server = server(vec![said("GET {R}/pullrequests/7/iterations", rounds)]).await;
    let azure = Azure::through(server.base, HEADER.into(), there, "My App", "app");
    let changes = azure.diff(7).await.unwrap();
    assert!(changes.patch.contains("-one\n+three\n") && !changes.cut, "{}", changes.patch);
}

#[tokio::test]
async fn builds_are_runs_with_the_log_of_what_failed() {
    let build = json!({
        "id": 5, "buildNumber": "20261220.1", "definition": { "id": 3, "name": "ci" }, "status": "completed",
        "result": "failed", "sourceBranch": "refs/heads/fix", "sourceVersion": "abc", "reason": "individualCI",
        "queueTime": "2026-12-20T09:00:00Z", "triggerInfo": { "ci.message": "Fix it\n\nWell" },
    });
    let record = |id: &str, kind: &str, parent: &str, order: u64, result: &str| {
        json!({ "id": id, "type": kind, "parentId": parent, "name": id, "order": order, "state": "completed",
                "result": result, "startTime": format!("2026-12-20T09:0{order}:00Z"), "log": { "id": order } })
    };
    let records = json!({ "records": [
        record("push", "Task", "unit", 4, "failed"),
        record("test", "Task", "unit", 3, "failed"),
        record("fetch", "Task", "unit", 1, "succeeded"),
        record("unit", "Job", "x", 2, "failed"),
        record("lint", "Job", "x", 1, "succeeded"),
    ] });
    let server = server(vec![
        said("GET {R}", json!({ "id": "r1" })),
        said(
            "GET {P}/build/builds?repositoryId=r1&repositoryType=TfsGit&queryOrder=queueTimeDescending&$top=50",
            all(json!([build])),
        ),
        said("GET {P}/build/builds/5", build),
        said("GET {P}/build/builds/5/timeline", records),
        said("GET {P}/build/builds/5/logs/3", json!("2026-12-20T09:03:12.1234567Z ##[error]No\r\nplain line\r\n")),
        said("GET {P}/build/builds/5/logs/4", json!("2026-12-20T09:04:12.1234567Z Gone\r\n")),
        said("GET {P}/build/builds/5/logs/1", json!("fine\n")),
        said("PATCH {P}/build/builds/5?retry=true", json!({})),
        said("PATCH {P}/build/builds/5", json!({})),
        said("POST {P}/build/builds", json!({})),
    ])
    .await;
    let runs = server.azure.runs().await.unwrap();
    assert_eq!(
        (runs[0].title.as_str(), runs[0].branch.as_str(), runs[0].state),
        ("Fix it", "fix", RunState::Failed)
    );
    let run = server.azure.run(5).await.unwrap();
    assert_eq!(run.jobs.iter().map(|it| it.name.as_str()).collect::<Vec<_>>(), ["lint", "unit"]);
    let steps: Vec<_> = run.jobs[1].steps.iter().map(|it| it.0.as_str()).collect();
    assert_eq!(steps, ["fetch", "test", "push"]);
    // The build as a check has it, and each of its jobs.
    let failed = "##[error]No\nplain line\nGone";
    assert_eq!(server.azure.log(&runs[0].url).await.unwrap(), failed);
    assert_eq!(server.azure.log(&run.jobs[1].url).await.unwrap(), failed);
    assert_eq!(server.azure.log(&run.jobs[0].url).await.unwrap(), "");
    let elsewhere = "https://dev.azure.com/other/x/_build/results?buildId=5";
    assert_eq!(server.azure.log(elsewhere).await.unwrap_err().reason, Some(Reason::NoLog));
    for act in [RunAct::RerunFailed, RunAct::Cancel, RunAct::Rerun] {
        server.azure.act_on_run(5, act).await.unwrap();
    }
    assert_eq!(
        server.changed(),
        [
            ("PATCH {P}/build/builds/5?retry=true".into(), json!({})),
            ("PATCH {P}/build/builds/5".into(), json!({ "status": "cancelling" })),
            (
                "POST {P}/build/builds".into(),
                json!({ "definition": { "id": 3 }, "sourceBranch": "refs/heads/fix", "sourceVersion": "abc" })
            ),
        ]
    );
}

fn kinds() -> Value {
    let state = |name: &str, category: &str| json!({ "name": name, "category": category });
    let task = json!([state("To Do", "Proposed"), state("Doing", "InProgress"), state("Done", "Completed")]);
    let bug = json!([state("New", "Proposed"), state("Closed", "Completed"), state("Removed", "Removed")]);
    all(
        json!([{ "name": "Bug", "states": bug }, { "name": "Task", "states": task }, { "name": "Issue", "isDisabled": true }]),
    )
}

fn item(id: u64, kind: &str, state: &str, tags: &str) -> Value {
    json!({ "id": id, "fields": { "System.Title": format!("Item {id}"), "System.WorkItemType": kind,
        "System.State": state, "System.Tags": tags, "System.CreatedBy": person("anna"), "System.CommentCount": 2,
        "System.ChangedDate": "2026-12-20T09:00:00Z" } })
}

const FIELDS: &str = "errorPolicy=omit&fields=System.Id,System.Title,System.State,System.CreatedBy,System.Tags,\
                      System.ChangedDate,System.CommentCount,System.WorkItemType,System.AssignedTo,\
                      System.CreatedDate,Microsoft.VSTS.Common.ClosedDate";

#[tokio::test]
async fn work_items_are_issues() {
    let mut bug = item(12, "Bug", "New", "ui; needs help");
    bug["fields"]["Microsoft.VSTS.TCM.ReproSteps"] = "<div>It <b>crashes</b></div>".into();
    bug["relations"] = json!([
        { "rel": "System.LinkTypes.Hierarchy-Reverse", "url": "https://x/_apis/wit/workItems/9" },
        { "rel": "System.LinkTypes.Dependency-Forward", "url": "https://x/_apis/wit/workItems/14" },
        { "rel": "AttachedFile", "url": "https://x/_apis/wit/attachments/1" },
    ]);
    let comments = json!({ "comments": [
        { "text": "<p>Same &amp; worse</p>", "format": "html", "createdBy": person("ben"), "createdDate": "2026-12-20T10:00:00Z" },
        { "text": "a < b\n\n- *c*", "format": "markdown", "createdBy": person("cleo"), "createdDate": "2026-12-20T11:00:00Z" },
    ] });
    let server = server(vec![
        said("GET {P}/wit/workitemtypes", kinds()),
        said("POST {P}/wit/wiql?$top=51", json!({ "workItems": [{ "id": 12 }, { "id": 11 }, { "id": 10 }] })),
        said(
            &format!("GET {{P}}/wit/workitems?ids=12,11,10&{FIELDS}"),
            all(json!([item(11, "Task", "Doing", ""), null, item(12, "Bug", "New", "ui; needs help")])),
        ),
        said("GET {P}/wit/workitems/12?$expand=relations", bug.clone()),
        said("GET {P}/wit/workitems/12", bug),
        said("GET {P}/wit/workItems/12/comments?api-version=7.1-preview.4&$top=200&order=asc", comments),
        said(
            &format!("GET {{P}}/wit/workitems?ids=14,9&{FIELDS}"),
            all(json!([item(9, "Task", "Done", ""), item(14, "Task", "To Do", "")])),
        ),
        said("POST {P}/wit/workItems/12/comments?api-version=7.1-preview.4&format=markdown", json!({})),
        said("POST {P}/wit/workitems/$Bug", json!({ "id": 15 })),
        said("PATCH {P}/wit/workitems/12", json!({})),
    ])
    .await;
    let issues = server.azure.issues(&IssueQuery::plain(false, "it's"), 50).await.unwrap().0;
    assert_eq!(
        issues.iter().map(|it| (it.number, it.closed)).collect::<Vec<_>>(),
        [(12, false), (11, false)]
    );
    assert_eq!((issues[0].labels.join(","), issues[0].comments), ("ui,needs help".into(), 2));
    let mine = IssueQuery {
        role: Some(IssueRole::Assigned),
        labels: vec!["ui".into()],
        newest: true,
        ..IssueQuery::default()
    };
    server.azure.issues(&mine, 50).await.unwrap();
    let detail = server.azure.issue(12).await.unwrap();
    assert_eq!((detail.body.as_str(), detail.kind.as_deref()), ("It **crashes**", Some("Bug")));
    let remarks: Vec<_> = detail.remarks.iter().map(|it| it.body.as_str()).collect();
    assert_eq!(remarks, ["Same & worse", "a < b\n\n- *c*"]);
    let parent = detail.parent.unwrap();
    assert_eq!((parent.number, parent.closed, detail.blocking[0].number), (9, true, 14));
    assert_eq!(parent.url, format!("{}/My%20App/_workitems/edit/9", server.base));

    assert_eq!(
        server
            .azure
            .create_issue("New one", "Text", &["ui".into(), "new".into()], &["ben".into()])
            .await
            .unwrap(),
        15
    );
    let give = |facet, name: &str, on| IssueAct::Give { change: PullEdit { facet, name: name.into(), on } };
    for act in [
        IssueAct::Comment { body: "Hi".into() },
        IssueAct::Close { not_planned: true, duplicate: false },
        IssueAct::Close { not_planned: false, duplicate: false },
        IssueAct::Reopen,
        give(PullFacet::Labels, "ui", false),
        give(PullFacet::Assignees, "cleo", true),
        IssueAct::Describe { body: "Steps".into() },
    ] {
        server.azure.change_issue(12, &act).await.unwrap();
    }
    let set = |field: &str, value: &str| json!({ "op": "add", "path": field, "value": value });
    let state =
        |value: &str| ("PATCH {P}/wit/workitems/12".to_owned(), json!([set("/fields/System.State", value)]));
    let question = "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project AND [System.State] NOT IN \
                    ('Closed', 'Done', 'Removed') AND [System.Title] CONTAINS 'it''s' ORDER BY [System.ChangedDate] DESC";
    let mine = "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project AND [System.AssignedTo] = @me \
                AND [System.Tags] CONTAINS 'ui' ORDER BY [System.CreatedDate] DESC";
    let change = |changes: Value| ("PATCH {P}/wit/workitems/12".to_owned(), changes);
    assert_eq!(
        server.changed(),
        [
            ("POST {P}/wit/wiql?$top=51".into(), json!({ "query": question })),
            ("POST {P}/wit/wiql?$top=51".into(), json!({ "query": mine })),
            (
                "POST {P}/wit/workitems/$Bug".into(),
                json!([
                    set("/fields/System.Title", "New one"),
                    set("/fields/System.Description", "Text"),
                    set("/multilineFieldsFormat/System.Description", "Markdown"),
                    set("/fields/System.Tags", "ui; new"),
                    set("/fields/System.AssignedTo", "ben"),
                ])
            ),
            (
                "POST {P}/wit/workItems/12/comments?api-version=7.1-preview.4&format=markdown".into(),
                json!({ "text": "Hi" })
            ),
            state("Removed"),
            state("Closed"),
            state("New"),
            change(json!([set("/fields/System.Tags", "needs help")])),
            change(json!([set("/fields/System.AssignedTo", "cleo")])),
            change(json!([
                set("/fields/Microsoft.VSTS.TCM.ReproSteps", "Steps"),
                set("/multilineFieldsFormat/Microsoft.VSTS.TCM.ReproSteps", "Markdown"),
            ])),
        ]
    );
}

#[tokio::test]
async fn what_the_server_says_is_told() {
    let server = server(Vec::new()).await;
    let failure = server.azure.ready(7).await.unwrap_err();
    assert!(failure.message.contains("nothing at PATCH"), "{failure:?}");
    assert_eq!(server.azure.releases().await.unwrap_err().reason, Some(Reason::NotOffered));
}

#[tokio::test]
async fn it_is_abandoned_renamed_and_taken_up_again() {
    let stand = server(vec![said("PATCH {R}/pullrequests/7", json!({}))]).await;
    let act = async |act| stand.azure.act_on_pull(7, &act).await;
    act(PullAct::Close { body: String::new() }).await.unwrap();
    act(PullAct::Reopen { body: String::new() }).await.unwrap();
    act(PullAct::Rename { title: " Better ".into() }).await.unwrap();
    assert_eq!(act(PullAct::DeleteBranch).await.unwrap_err().reason, Some(Reason::NotOffered));
    let changed: Vec<_> = stand.changed().into_iter().map(|it| it.1).collect();
    assert_eq!(
        changed,
        [json!({ "status": "abandoned" }), json!({ "status": "active" }), json!({ "title": "Better" })]
    );
}

#[tokio::test]
async fn a_repository_is_made_in_a_project() {
    let made = json!({
        "name": "app", "project": { "name": "My App" }, "webUrl": "https://dev.azure.com/work/My%20App/_git/app",
        "sshUrl": "git@ssh.dev.azure.com:v3/work/My%20App/app",
        "remoteUrl": "https://work@dev.azure.com/work/My%20App/_git/app",
    });
    let stand = server(vec![said("POST {P}/git/repositories", made)]).await;
    let made = stand.azure.make().await.unwrap();
    assert_eq!(stand.changed(), [("POST {P}/git/repositories".into(), json!({ "name": "app" }))]);
    assert_eq!(
        (made.name.as_str(), made.ssh.as_str()),
        ("My App/app", "git@ssh.dev.azure.com:v3/work/My%20App/app")
    );
    assert!(made.page.ends_with("/_git/app") && made.https.starts_with("https://work@"));
}
