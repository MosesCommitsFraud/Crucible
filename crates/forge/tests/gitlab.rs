//! What is asked of GitLab, with a stand-in for `glab`.

#![allow(clippy::unwrap_used)]

use crucible_forge::{Forge, GitLab, Remote};
use crucible_proto::{
    CheckState, Checks, Discussing, IssueAct, IssueQuery, IssueRole, LineRemark, MergeAct, MergeState,
    Merging, PullAct, PullEdit, PullFacet, PullQuery, PullRole, PullState, PullTraits, Reason, ReleaseDraft,
    Reviewed, RunAct, RunState, Verdict,
};
use serde_json::{Value, json};
use tempfile::TempDir;

struct Server {
    folder: TempDir,
    gitlab: GitLab,
}

/// The project's own address.
const P: &str = "projects/team%2Fapp";

fn server(answers: Value) -> Server {
    server_at("gitlab.work.org", answers)
}

fn server_at(host: &str, answers: Value) -> Server {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("answers.json"), answers.to_string()).unwrap();
    let remote = Remote::read(&format!("git@{host}:team/app.git")).unwrap();
    let gitlab = GitLab::through(env!("CARGO_BIN_EXE_fake-forge").into(), folder.path(), &remote);
    Server { folder, gitlab }
}

fn said(asked: &str, said: Value) -> Value {
    json!({ "asked": asked.replace("{P}", P), "said": said })
}

impl Server {
    /// What changed something: how, where and with what.
    fn changed(&self) -> Vec<(String, Value)> {
        let asked = std::fs::read_to_string(self.folder.path().join("asked.jsonl")).unwrap_or_default();
        let asked = asked.lines().map(|it| serde_json::from_str::<Value>(it).unwrap());
        asked
            .inspect(|it| assert_eq!(it["host"], "gitlab.work.org"))
            .map(|it| (it["asked"].as_str().unwrap().replace(P, "{P}"), it["body"].clone()))
            .filter(|it| !it.0.starts_with("GET"))
            .collect()
    }
}

fn node(number: u64, state: &str) -> Value {
    json!({
        "iid": number.to_string(), "title": "Fix it", "state": state, "draft": false, "sourceBranch": "fix",
        "sourceProjectId": 1, "targetProjectId": 1,
        "webUrl": format!("https://gitlab.work.org/team/app/-/merge_requests/{number}"),
        "targetBranch": "main", "diffHeadSha": "abc", "conflicts": false, "author": { "username": "anna" },
        "updatedAt": "2026-12-20T09:03:12Z", "mergedAt": null, "approved": true,
        "approvedBy": { "nodes": [{ "username": "ben" }] }, "reviewers": { "nodes": [] },
        "headPipeline": { "status": "RUNNING" },
    })
}

#[tokio::test]
async fn the_open_one_of_a_branch_comes_first_and_counts_its_jobs() {
    // A fork has a branch of that name too.
    let mut theirs = node(8, "opened");
    theirs["sourceProjectId"] = 2.into();
    let all = json!({ "data": { "project": { "mergeRequests": { "nodes": [node(9, "closed"), theirs, node(7, "opened")] } } } });
    let count = |it: u64| json!({ "count": it });
    let jobs = json!({ "passed": count(3), "failed": count(1), "all": count(6) });
    let jobs = json!({ "data": { "project": { "mergeRequest": { "headPipeline": jobs } } } });
    let lines = json!({ "iid": "7", "diffStatsSummary": { "additions": 12, "deletions": 3 } });
    let lines = json!({ "data": { "project": { "mergeRequests": { "nodes": [lines] } } } });
    let server = server(json!([
        { "asked": "POST graphql", "with": "sourceBranches", "said": all },
        { "asked": "POST graphql", "with": "headPipeline", "said": jobs },
        { "asked": "POST graphql", "with": "diffStatsSummary", "said": lines },
    ]));
    let pull = server.gitlab.pull("fix").await.unwrap().unwrap();
    assert_eq!((pull.number, pull.state, pull.head.as_str()), (7, PullState::Open, "abc"));
    assert_eq!(pull.checks, Checks { passed: 3, failed: 1, pending: 2 });
    assert_eq!((pull.added, pull.removed, pull.review), (12, 3, Some(Reviewed::Approved)));
    assert_eq!(server.changed()[0].1["variables"], json!({ "path": "team/app", "branch": "fix" }));
}

