//! What is asked of Forgejo, with a stand-in for `gt`.

#![allow(clippy::unwrap_used)]

use crucible_forge::{Forge, Forgejo, Remote, SignIn, Who};
use crucible_proto::{
    CheckState, Checks, IssueAct, IssueQuery, IssueRole, LineRemark, MergeAct, MergeState, Merging, PullAct,
    PullEdit, PullFacet, PullQuery, PullRole, PullState, PullWhich, Reason, ReleaseDraft, Reviewed, RunAct,
    RunState, Verdict,
};
use serde_json::{Value, json};
use tempfile::TempDir;

struct Server {
    folder: TempDir,
    forgejo: Forgejo,
}

fn server(answers: Value) -> Server {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("answers.json"), answers.to_string()).unwrap();
    let remote = Remote::read("https://work.org/git/team/app.git").unwrap();
    let who = Who::Gt { program: env!("CARGO_BIN_EXE_fake-forge").into(), user: "anna".into() };
    let sign_in = SignIn { base: "https://work.org/git".into(), who };
    Server { forgejo: Forgejo::new(folder.path(), &remote, Some(sign_in)), folder }
}

/// `{P}` is the project's own address.
fn said(asked: &str, said: Value) -> Value {
    json!({ "asked": asked.replace("{P}", "repos/team/app"), "said": said })
}

impl Server {
    /// What changed something: how, where and with what.
    fn changed(&self) -> Vec<(String, Value)> {
        let asked = std::fs::read_to_string(self.folder.path().join("asked.jsonl")).unwrap_or_default();
        let asked = asked.lines().map(|it| serde_json::from_str::<Value>(it).unwrap());
        asked
            .inspect(|it| assert_eq!(it["host"], "https://work.org/git"))
            .map(|it| (it["asked"].as_str().unwrap().replace("repos/team/app", "{P}"), it["body"].clone()))
            .filter(|it| !it.0.starts_with("GET"))
            .collect()
    }
}

fn pull(number: u64, title: &str, state: &str, from: &str) -> Value {
    json!({
        "number": number, "title": title, "state": state, "merged": false, "draft": title.starts_with("WIP:"),
        "html_url": format!("https://work.org/git/team/app/pulls/{number}"), "user": { "login": "anna" },
        "body": "Why", "mergeable": true, "merge_base": "b0", "additions": 12, "deletions": 3,
        "updated_at": "2026-12-20T10:03:12+01:00", "closed_at": null, "merged_at": null,
        "head": { "ref": "fix", "sha": "abc", "repo": { "full_name": from } },
        "base": { "ref": "main", "sha": "b1", "repo": { "full_name": "team/app" } },
        "requested_reviewers": [{ "login": "ben" }, null], "assignees": [{ "login": "cleo" }],
        "labels": [{ "id": 4, "name": "bug" }], "milestone": { "id": 2, "title": "v1" },
    })
}

fn statuses() -> Value {
    let status = |name: &str, status: &str| json!({ "context": name, "status": status, "target_url": "/team/app/actions/runs/12/jobs/1" });
    json!({ "state": "failure", "statuses": [status("lint", "success"), status("unit", "failure"), status("slow", "pending")] })
}

fn reviews() -> Value {
    let review = |id: u64, who: &str, state: &str, comments: u64| {
        json!({ "id": id, "user": { "login": who }, "state": state, "body": "", "comments_count": comments,
                "submitted_at": format!("2026-12-20T09:00:0{id}Z") })
    };
    json!([
        review(1, "ben", "REQUEST_CHANGES", 1),
        review(2, "dora", "APPROVED", 0),
        review(3, "ben", "APPROVED", 0),
        review(4, "ben", "REQUEST_REVIEW", 0)
    ])
}

const LIST: &str = "GET {P}/pulls?state=all&sort=recentupdate&head=fix&limit=50";

#[tokio::test]
async fn the_open_one_of_a_branch_comes_first_and_not_that_of_a_fork() {
    let all = json!([
        pull(9, "Theirs", "open", "eve/app"),
        pull(8, "Old", "closed", "team/app"),
        pull(7, "Fix", "open", "team/app")
    ]);
    let server = server(json!([
        said(LIST, all),
        said("GET {P}/commits/abc/status?limit=50", statuses()),
        said("GET {P}/pulls/7/reviews?limit=50", reviews()),
    ]));
    let pull = server.forgejo.pull("fix").await.unwrap().unwrap();
    assert_eq!((pull.number, pull.state, pull.head.as_str()), (7, PullState::Open, "abc"));
    assert_eq!(pull.checks, Checks { passed: 1, failed: 1, pending: 1 });
    // Whoever refused it first agreed later.
    assert_eq!((pull.added, pull.removed, pull.review), (12, 3, Some(Reviewed::Approved)));
}

#[tokio::test]
async fn a_list_says_what_the_user_has_to_do_and_looks_for_words_among_the_issues() {
    let mut asked = pull(9, "Theirs", "closed", "team/app");
    asked["user"]["login"] = "ben".into();
    asked["requested_reviewers"] = json!([{ "login": "anna" }]);
    let mut merged = pull(8, "Old", "closed", "team/app");
    merged["merged"] = true.into();
    merged["labels"][0]["color"] = "d73a4a".into();
    merged["created_at"] = "2026-12-19T09:03:12Z".into();
    let server = server(json!([
        said("GET user", json!({ "login": "anna" })),
        said("GET {P}/pulls?state=closed&sort=recentupdate&limit=50&page=1", json!([asked, merged])),
        said("GET {P}/issues?type=pulls&state=open&q=dark%20mode&limit=50&page=1", json!([{ "number": 7 }])),
        said("GET {P}/pulls/7", pull(7, "Fix", "open", "team/app")),
    ]));
    let of = async |query: PullQuery, most: usize| server.forgejo.pulls(&query, most).await.unwrap();
    let (all, more) = of(PullQuery::ended(), 10).await;
    let says: Vec<_> = all.iter().map(|it| (it.number, it.mine, it.asked)).collect();
    assert_eq!((says, more), (vec![(9, false, true), (8, true, false)], false));
    assert_eq!((all[1].labels[0].color, all[1].created), (Some(0xd7_3a_4a), 1_797_670_992_000));
    assert!(of(PullQuery::ended(), 1).await.1);
    let merged = PullQuery { which: Some(PullWhich::Merged), ..PullQuery::default() };
    assert_eq!(of(merged, 10).await.0[0].number, 8);
    let asked = PullQuery { role: Some(PullRole::Reviewer), ..PullQuery::ended() };
    assert_eq!(of(asked, 10).await.0[0].number, 9);
    let words = PullQuery { words: "dark mode".into(), ..PullQuery::open() };
    assert_eq!(of(words, 10).await.0[0].number, 7);
}

#[tokio::test]
async fn a_pull_request_tells_what_was_said_and_how_it_can_be_merged() {
    let note = |id: u64, body: &str| json!({ "id": id, "body": body, "user": { "login": "ben" }, "created_at": format!("2026-12-20T08:00:0{id}Z") });
    let mut line = note(5, "Why this?");
    line["path"] = "a.rs".into();
    line["position"] = 0.into();
    line["original_position"] = 12.into();
    let settings = json!({ "allow_merge_commits": false, "allow_squash_merge": true, "allow_rebase": true,
        "default_merge_style": "squash", "default_delete_branch_after_merge": true, "permissions": { "push": true } });
    let event = |kind: &str| json!({ "type": kind });
    let server = server(json!([
        said("GET {P}/pulls/7", pull(7, "Fix", "open", "team/app")),
        said("GET {P}/issues/7/comments", json!([note(1, "Looks good")])),
        said("GET {P}/pulls/7/reviews?limit=50", reviews()),
        said("GET {P}/pulls/7/reviews/1/comments", json!([line])),
        said("GET {P}", settings),
        said("GET {P}/commits/abc/status?limit=50", statuses()),
        said(
            "GET {P}/issues/7/timeline?limit=50&page=1",
            json!([event("pull_scheduled_merge"), null, event("pull_cancel_scheduled_merge")])
        ),
        said("GET {P}/issues/7/timeline?limit=50&page=2", json!([event("pull_scheduled_merge")])),
        said("GET {P}/issues/7/timeline?limit=50&page=3", json!([])),
    ]));
    let detail = server.forgejo.pull_detail(7).await.unwrap();
    assert_eq!((detail.body.as_str(), detail.milestone.as_deref()), ("Why", Some("v1")));
    assert_eq!(
        (detail.reviewers, detail.assignees, detail.labels),
        (vec!["ben".into()], vec!["cleo".into()], vec!["bug".into()])
    );
    assert_eq!(
        (detail.checks[0].state, detail.checks[0].url.as_deref()),
        (CheckState::Failed, Some("https://work.org/team/app/actions/runs/12/jobs/1"))
    );
    let remarks: Vec<_> =
        detail.remarks.iter().map(|it| (it.body.as_str(), it.review, it.on.clone())).collect();
    use Reviewed::{Approved, Refused};
    assert_eq!(
        remarks,
        [
            ("Looks good", None, None),
            ("Why this?", None, Some(("a.rs".into(), 12))),
            ("", Some(Refused), None),
            ("", Some(Approved), None),
            ("", Some(Approved), None),
        ]
    );
    assert!(detail.discussions.is_empty());
    let merge = detail.merge.unwrap();
    assert_eq!((merge.state, merge.ways), (MergeState::Unstable, vec![Merging::Squash, Merging::Rebase]));
    assert_eq!((merge.auto, merge.can_auto, merge.can_update), (Some(Merging::Squash), false, true));
    assert!(merge.deletes_branch && !merge.foreign);
}