#[tokio::test]
async fn a_branch_without_one_and_a_project_nobody_may_see_differ() {
    let none = json!({ "data": { "project": { "mergeRequests": { "nodes": [] } } } });
    let empty = server(json!([{ "asked": "POST graphql", "said": none }]));
    assert_eq!(empty.gitlab.pull("fix").await.unwrap(), None);
    let refused = json!({ "errors": [{ "message": "Field 'x' doesn't exist" }] });
    let server = server(json!([{ "asked": "POST graphql", "said": refused }]));
    assert!(server.gitlab.pull("fix").await.unwrap_err().message.contains("doesn't exist"));
}

#[tokio::test]
async fn the_own_ones_are_not_those_of_everybody() {
    // Another server, as the name is remembered for the usual one.
    let server =
        server_at("silent.work.org", json!([{ "asked": format!("GET {P}/merge_requests"), "said": [] }]));
    for traits in [None, Some("@me".to_owned())] {
        let role = traits.is_none().then_some(PullRole::Author);
        let traits = PullTraits { author: traits, ..PullTraits::default() };
        let mine = PullQuery { role, traits, ..PullQuery::default() };
        assert_eq!(server.gitlab.pulls(&mine, 10).await.unwrap_err().reason, Some(Reason::NotOffered));
    }
}

#[tokio::test]
async fn a_list_is_narrowed_by_the_server_and_says_what_the_user_has_to_do() {
    let mut mine = node(7, "opened");
    mine["author"]["username"] = "me".into();
    mine["createdAt"] = "2026-12-19T09:03:12Z".into();
    mine["labels"] = json!({ "nodes": [{ "title": "bug", "color": "#d73a4a", "description": null }] });
    let mut theirs = node(8, "opened");
    let waits = json!({ "reviewState": "UNREVIEWED" });
    theirs["reviewers"]["nodes"] = json!([{ "username": "me", "mergeRequestInteraction": waits }]);
    let all = json!({ "visibility": "private", "mergeRequests": { "nodes": [mine, theirs] } });
    let all = json!({ "data": { "project": all } });
    let row =
        |number: u64, day: u64| json!({ "iid": number, "updated_at": format!("2026-12-{day}T09:00:00Z") });
    let wanted = "GET {P}/merge_requests?state=opened&search=dark&in=title%2Cdescription&scope=all&\
                  author_username=me&wip=no&labels=bug&not%5Blabels%5D=old&order_by=updated_at&per_page=100&page=1";
    let server = server(json!([
        said("GET user", json!({ "username": "me" })),
        said(wanted, json!([row(9, 21), row(8, 20), row(7, 19)])),
        { "asked": "POST graphql", "with": "visibility", "said": all },
    ]));
    let traits = PullTraits {
        draft: Some(false),
        author: Some("@me".into()),
        labels: vec![vec!["bug".into()], vec!["ui".into(), "api".into()]],
        without: vec!["old".into()],
        ..PullTraits::default()
    };
    let query = PullQuery { words: "dark".into(), traits, ..PullQuery::open() };
    let (pulls, more) = server.gitlab.pulls(&query, 2).await.unwrap();
    assert!(more, "a third fits");
    let told: Vec<_> = pulls.iter().map(|it| (it.number, it.mine, it.asked, it.private)).collect();
    assert_eq!(told, [(7, true, false, true), (8, false, true, true)]);
    assert_eq!((pulls[0].labels[0].name.as_str(), pulls[0].labels[0].color), ("bug", Some(0xd7_3a_4a)));
    assert_eq!(server.changed()[0].1["variables"]["numbers"], json!(["9", "8"]));
}

fn merge_request() -> Value {
    json!({
        "iid": 7, "title": "Draft: Fix it", "description": "Why", "labels": ["bug"], "milestone": { "title": "v1" },
        "reviewers": [{ "id": 3, "username": "ben" }], "assignees": [{ "id": 4, "username": "cleo" }],
        "detailed_merge_status": "not_approved", "has_conflicts": false, "user": { "can_merge": true },
        "source_project_id": 1, "target_project_id": 1, "force_remove_source_branch": true,
        "head_pipeline": { "id": 50, "project_id": 1, "status": "failed" },
        "diff_refs": { "base_sha": "b", "head_sha": "h", "start_sha": "s" },
    })
}

fn talks() -> Value {
    let note = |id: u64, body: &str, system: bool| {
        json!({ "id": id, "body": body, "system": system, "author": { "username": "ben" },
                "created_at": format!("2026-12-20T09:00:0{id}Z"), "resolvable": true, "resolved": false })
    };
    let mut first = note(1, "Why this?", false);
    first["position"] = json!({ "new_path": "a.rs", "old_path": "a.rs", "new_line": 12, "old_line": null });
    json!([
        { "id": "t1", "notes": [first, note(3, "Because", false)] },
        { "id": "t2", "notes": [note(2, "Looks good", false)] },
        { "id": "t3", "notes": [note(4, "added 1 commit", true)] },
    ])
}

#[tokio::test]
async fn a_merge_request_tells_its_talks_its_jobs_and_what_stops_it() {
    let job = |name: &str, status: &str, may_fail: bool| {
        json!({ "name": name, "stage": "test", "status": status, "allow_failure": may_fail,
                "web_url": "https://gitlab.work.org/team/app/-/jobs/1" })
    };
    let approvals =
        json!({ "approved_by": [{ "user": { "username": "dora" } }], "updated_at": "2026-12-20T10:00:00Z" });
    let server = server(json!([
        said("GET {P}/merge_requests/7", merge_request()),
        said("GET {P}/merge_requests/7/discussions?per_page=100", talks()),
        said("GET {P}/merge_requests/7/approvals", approvals),
        said("GET {P}", json!({ "merge_method": "ff", "squash_option": "default_on" })),
        said(
            "GET projects/1/pipelines/50/jobs?per_page=100",
            json!([job("lint", "failed", true), job("unit", "failed", false), job("slow", "running", false)])
        ),
    ]));
    let detail = server.gitlab.pull_detail(7).await.unwrap();
    assert_eq!((detail.body.as_str(), detail.milestone.as_deref()), ("Why", Some("v1")));
    assert_eq!(
        (&detail.reviewers[0], &detail.assignees[0], &detail.labels[0]),
        (&"ben".into(), &"cleo".into(), &"bug".into())
    );
    let checks: Vec<_> = detail.checks.iter().map(|it| (it.name.as_str(), it.state)).collect();
    use CheckState::*;
    assert_eq!(checks, [("test / unit", Failed), ("test / slow", Pending), ("test / lint", Passed)]);
    let remarks: Vec<_> = detail.remarks.iter().map(|it| (it.body.as_str(), it.on.is_some())).collect();
    assert_eq!(remarks, [("Why this?", true), ("Looks good", false), ("Because", true), ("", false)]);
    assert_eq!(detail.remarks[3].review, Some(Reviewed::Approved));
    let talk = &detail.discussions[0];
    assert_eq!((talk.id.as_str(), talk.path.as_str(), talk.line, talk.settled), ("7/t1", "a.rs", 12, false));
    let merge = detail.merge.unwrap();
    assert_eq!((merge.state, merge.ways), (MergeState::Blocked, vec![Merging::Squash, Merging::Rebase]));
    assert!(merge.can_auto && merge.deletes_branch && !merge.foreign && merge.auto.is_none());
}

#[tokio::test]
async fn it_is_merged_only_as_it_was_seen() {
    let path = "PUT {P}/merge_requests/7/merge";
    let server = server(json!([
        said(path, json!({ "state": "merged" })),
        said("GET {P}/merge_requests/7", merge_request()),
        said("PUT {P}/merge_requests/7", json!({})),
        said("PUT {P}/merge_requests/7/rebase", json!({ "rebase_in_progress": true })),
        said("POST {P}/merge_requests/7/cancel_merge_when_pipeline_succeeds", json!({})),
        said(
            "POST graphql",
            json!({ "data": { "project": { "mergeRequest": {
            "title": "Fix it",
            "defaultMergeCommitMessage": "Merge branch 'fix' into 'main'",
            "defaultSquashCommitMessage": "Fix it\n\nCo-authored-by: Claude <noreply@anthropic.com>\n\
                Co-authored-by: Anna <anna@example.org>",
        } } } })
        ),
    ]));
    let merge = async |act| server.gitlab.merge(7, "abc", act, true).await.unwrap();
    merge(MergeAct::Merge { how: Merging::Squash, delete: true }).await;
    merge(MergeAct::Auto(Merging::Merge)).await;
    merge(MergeAct::Update).await;
    merge(MergeAct::StopAuto).await;
    server.gitlab.ready(7).await.unwrap();
    let changed: Vec<_> = server.changed().into_iter().filter(|it| it.0 != "POST graphql").collect();
    assert_eq!(
        changed[0],
        (
            path.into(),
            json!({ "sha": "abc", "squash": true, "should_remove_source_branch": true,
            "squash_commit_message": "Fix it\n\nCo-authored-by: Anna <anna@example.org>" })
        )
    );
    assert_eq!((&changed[1].1["auto_merge"], &changed[1].1["squash"]), (&json!(true), &json!(false)));
    assert!(changed[2].0.ends_with("/rebase") && changed[3].0.contains("/cancel_merge"));
    assert_eq!(changed[4].1, json!({ "title": "Fix it" }));
}