#[tokio::test]
async fn it_is_merged_only_as_it_was_seen() {
    let server = server(json!([
        said("GET {P}/pulls/7", pull(7, "WIP: Fix", "open", "team/app")),
        said("POST {P}/pulls/7/merge", json!("")),
        said("DELETE {P}/pulls/7/merge", json!("")),
        said("POST {P}/pulls/7/update?style=merge", json!("")),
        said("PATCH {P}/pulls/7", json!({})),
        said("POST {P}/pulls", json!({})),
    ]));
    let merge = async |act| server.forgejo.merge(7, "abc", act, true).await.unwrap();
    merge(MergeAct::Merge { how: Merging::Squash, delete: true }).await;
    merge(MergeAct::Auto(Merging::Rebase)).await;
    merge(MergeAct::StopAuto).await;
    merge(MergeAct::Update).await;
    server.forgejo.ready(7).await.unwrap();
    server.forgejo.open("fix", "main", "Fix", "Why", true).await.unwrap();
    let changed = server.changed();
    assert_eq!(
        changed[0].1,
        json!({ "Do": "squash", "head_commit_id": "abc", "delete_branch_after_merge": true,
        "MergeTitleField": "WIP: Fix (#7)" })
    );
    assert_eq!(
        (&changed[1].1["Do"], &changed[1].1["merge_when_checks_succeed"]),
        (&json!("rebase"), &json!(true))
    );
    assert_eq!(
        (changed[2].0.as_str(), changed[3].0.as_str()),
        ("DELETE {P}/pulls/7/merge", "POST {P}/pulls/7/update?style=merge")
    );
    assert_eq!(changed[4].1, json!({ "title": "Fix" }));
    assert_eq!(changed[5].1, json!({ "head": "fix", "base": "main", "title": "WIP: Fix", "body": "Why" }));
}

#[tokio::test]
async fn labels_and_milestones_are_given_by_their_numbers() {
    let server = server(json!([
        said("GET {P}/issues/7", pull(7, "Fix", "open", "team/app")),
        said("GET {P}/labels?limit=50", json!([{ "id": 4, "name": "bug" }])),
        said("GET orgs/team/labels?limit=50", json!([{ "id": 90, "name": "urgent" }])),
        said("GET {P}/milestones?state=open&limit=50", json!([{ "id": 5, "title": "v2" }])),
        said("GET {P}/assignees", json!([{ "login": "anna" }])),
        said("PUT {P}/issues/7/labels", json!([])),
        said("PATCH {P}/issues/7", json!({})),
        said("DELETE {P}/pulls/7/requested_reviewers", json!("")),
    ]));
    let options = server.forgejo.options().await.unwrap();
    assert_eq!((options.people, options.labels), (vec!["anna".into()], vec!["bug".into(), "urgent".into()]));
    let edit = async |facet, name: &str, on| {
        server.forgejo.edit(7, &PullEdit { facet, name: name.into(), on }).await
    };
    edit(PullFacet::Labels, "urgent", true).await.unwrap();
    edit(PullFacet::Labels, "bug", false).await.unwrap();
    edit(PullFacet::Assignees, "dora", true).await.unwrap();
    edit(PullFacet::Reviewers, "ben", false).await.unwrap();
    edit(PullFacet::Milestone, "v2", true).await.unwrap();
    edit(PullFacet::Milestone, "", false).await.unwrap();
    assert!(edit(PullFacet::Labels, "unknown", true).await.is_err());
    let changed: Vec<_> = server.changed().into_iter().map(|it| it.1).collect();
    assert_eq!(
        changed,
        [
            json!({ "labels": [4, 90] }),
            json!({ "labels": [] }),
            json!({ "assignees": ["cleo", "dora"] }),
            json!({ "reviewers": ["ben"] }),
            json!({ "milestone": 5 }),
            json!({ "milestone": 0 }),
        ]
    );
}