#[tokio::test]
async fn people_are_given_by_their_numbers() {
    let server = server(json!([
        said("GET {P}/merge_requests/7", merge_request()),
        said("GET users?username=dora", json!([{ "id": 9, "username": "dora" }])),
        said("GET {P}/milestones?title=v%202&include_ancestors=true", json!([{ "id": 5, "title": "v 2" }])),
        said("PUT {P}/merge_requests/7", json!({})),
    ]));
    let edit =
        async |facet, name: &str, on| server.gitlab.edit(7, &PullEdit { facet, name: name.into(), on }).await;
    edit(PullFacet::Reviewers, "dora", true).await.unwrap();
    edit(PullFacet::Assignees, "cleo", false).await.unwrap();
    edit(PullFacet::Labels, "bug", false).await.unwrap();
    edit(PullFacet::Milestone, "v 2", true).await.unwrap();
    edit(PullFacet::Milestone, "", false).await.unwrap();
    assert!(edit(PullFacet::Labels, "a,b", true).await.is_err());
    let changed: Vec<_> = server.changed().into_iter().map(|it| it.1).collect();
    assert_eq!(
        changed,
        [
            json!({ "reviewer_ids": [3, 9] }),
            json!({ "assignee_ids": [] }),
            json!({ "remove_labels": "bug" }),
            json!({ "milestone_id": 5 }),
            json!({ "milestone_id": 0 }),
        ]
    );
}

const PATCH: &str = "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -1,2 +1,3 @@\n one\n+two\n three\n";

#[tokio::test]
async fn a_review_is_sent_in_parts_and_approves_last() {
    let server = server(json!([
        said("GET {P}/merge_requests/7", merge_request()),
        said("GET {P}/merge_requests/7/raw_diffs", json!(PATCH)),
        said("POST {P}/merge_requests/7/discussions", json!({})),
        said("POST {P}/merge_requests/7/notes", json!({})),
        said("POST {P}/merge_requests/7/approve", json!({})),
    ]));
    let at = |from, to| LineRemark { path: "a.rs".into(), removed: false, from, to, text: "Hm".into() };
    let review = async |head: &str, remarks: &[LineRemark]| {
        server.gitlab.review(7, head, Verdict::Approve, "Fine", remarks).await
    };
    // Somebody pushed since, or the line is not there: nothing is sent.
    assert_eq!(review("old", &[]).await.unwrap_err().reason, Some(Reason::PullMoved));
    assert_eq!(review("h", &[at(2, 2), at(40, 40)]).await.unwrap_err().reason, Some(Reason::PullMoved));
    assert!(server.changed().is_empty());

    review("h", &[at(2, 2), at(1, 3)]).await.unwrap();
    let changed = server.changed();
    let ways: Vec<_> = changed.iter().map(|it| it.0.rsplit('/').next().unwrap()).collect();
    assert_eq!(ways, ["discussions", "discussions", "notes", "approve"]);
    let place = &changed[0].1["position"];
    assert_eq!(
        (&place["new_line"], place.get("old_line"), &place["head_sha"]),
        (&json!(2), None, &json!("h"))
    );
    let place = &changed[1].1["position"];
    assert_eq!((&place["new_line"], &place["old_line"]), (&json!(3), &json!(2)));
    assert_eq!((&changed[1].1["body"], &changed[3].1["sha"]), (&json!("L1-L3: Hm"), &json!("h")));
}

#[tokio::test]
async fn talks_are_answered_and_settled() {
    let server = server(json!([
        said("POST {P}/merge_requests/7/discussions/t1/notes", json!({})),
        said("PUT {P}/merge_requests/7/discussions/t1", json!({})),
    ]));
    server.gitlab.discuss("7/t1", &Discussing::Answer("Done".into())).await.unwrap();
    server.gitlab.discuss("7/t1", &Discussing::Settle).await.unwrap();
    assert!(server.gitlab.discuss("t1", &Discussing::Settle).await.is_err());
    let changed: Vec<_> = server.changed().into_iter().map(|it| it.1).collect();
    assert_eq!(changed, [json!({ "body": "Done" }), json!({ "resolved": true })]);
}

#[tokio::test]
async fn changes_come_from_old_versions_too() {
    let change = json!({ "old_path": "a.rs", "new_path": "a.rs", "diff": "@@ -1 +1 @@\n-a\n+b\n" });
    let old = server(json!([said(
        "GET {P}/merge_requests/7/changes?access_raw_diffs=true",
        json!({ "changes": [change] })
    )]));
    let patch = old.gitlab.diff(7).await.unwrap().patch;
    assert_eq!(patch, "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -1 +1 @@\n-a\n+b\n");
}

#[tokio::test]
async fn a_branch_says_who_may_push() {
    let branch = |protected, can_push| json!({ "protected": protected, "can_push": can_push });
    let server = server(json!([
        said("GET {P}/repository/branches/main", branch(true, false)),
        said("GET {P}/repository/branches/release%2F1", branch(true, true)),
        said("GET {P}/repository/branches/mine", branch(false, true)),
    ]));
    assert!(server.gitlab.guard("main").await.unwrap().pulls_only);
    assert!(!server.gitlab.guard("release/1").await.unwrap().pulls_only);
    assert_eq!(server.gitlab.guard("mine").await, None);
    assert_eq!(server.gitlab.guard("gone").await, None);
}

#[tokio::test]
async fn a_job_has_a_log() {
    let trace = "2026-12-20T09:03:12.250000Z 00O \u{1b}[0Ksection_start:1:prepare\r\u{1b}[0K\u{1b}[36mPreparing\u{1b}[0m\n\
                 2026-12-20T09:03:13.250000Z 01O $ make\nerror: no\nsection_end:2:prepare\r\u{1b}[0K\n";
    let server = server(json!([said("GET projects/other%2Fapp/jobs/11/trace", json!(trace))]));
    let log = server.gitlab.log("https://gitlab.work.org/other/app/-/jobs/11").await.unwrap();
    assert_eq!(log, "Preparing\n$ make\nerror: no");
    let elsewhere = server.gitlab.log("https://ci.example.com/other/app/-/jobs/11").await;
    assert_eq!(elsewhere.unwrap_err().reason, Some(Reason::NoLog));
}