#[tokio::test]
async fn a_review_is_about_the_commit_that_was_seen() {
    let server = server(json!([
        said("GET {P}/pulls/7", pull(7, "Fix", "open", "team/app")),
        said("POST {P}/pulls/7/reviews", json!({})),
    ]));
    let line = |removed| LineRemark { path: "a.rs".into(), removed, from: 4, to: 5, text: "Hm".into() };
    let review = async |head: &str| {
        server.forgejo.review(7, head, Verdict::RequestChanges, "No", &[line(true), line(false)]).await
    };
    assert_eq!(review("old").await.unwrap_err().reason, Some(Reason::PullMoved));
    review("abc").await.unwrap();
    assert_eq!(
        server.changed()[0].1,
        json!({ "event": "REQUEST_CHANGES", "body": "No", "commit_id": "abc", "comments": [
        { "path": "a.rs", "body": "L4-L5: Hm", "old_position": 5, "new_position": 0 },
        { "path": "a.rs", "body": "L4-L5: Hm", "old_position": 0, "new_position": 5 },
    ] })
    );
}

#[tokio::test]
async fn a_branch_says_who_may_push() {
    let branch = |protected, push| json!({ "protected": protected, "user_can_push": push });
    let server = server(json!([
        said("GET {P}/branches/release/a%20b", branch(true, false)),
        said("GET {P}/branches/mine", branch(false, true)),
    ]));
    assert!(server.forgejo.guard("release/a b").await.unwrap().pulls_only);
    assert_eq!(server.forgejo.guard("mine").await, None);
}

#[tokio::test]
async fn runs_are_read_from_forgejo_and_from_gitea() {
    let forgejo = json!({ "id": 40, "index_in_repo": 12, "title": "Fix", "workflow_id": "test.yml", "status": "failure",
        "prettyref": "main", "event": "push", "created": "2026-12-20T09:00:00Z", "html_url": "https://work.org/r/12" });
    let gitea = json!({ "id": 41, "run_number": 13, "display_title": "More", "path": "ci.yml@refs/heads/main",
        "status": "completed", "conclusion": "cancelled", "head_branch": "main", "started_at": "2026-12-20T09:00:00Z" });
    let job = |id: u64, name: &str, status: &str| json!({ "id": id, "name": name, "status": status, "steps": [{ "name": "Build", "status": "success" }] });
    let server = server(json!([
        said("GET {P}/actions/runs?limit=50", json!({ "workflow_runs": [forgejo, gitea] })),
        said("GET {P}/actions/runs?run_number=12&limit=50", json!({ "workflow_runs": [gitea, forgejo] })),
        said("GET {P}/actions/runs/40/jobs", json!([job(1, "lint", "success"), job(2, "unit", "failure")])),
        said("GET {P}/actions/runs/41/jobs", json!({ "jobs": [job(3, "all", "running")] })),
        said("GET {P}/actions/jobs/2/logs", json!("2026-12-20T09:00:00.1234567Z one\ntwo words")),
        said("POST {P}/actions/jobs/2/rerun", json!("")),
    ]));
    let runs: Vec<_> = server
        .forgejo
        .runs()
        .await
        .unwrap()
        .into_iter()
        .map(|it| (it.workflow, it.title, it.branch, it.state))
        .collect();
    assert_eq!(
        runs,
        [
            ("test.yml".into(), "Fix".into(), "main".into(), RunState::Failed),
            ("ci.yml".into(), "More".into(), "main".into(), RunState::Cancelled),
        ]
    );
    let jobs = server.forgejo.run(41).await.unwrap().jobs;
    assert_eq!((jobs[0].state, jobs[0].steps[0].1), (RunState::Running, RunState::Passed));
    // The address of a check has the place of the job, not its number.
    let log = async |rest: &str| {
        server.forgejo.log(&format!("https://work.org/git/team/app/actions/runs/{rest}")).await
    };
    assert_eq!(log("12/jobs/1").await.unwrap(), "one\ntwo words");
    assert_eq!(log("99/jobs/1").await.unwrap_err().reason, None);
    assert_eq!(log("12").await.unwrap_err().reason, Some(Reason::NoLog));
    server.forgejo.act_on_run(40, RunAct::RerunFailed).await.unwrap();
    // This version cannot do that.
    let refused = server.forgejo.act_on_run(40, RunAct::Cancel).await.unwrap_err();
    assert_eq!(refused.reason, Some(Reason::NotOffered));
}