#[tokio::test]
async fn issues_are_read_and_changed() {
    let issue = json!({ "iid": 3, "title": "Crash", "state": "closed", "author": { "username": "anna" }, "labels": ["bug"],
        "user_notes_count": 2, "updated_at": "2026-12-20T09:00:00.000Z", "web_url": "https://gitlab.work.org/i/3",
        "description": "It crashes", "issue_type": "incident" });
    let note = |body: &str, system| json!({ "body": body, "system": system, "author": { "username": "ben" }, "created_at": "2026-12-20T09:00:00Z" });
    let request = |number: u64, state: &str| {
        json!({ "iid": number, "title": "Fix", "state": state, "references": { "full": "team/app!6" },
        "web_url": format!("https://gitlab.work.org/r/{number}") })
    };
    let link = json!({ "iid": 4, "title": "First", "state": "opened", "link_type": "is_blocked_by", "references": { "full": "team/lib#4" } });
    let server = server(json!([
        said(
            "GET {P}/issues?scope=all&state=closed&order_by=updated_at&sort=desc&per_page=51&with_labels_details=true&search=a%20b",
            json!([issue])
        ),
        said("GET {P}/issues/3", issue),
        said(
            "GET {P}/issues/3/notes?sort=asc&per_page=100",
            json!([note("closed", true), note("Same here", false)])
        ),
        said("GET {P}/issues/3/links", json!([link])),
        said("GET {P}/issues/3/related_merge_requests", json!([request(5, "opened"), request(6, "merged")])),
        said("GET {P}/issues/3/closed_by", json!([request(6, "merged")])),
        said("GET user", json!({ "username": "me" })),
        said("GET users?username=ben", json!([{ "id": 21 }])),
        said(
            "GET {P}/issues?scope=all&state=all&order_by=created_at&sort=desc&per_page=2&with_labels_details=true&\
             labels=bug%2Cui&author_username=me&assignee_username=ben",
            json!([
                { "iid": 4, "labels": [{ "name": "bug", "color": "#d73a4a" }], "assignees": [{ "username": "ben" }] },
                { "iid": 2 },
            ])
        ),
        said("POST {P}/issues", json!({ "iid": 8 })),
        said("PUT {P}/issues/3", json!({})),
    ]));
    let listed = server.gitlab.issues(&IssueQuery::plain(true, " a b "), 50).await.unwrap().0;
    assert_eq!((listed[0].number, listed[0].closed, listed[0].comments), (3, true, 2));
    let mine = IssueQuery {
        role: Some(IssueRole::Author),
        labels: vec!["bug".into(), "ui".into()],
        assignee: Some("ben".into()),
        newest: true,
        ..IssueQuery::default()
    };
    let (listed, more) = server.gitlab.issues(&mine, 1).await.unwrap();
    assert_eq!((listed.len(), more, listed[0].tags[0].color), (1, true, Some(0xd7_3a_4a)));
    assert_eq!(listed[0].assignees, ["ben"]);
    let detail = server.gitlab.issue(3).await.unwrap();
    let pulls: Vec<_> = detail.pulls.iter().map(|it| (it.number, it.state, it.closes)).collect();
    assert_eq!(pulls, [(6, PullState::Merged, true), (5, PullState::Open, false)]);
    assert_eq!(
        (detail.body.as_str(), detail.kind.as_deref(), detail.remarks.len()),
        ("It crashes", Some("incident"), 1)
    );
    assert_eq!((detail.blocked_by[0].number, detail.blocked_by[0].repository.as_str()), (4, "team/lib"));
    assert_eq!(server.gitlab.create_issue("New", "Text", &["bug".into()], &["ben".into()]).await.unwrap(), 8);
    let give = |facet, name: &str, on| IssueAct::Give { change: PullEdit { facet, name: name.into(), on } };
    for act in [
        IssueAct::Reopen,
        give(PullFacet::Labels, "bug", false),
        give(PullFacet::Assignees, "ben", true),
        IssueAct::Describe { body: "Steps".into() },
    ] {
        server.gitlab.change_issue(3, &act).await.unwrap();
    }
    let changed: Vec<_> = server.changed().into_iter().map(|it| it.1).collect();
    assert_eq!(
        changed,
        [
            json!({ "title": "New", "description": "Text", "labels": "bug", "assignee_ids": [21] }),
            json!({ "state_event": "reopen" }),
            json!({ "remove_labels": "bug" }),
            json!({ "assignee_ids": [21] }),
            json!({ "description": "Steps" }),
        ]
    );
}

#[tokio::test]
async fn pipelines_are_runs() {
    let pipeline = |id: u64, status: &str, branch: &str| {
        json!({ "id": id, "status": status, "ref": branch, "sha": "0123456789", "source": "push",
        "created_at": "2026-12-20T09:00:00Z", "web_url": "https://gitlab.work.org/p" })
    };
    let job = |name: &str| json!({ "name": name, "stage": "test", "status": "success", "web_url": "https://gitlab.work.org/j" });
    let server = server(json!([
        said(
            "GET {P}/pipelines?per_page=50",
            json!([pipeline(2, "manual", "main"), pipeline(1, "failed", "main")])
        ),
        said("GET {P}/pipelines/1/jobs?per_page=100", json!([job("second"), job("first")])),
        said("GET {P}/pipelines/1", pipeline(1, "failed", "main")),
        said("GET {P}/pipelines/2", pipeline(2, "manual", "refs/merge-requests/7/head")),
        said("POST {P}/pipeline", json!({ "id": 3 })),
        said("POST {P}/pipelines/1/retry", json!({})),
    ]));
    let runs = server.gitlab.runs().await.unwrap();
    let states: Vec<_> = runs.iter().map(|it| it.state).collect();
    assert_eq!(
        (states.as_slice(), runs[0].title.as_str()),
        ([RunState::Waiting, RunState::Failed].as_slice(), "01234567")
    );
    assert_eq!(server.gitlab.run(1).await.unwrap().jobs[0].name, "test / first");
    server.gitlab.act_on_run(1, RunAct::RerunFailed).await.unwrap();
    server.gitlab.act_on_run(1, RunAct::Rerun).await.unwrap();
    let refused = server.gitlab.act_on_run(2, RunAct::Rerun).await.unwrap_err();
    assert_eq!(refused.reason, Some(Reason::NotOffered));
    assert_eq!(server.changed()[1].1, json!({ "ref": "main" }));
}

#[tokio::test]
async fn releases_have_neither_drafts_nor_previews() {
    let release = |tag: &str, soon| json!({ "tag_name": tag, "name": tag, "released_at": "2026-12-20T09:00:00Z", "upcoming_release": soon });
    let server = server(json!([
        said(
            "GET {P}/releases?per_page=50",
            json!([release("v3", true), release("v2", false), release("v1", false)])
        ),
        said("GET {P}", json!({ "default_branch": "main" })),
        said("POST {P}/releases", json!({})),
        said("PUT {P}/releases/v2", json!({})),
    ]));
    let latest: Vec<_> = server.gitlab.releases().await.unwrap().iter().map(|it| it.latest).collect();
    assert_eq!(latest, [false, true, false]);
    let draft =
        ReleaseDraft { tag: "v2".into(), name: "Two".into(), body: "News".into(), ..ReleaseDraft::default() };
    server.gitlab.save_release(None, &draft).await.unwrap();
    server.gitlab.save_release(Some("v2"), &draft).await.unwrap();
    let hidden = ReleaseDraft { draft: true, ..draft };
    assert_eq!(server.gitlab.save_release(None, &hidden).await.unwrap_err().reason, Some(Reason::NotOffered));
    let changed: Vec<_> = server.changed().into_iter().map(|it| it.1).collect();
    assert_eq!(changed[0], json!({ "name": "Two", "description": "News", "tag_name": "v2", "ref": "main" }));
    assert_eq!(changed[1], json!({ "name": "Two", "description": "News" }));
}

#[tokio::test]
async fn without_the_program_it_says_what_is_missing() {
    let folder = tempfile::tempdir().unwrap();
    let remote = Remote::read("git@gitlab.com:team/app.git").unwrap();
    let gitlab = GitLab::through("no-such-program-here".into(), folder.path(), &remote);
    assert_eq!(gitlab.runs().await.unwrap_err().reason, Some(Reason::NoGitlabProgram));
}

#[tokio::test]
async fn a_project_says_itself_which_server_it_is_on() {
    let folder = tempfile::tempdir().unwrap();
    let git = |arguments: &[&str]| {
        let done = std::process::Command::new("git").args(arguments).current_dir(folder.path()).status();
        assert!(done.unwrap().success());
    };
    git(&["init", "--quiet"]);
    assert!(Forge::of(folder.path()).await.is_none());
    git(&["remote", "add", "origin", "git@gitlab.work.org:team/app.git"]);
    assert!(matches!(Forge::of(folder.path()).await, Some(Forge::GitLab(_))));
    // `gh` answers for these.
    for address in ["https://github.com/team/app.git", "../elsewhere"] {
        git(&["remote", "set-url", "origin", address]);
        assert!(Forge::of(folder.path()).await.is_none(), "{address}");
    }
}