#[tokio::test]
async fn issues_are_read_and_changed() {
    let issue = json!({ "number": 3, "title": "Crash", "state": "open", "user": { "login": "anna" }, "comments": 1,
        "labels": null, "updated_at": "2026-12-20T09:00:00Z", "html_url": "https://work.org/i/3", "body": "It crashes" });
    let link = json!({ "number": 4, "title": "First", "state": "closed", "html_url": "https://work.org/i/4", "repository": { "full_name": "team/app" } });
    let server = server(json!([
        said("GET {P}/issues?type=issues&state=open&q=a%20b&limit=50", json!([issue])),
        said("GET {P}/issues/3", issue),
        said(
            "GET {P}/issues/3/comments",
            json!([{ "body": "Same here", "user": { "login": "ben" }, "created_at": "2026-12-20T09:00:00Z" }])
        ),
        said("GET {P}/issues/3/dependencies", json!([link])),
        said("GET {P}/labels?limit=50", json!([{ "id": 4, "name": "bug" }])),
        said("GET user", json!({ "login": "anna" })),
        said(
            "GET {P}/issues?type=issues&state=all&labels=bug&mentioned_by=anna&limit=50",
            json!([{ "number": 5, "labels": [{ "name": "bug", "color": "d73a4a" }] }, { "number": 6 }])
        ),
        said("POST {P}/issues", json!({ "number": 8 })),
        said("PATCH {P}/issues/3", json!({})),
    ]));
    assert_eq!(server.forgejo.issues(&IssueQuery::plain(false, "a b"), 50).await.unwrap().0[0].number, 3);
    // Some versions also tell those with only one of the labels.
    let mentioned =
        IssueQuery { role: Some(IssueRole::Mentioned), labels: vec!["bug".into()], ..IssueQuery::default() };
    let (listed, more) = server.forgejo.issues(&mentioned, 50).await.unwrap();
    assert_eq!(
        (listed.len(), listed[0].number, listed[0].tags[0].color, more),
        (1, 5, Some(0xd7_3a_4a), false)
    );
    let detail = server.forgejo.issue(3).await.unwrap();
    assert_eq!((detail.body.as_str(), detail.remarks.len(), detail.blocking.len()), ("It crashes", 1, 0));
    assert_eq!(
        (detail.blocked_by[0].number, detail.blocked_by[0].closed, detail.blocked_by[0].repository.as_str()),
        (4, true, "")
    );
    assert_eq!(
        server.forgejo.create_issue("New", "Text", &["bug".into()], &["ben".into()]).await.unwrap(),
        8
    );
    server.forgejo.change_issue(3, &IssueAct::Close { not_planned: true, duplicate: false }).await.unwrap();
    let unknown = server.forgejo.create_issue("New", "Text", &["gone".into()], &[]).await.unwrap_err();
    assert_eq!(unknown.reason, Some(Reason::Unknown));
    let changed: Vec<_> = server.changed().into_iter().map(|it| it.1).collect();
    let made = json!({ "title": "New", "body": "Text", "labels": [4], "assignees": ["ben"] });
    assert_eq!(changed, [made, json!({ "state": "closed" })]);
}