#[tokio::test]
async fn commits_and_what_one_may_do_are_told() {
    let commit = |id: &str| json!({ "id": id, "title": "Fix it", "author_name": "Ben", "committed_date": "2026-12-20T09:03:12Z" });
    let mut request = merge_request();
    request["state"] = "opened".into();
    request["changes_count"] = "1000+".into();
    request["web_url"] = "https://gitlab.work.org/team/app/-/merge_requests/7".into();
    let settings =
        json!({ "permissions": { "project_access": null, "group_access": { "access_level": 30 } } });
    let change = json!({ "old_path": "a.rs", "new_path": "a.rs", "diff": "@@ -1 +1 @@\n-a\n+b\n" });
    let mut talks = talks();
    talks[0]["notes"][0]["author"]["username"] = "me".into();
    let server = server(json!([
        // The same name as in every test here, because it is remembered for the server.
        said("GET user", json!({ "username": "me" })),
        said("GET {P}/merge_requests/7", request),
        said("GET {P}/merge_requests/7/discussions?per_page=100", talks),
        // The newest comes first.
        said("GET {P}/merge_requests/7/commits?per_page=100", json!([commit("c2"), commit("c1")])),
        said("GET {P}", settings),
        said("GET {P}/repository/commits/c1/diff?per_page=100", json!([change])),
    ]));
    let detail = server.gitlab.pull_detail(7).await.unwrap();
    let ids: Vec<_> = detail.commits.iter().map(|it| it.id.as_str()).collect();
    assert_eq!((ids, detail.files), (vec!["c1", "c2"], 1000));
    let can = detail.can;
    assert!(can.close && can.edit && can.rerun && can.commits && !can.reopen && !can.delete_branch);
    let [own, theirs] = &detail.discussions[0].remarks[..] else { panic!("not two") };
    assert!(
        own.can_edit && !theirs.can_edit && own.url.as_ref().unwrap().ends_with("/merge_requests/7#note_1")
    );
    assert!(server.gitlab.commit_diff("c1").await.unwrap().patch.ends_with("-a\n+b\n"));
}

#[tokio::test]
async fn it_is_closed_renamed_and_run_again() {
    let server = server(json!([
        said("GET {P}/merge_requests/7", merge_request()),
        said("PUT {P}/merge_requests/7", json!({})),
        said("POST {P}/merge_requests/7/notes", json!({})),
        said("PUT {P}/merge_requests/7/notes/3", json!({})),
        said("POST {P}/jobs/61/retry", json!({})),
    ]));
    let folder = server.folder.path();
    let remote = Remote::read("git@gitlab.work.org:team/app.git").unwrap();
    let forge = Forge::GitLab(GitLab::through(env!("CARGO_BIN_EXE_fake-forge").into(), folder, &remote));
    let act = async |act| forge.act_on_pull(7, &act).await;
    act(PullAct::Close { body: "Not now".into() }).await.unwrap();
    act(PullAct::Reopen { body: String::new() }).await.unwrap();
    act(PullAct::Draft).await.unwrap();
    act(PullAct::Reword { remark: "3".into(), body: "Better".into() }).await.unwrap();
    let url = "https://gitlab.work.org/team/app/-/jobs/61";
    act(PullAct::Rerun { url: url.into() }).await.unwrap();
    assert!(act(PullAct::Rename { title: " ".into() }).await.is_err());
    let changed = server.changed();
    let told: Vec<_> = changed.iter().map(|it| (it.0.split("}/").nth(1).unwrap(), &it.1)).collect();
    assert_eq!(
        told,
        [
            ("merge_requests/7/notes", &json!({ "body": "Not now" })),
            ("merge_requests/7", &json!({ "state_event": "close" })),
            ("merge_requests/7", &json!({ "state_event": "reopen" })),
            ("merge_requests/7", &json!({ "title": "Draft: Fix it" })),
            ("merge_requests/7/notes/3", &json!({ "body": "Better" })),
            ("jobs/61/retry", &Value::Null),
        ]
    );
}

#[tokio::test]
async fn a_project_is_made_in_the_group_it_is_named_after() {
    let project = json!({
        "path_with_namespace": "team/app", "web_url": "https://gitlab.work.org/team/app",
        "ssh_url_to_repo": "git@gitlab.work.org:team/app.git",
        "http_url_to_repo": "https://gitlab.work.org/team/app.git",
    });
    let server =
        server(json!([said("GET namespaces/team", json!({ "id": 12 })), said("POST projects", project)]));
    let made = server.gitlab.make(true).await.unwrap();
    assert_eq!((made.name.as_str(), made.ssh.as_str()), ("team/app", "git@gitlab.work.org:team/app.git"));
    let asked = json!({ "name": "app", "path": "app", "namespace_id": 12, "visibility": "private" });
    assert_eq!(server.changed(), [("POST projects".to_owned(), asked)]);
}