#[tokio::test]
async fn releases_are_changed_by_their_numbers() {
    let release = |id: u64, tag: &str, draft: bool| {
        json!({ "id": id, "tag_name": tag, "name": tag, "draft": draft,
        "prerelease": false, "published_at": "2026-12-20T09:00:00Z", "body": "News", "target_commitish": "main", "author": { "login": "anna" } })
    };
    let server = server(json!([
        said("GET {P}/releases?limit=50", json!([release(3, "v3", true), release(2, "v2", false)])),
        said("GET {P}/releases/tags/v1", release(1, "v1", false)),
        said("PATCH {P}/releases/3", json!({})),
        said("DELETE {P}/releases/1", json!("")),
    ]));
    let latest: Vec<_> =
        server.forgejo.releases().await.unwrap().iter().map(|it| (it.draft, it.latest)).collect();
    assert_eq!(latest, [(true, false), (false, true)]);
    assert_eq!(server.forgejo.release("v1").await.unwrap().author, "anna");
    let draft = ReleaseDraft {
        tag: "v3".into(),
        name: "Three".into(),
        body: "News".into(),
        ..ReleaseDraft::default()
    };
    server.forgejo.save_release(Some("v3"), &draft).await.unwrap();
    server.forgejo.delete_release("v1").await.unwrap();
    let changed = server.changed();
    assert_eq!(
        changed[0].1,
        json!({ "tag_name": "v3", "name": "Three", "body": "News", "draft": false, "prerelease": false })
    );
    assert_eq!(changed[1].0, "DELETE {P}/releases/1");
}

#[tokio::test]
async fn without_a_sign_in_it_says_so() {
    let folder = tempfile::tempdir().unwrap();
    let remote = Remote::read("git@codeberg.org:team/app.git").unwrap();
    let forge = Forge::Forgejo(Forgejo::new(folder.path(), &remote, None));
    assert_eq!(forge.runs().await.unwrap_err().reason, Some(Reason::NoForgejoLogin));
}

#[tokio::test]
async fn commits_are_told_and_a_pull_request_is_closed_and_its_branch_deleted() {
    let commit = json!({ "sha": "c1", "author": null, "stats": { "additions": 2, "deletions": 1 },
        "commit": { "message": "Fix it\n\nWhy", "author": { "name": "Ben" }, "committer": { "date": "2026-12-20T09:03:12Z" } } });
    let mut ended = pull(7, "Fix it", "closed", "team/app");
    ended["changed_files"] = 3.into();
    let server = server(json!([
        said("GET {P}/pulls/7", ended),
        said("GET {P}/pulls/7/commits?limit=50", json!([commit])),
        said("GET {P}", json!({ "permissions": { "push": true } })),
        said("GET {P}/branches/fix", json!({ "name": "fix" })),
        said("PATCH {P}/pulls/7", json!({})),
        said("DELETE {P}/branches/fix", json!("")),
        said("GET {P}/git/commits/c1.diff", json!("diff --git a/a b/a\n")),
    ]));
    let detail = server.forgejo.pull_detail(7).await.unwrap();
    let commit = &detail.commits[0];
    assert_eq!((commit.title.as_str(), commit.author.as_str(), commit.added), ("Fix it", "Ben", 2));
    assert!(detail.files == 3 && detail.can.reopen && detail.can.delete_branch && !detail.can.close);
    assert_eq!(server.forgejo.commit_diff("c1").await.unwrap().patch, "diff --git a/a b/a\n");
    let act = async |act| server.forgejo.act_on_pull(7, &act).await;
    act(PullAct::Draft).await.unwrap();
    act(PullAct::Close { body: String::new() }).await.unwrap();
    act(PullAct::DeleteBranch).await.unwrap();
    let rerun = act(PullAct::Rerun { url: "https://work.org/x".into() }).await;
    assert_eq!(rerun.unwrap_err().reason, Some(Reason::NotOffered));
    let changed = server.changed();
    assert_eq!(changed[0].1, json!({ "title": "WIP: Fix it" }));
    assert_eq!(changed[1], ("PATCH {P}/pulls/7".into(), json!({ "state": "closed" })));
    assert_eq!(changed[2].0, "DELETE {P}/branches/fix");
}

#[tokio::test]
async fn a_repository_is_made_for_the_user_or_for_a_group() {
    let repository = json!({
        "full_name": "team/app", "html_url": "https://work.org/git/team/app",
        "ssh_url": "git@work.org:team/app.git", "clone_url": "https://work.org/git/team/app.git",
    });
    for (me, place) in [("Team", "POST user/repos"), ("anna", "POST orgs/team/repos")] {
        let answers = [said("GET user", json!({ "login": me })), said(place, repository.clone())];
        let server = server(json!(answers));
        let made = server.forgejo.make(false).await.unwrap();
        assert_eq!(made.https, "https://work.org/git/team/app.git");
        assert_eq!(server.changed(), [(place.to_owned(), json!({ "name": "app", "private": false }))]);
    }
}
