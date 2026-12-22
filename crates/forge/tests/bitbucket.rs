//! What is asked of Bitbucket, with a small server that stands in for it.

#![allow(clippy::unwrap_used)]

mod server;

use crucible_forge::Bitbucket;
use crucible_proto::{
    CheckState, Checks, Discussing, IssueQuery, LineRemark, MergeAct, MergeState, Merging, PullAct, PullEdit,
    PullFacet, PullQuery, PullRole, PullState, Reason, Reviewed, RunAct, RunState, Verdict,
};
use serde_json::{Value, json};
use server::{Server, said};

const HEADER: &str = "Authorization: Bearer pass";

async fn bitbucket(answers: Vec<(String, Value)>) -> (Bitbucket, Server) {
    let short = |path: &str| path.trim_start_matches('/').replace("repositories/team/app", "{P}");
    let server = Server::new(answers, HEADER, short).await;
    (Bitbucket::through(server.base.clone(), HEADER.into(), "team", "app"), server)
}

fn all(of: Value) -> Value {
    json!({ "values": of, "pagelen": 50, "page": 1 })
}

fn person(name: &str) -> Value {
    json!({ "nickname": name, "display_name": format!("{name} the Great"), "uuid": format!("{{{name}}}") })
}

fn pull(number: u64, state: &str, from: &str) -> Value {
    json!({
        "id": number, "title": "Fix", "state": state, "draft": false, "description": "Why", "queued": false,
        "author": person("anna"), "updated_on": "2026-12-20T09:03:12.250000+00:00", "close_source_branch": true,
        "source": { "branch": { "name": "fix" }, "commit": { "hash": "abc123" }, "repository": { "full_name": from } },
        "destination": { "branch": { "name": "main", "merge_strategies": ["merge_commit", "squash", "fast_forward"] },
            "repository": { "full_name": "team/app" } },
        "links": { "html": { "href": format!("https://bitbucket.org/team/app/pull-requests/{number}") } },
        "reviewers": [person("ben"), person("cleo")],
        "participants": [
            { "user": person("ben"), "role": "REVIEWER", "approved": true, "state": "approved",
              "participated_on": "2026-12-20T09:05:00+00:00" },
            { "user": person("cleo"), "role": "REVIEWER", "approved": false, "state": null, "participated_on": null },
        ],
    })
}

fn statuses() -> Value {
    let status = |name: &str, state: &str, run: u64| {
        json!({ "key": "k", "name": name, "state": state,
                "url": format!("https://bitbucket.org/team/app/addon/pipelines/home#!/results/{run}") })
    };
    all(json!([
        status("lint", "FAILED", 3),
        status("unit", "SUCCESSFUL", 4),
        status("lint", "INPROGRESS", 5)
    ]))
}

#[tokio::test]
async fn the_open_one_of_a_branch_comes_first_and_not_that_of_a_fork() {
    let list = "GET {P}/pullrequests?state=OPEN&state=MERGED&state=DECLINED&q=source.branch.name%20%3D%20%22fix%22&\
                sort=-updated_on&fields=%2Bvalues.participants%2C%2Bvalues.reviewers&pagelen=50";
    let sizes = json!([{ "lines_added": 4, "lines_removed": 1 }, { "lines_added": 8, "lines_removed": 2 }]);
    let (bitbucket, _server) = bitbucket(vec![
        said(
            list,
            all(json!([
                pull(9, "OPEN", "eve/app"),
                pull(8, "MERGED", "team/app"),
                pull(7, "OPEN", "team/app")
            ])),
        ),
        said("GET {P}/pullrequests/7/statuses?pagelen=50", statuses()),
        said("GET {P}/pullrequests/7/diffstat?pagelen=50", all(sizes)),
        said(
            "GET {P}/pullrequests/7/conflicts",
            json!({ "leads to": "/repositories/team/app/file-conflicts/a:b" }),
        ),
        said("GET {P}/file-conflicts/a:b", all(json!([{ "path": "a.rs" }]))),
    ])
    .await;
    let pull = bitbucket.pull("fix").await.unwrap().unwrap();
    assert_eq!((pull.number, pull.state, pull.head.as_str()), (7, PullState::Open, "abc123"));
    assert_eq!((pull.added, pull.removed, pull.conflicts), (12, 3, true));
    // The first one was run again.
    assert_eq!(pull.checks, Checks { passed: 1, failed: 0, pending: 1 });
    assert_eq!((pull.review, pull.author.as_str()), (Some(Reviewed::Approved), "anna"));
}

#[tokio::test]
async fn a_list_says_what_the_user_has_to_do() {
    let list = |q: &str| {
        let end = "sort=-updated_on&fields=%2Bvalues.participants%2C%2Bvalues.reviewers&pagelen=50";
        format!("GET {{P}}/pullrequests?state=OPEN&{q}{end}")
    };
    let theirs = "author.uuid%20%3D%20%22%7Banna%7D%22";
    let word = "%28title%20~%20%22a%5C%22b%22%20OR%20description%20~%20%22a%5C%22b%22%20OR%20\
                source.branch.name%20~%20%22a%5C%22b%22%29";
    let some = || all(json!([pull(7, "OPEN", "team/app"), pull(8, "OPEN", "team/app")]));
    let (bitbucket, _server) = bitbucket(vec![
        said("GET user", person("anna")),
        said(&list(""), some()),
        said(&list(&format!("q={theirs}%20AND%20{word}&")), some()),
    ])
    .await;
    let (found, more) = bitbucket.pulls(&PullQuery::open(), 1).await.unwrap();
    assert_eq!((found.len(), found[0].mine, found[0].asked, more), (1, true, false, true));
    let own = PullQuery { role: Some(PullRole::Author), words: "a\"b".into(), ..PullQuery::open() };
    let (found, more) = bitbucket.pulls(&own, 30).await.unwrap();
    assert_eq!((found.len(), more), (2, false));
}

#[tokio::test]
async fn a_pull_request_tells_what_was_said_on_all_its_pages() {
    let comment = |id: u64, body: &str, parent: Value, inline: Value| {
        json!({ "id": id, "content": { "raw": body }, "user": person("ben"), "parent": parent, "inline": inline,
                "created_on": format!("2026-12-20T09:0{id}:00+00:00"), "deleted": false, "pending": false })
    };
    let line = |to: Value, from: Value| json!({ "path": "src/a.rs", "to": to, "from": from });
    let mut first = comment(1, "Why this?", Value::Null, line(12.into(), Value::Null));
    first["resolution"] = json!({ "type": "comment_resolution" });
    let mut gone = comment(5, "Gone", Value::Null, Value::Null);
    gone["deleted"] = true.into();
    let answers = vec![
        said(
            "GET {P}/pullrequests/7?fields=%2Bdestination.branch.merge_strategies",
            pull(7, "OPEN", "team/app"),
        ),
        said("GET {P}/pullrequests/7/statuses?pagelen=50", statuses()),
        said("GET {P}/pullrequests/7/conflicts", all(json!([]))),
        said(
            "GET {P}/pullrequests/7/comments?pagelen=50",
            json!({ "values": [first, comment(2, "Because", json!({ "id": 1 }), Value::Null), gone],
                    "next": "https://evil.example/2.0/steal" }),
        ),
    ];
    let (bitbucket, _server) = bitbucket(answers).await;
    let detail = bitbucket.pull_detail(7).await.unwrap();
    assert_eq!((detail.body.as_str(), detail.reviewers), ("Why", vec!["ben".into(), "cleo".into()]));
    let said: Vec<_> = detail.remarks.iter().map(|it| (it.body.as_str(), it.review)).collect();
    assert_eq!(said, [("Why this?", None), ("Because", None), ("", Some(Reviewed::Approved))]);
    let talk = &detail.discussions[0];
    assert_eq!((talk.id.as_str(), talk.line, talk.settled, talk.remarks.len()), ("7/1", 12, true, 2));
    assert_eq!(detail.checks[0].state, CheckState::Pending);
    let merge = detail.merge.unwrap();
    assert_eq!((merge.state, merge.can_auto, merge.deletes_branch), (MergeState::Unstable, false, true));
    assert_eq!(merge.ways, [Merging::Merge, Merging::Squash]);
}

#[tokio::test]
async fn reviewers_come_from_all_pages_of_the_workspace() {
    let member = |name: &str| json!({ "user": person(name) });
    let mut first = all(json!([member("ben")]));
    first["next"] = "{base}/workspaces/team/members?pagelen=50&page=2".into();
    let (bitbucket, server) = bitbucket(vec![
        said("GET workspaces/team/members?pagelen=50", first),
        said("GET workspaces/team/members?pagelen=50&page=2", all(json!([member("Anna")]))),
        said("GET {P}/pullrequests/7", pull(7, "OPEN", "team/app")),
        said("PUT {P}/pullrequests/7", json!({})),
    ])
    .await;
    assert_eq!(bitbucket.options().await.unwrap().people, ["Anna", "ben"]);
    let edit = |name: &str, on| PullEdit { facet: PullFacet::Reviewers, name: name.into(), on };
    bitbucket.edit(7, &edit("Anna", true)).await.unwrap();
    bitbucket.edit(7, &edit("cleo", false)).await.unwrap();
    let labels = PullEdit { facet: PullFacet::Labels, name: "bug".into(), on: true };
    assert_eq!(bitbucket.edit(7, &labels).await.unwrap_err().reason, Some(Reason::NotOffered));
    let to = |names: &[&str]| {
        let all: Vec<_> = names.iter().map(|it| json!({ "uuid": format!("{{{it}}}") })).collect();
        ("PUT {P}/pullrequests/7".to_owned(), json!({ "reviewers": all }))
    };
    assert_eq!(server.changed(), [to(&["ben", "cleo", "Anna"]), to(&["ben"])]);
}

#[tokio::test]
async fn it_merges_and_reviews_only_what_was_seen() {
    let (bitbucket, server) = bitbucket(vec![
        said("GET {P}/pullrequests/7", pull(7, "OPEN", "team/app")),
        said("POST {P}/pullrequests/7/merge", json!({})),
        said("POST {P}/pullrequests/7/comments", json!({})),
        said("POST {P}/pullrequests/7/request-changes", json!({})),
        said("POST {P}/pullrequests/7/comments/12/resolve", json!({})),
        said("DELETE {P}/pullrequests/7/comments/12/resolve", json!("")),
    ])
    .await;
    let merge = MergeAct::Merge { how: Merging::Rebase, delete: true };
    assert_eq!(bitbucket.merge(7, "abd", merge, true).await.unwrap_err().reason, Some(Reason::PullMoved));
    // It is told shorter in a list than elsewhere.
    bitbucket.merge(7, "abc1234567", merge, true).await.unwrap();
    let later = MergeAct::Auto(Merging::Merge);
    assert_eq!(bitbucket.merge(7, "abc123", later, true).await.unwrap_err().reason, Some(Reason::NotOffered));
    let remark = |from, removed| LineRemark { path: "a.rs".into(), from, to: 5, removed, text: "No".into() };
    let remarks = [remark(5, false), remark(3, true)];
    bitbucket.review(7, "abc123", Verdict::RequestChanges, "Almost", &remarks).await.unwrap();
    bitbucket.discuss("7/12", &Discussing::Answer("Done".into())).await.unwrap();
    bitbucket.discuss("7/12", &Discussing::Settle).await.unwrap();
    bitbucket.discuss("7/12", &Discussing::Reopen).await.unwrap();
    let to = |method: &str, rest: &str, body: Value| (format!("{method} {{P}}/pullrequests/7/{rest}"), body);
    let raw = |body: &str| json!({ "raw": body });
    assert_eq!(
        server.changed(),
        [
            to(
                "POST",
                "merge",
                json!({ "merge_strategy": "rebase_fast_forward", "close_source_branch": true })
            ),
            to("POST", "comments", json!({ "content": raw("No"), "inline": { "path": "a.rs", "to": 5 } })),
            to(
                "POST",
                "comments",
                json!({ "content": raw("L3-L5: No"), "inline": { "path": "a.rs", "from": 5 } })
            ),
            to("POST", "comments", json!({ "content": raw("Almost") })),
            to("POST", "request-changes", Value::Null),
            to("POST", "comments", json!({ "content": raw("Done"), "parent": { "id": 12 } })),
            to("POST", "comments/12/resolve", Value::Null),
            to("DELETE", "comments/12/resolve", Value::Null),
        ]
    );
}

#[tokio::test]
async fn pipelines_are_runs_and_a_finished_log_comes_from_elsewhere_without_the_token() {
    let away =
        Server::new(vec![said("GET /log?sign=1", json!("ok\n\u{1b}[31mno\u{1b}[0m\n"))], "GET /log", |it| {
            it.into()
        })
        .await;
    let ended = |result: &str| json!({ "name": "COMPLETED", "result": { "name": result } });
    let pipeline = json!({
        "uuid": "{p1}", "build_number": 12, "state": ended("FAILED"), "trigger": { "name": "PUSH" },
        "created_on": "2026-12-20T09:00:00.1Z", "has_variables": false,
        "target": { "type": "pipeline_ref_target", "ref_type": "branch", "ref_name": "fix",
            "selector": { "type": "branches", "pattern": "fix" },
            "commit": { "hash": "abc", "message": "Fix it\n\nWell" } },
    });
    let step = |id: &str, name: &str, state: Value| json!({ "uuid": format!("{{{id}}}"), "name": name, "state": state });
    let steps = json!([
        step("s1", "lint", ended("SUCCESSFUL")),
        step("s2", "unit", ended("FAILED")),
        step("s3", "deploy", ended("NOT_RUN")),
        step("s4", "tidy", json!({ "name": "PENDING" })),
    ]);
    let (bitbucket, server) = bitbucket(vec![
        said(
            "GET {P}/pipelines/?sort=-created_on&pagelen=50&fields=%2Bvalues.target.commit.message",
            all(json!([pipeline])),
        ),
        said("GET {P}/pipelines/12", pipeline),
        said("GET {P}/pipelines/%7Bp1%7D/steps?pagelen=50", all(steps)),
        said(
            "GET {P}/pipelines/%7Bp1%7D/steps/%7Bs2%7D/log",
            json!({ "leads to": format!("{}/log?sign=1", away.base) }),
        ),
        said("GET {P}/pipelines/%7Bp1%7D/steps/%7Bs1%7D/log", json!("fine\n")),
        said("POST {P}/pipelines/%7Bp1%7D/stopPipeline", json!("")),
        said("POST {P}/pipelines/", json!({})),
    ])
    .await;
    let runs = bitbucket.runs().await.unwrap();
    assert_eq!((runs[0].id, runs[0].title.as_str(), runs[0].state), (12, "Fix it", RunState::Failed));
    let jobs = bitbucket.run(12).await.unwrap().jobs;
    let states: Vec<_> = jobs.iter().map(|it| it.state).collect();
    assert_eq!(states, [RunState::Passed, RunState::Failed, RunState::Skipped, RunState::Waiting]);
    for url in
        ["https://bitbucket.org/team/app/addon/pipelines/home#!/results/12", &runs[0].url, &jobs[1].url]
    {
        assert_eq!(bitbucket.log(url).await.unwrap(), "ok\nno", "{url}");
    }
    assert_eq!(bitbucket.log(&jobs[0].url).await.unwrap(), "fine");
    let elsewhere = "https://bitbucket.org/team/other/pipelines/results/12";
    assert_eq!(bitbucket.log(elsewhere).await.unwrap_err().reason, Some(Reason::NoLog));
    bitbucket.act_on_run(12, RunAct::Cancel).await.unwrap();
    bitbucket.act_on_run(12, RunAct::Rerun).await.unwrap();
    assert_eq!(
        bitbucket.act_on_run(12, RunAct::RerunFailed).await.unwrap_err().reason,
        Some(Reason::NotOffered)
    );
    let target = json!({ "type": "pipeline_ref_target", "ref_type": "branch", "ref_name": "fix",
        "commit": { "type": "commit", "hash": "abc" } });
    assert_eq!(
        server.changed(),
        [
            ("POST {P}/pipelines/%7Bp1%7D/stopPipeline".into(), Value::Null),
            ("POST {P}/pipelines/".into(), json!({ "target": target })),
        ]
    );
}

#[tokio::test]
async fn what_the_server_says_is_told() {
    let (bitbucket, _server) = bitbucket(Vec::new()).await;
    let failure = bitbucket.ready(7).await.unwrap_err();
    assert!(failure.message.contains("nothing at PUT {P}/pullrequests/7"), "{failure:?}");
    assert_eq!(
        bitbucket.issues(&IssueQuery::plain(false, ""), 50).await.unwrap_err().reason,
        Some(Reason::NotOffered)
    );
    assert!(bitbucket.guard("main").await.is_none());
}

#[tokio::test]
async fn it_is_declined_and_described_and_its_commits_are_told() {
    let commit = |id: &str| {
        json!({ "hash": id, "message": "Fix it\n", "date": "2026-12-20T09:03:12+00:00",
                "author": { "raw": "Ben <ben@work.org>" } })
    };
    let (bitbucket, server) = bitbucket(vec![
        said(
            "GET {P}/pullrequests/7?fields=%2Bdestination.branch.merge_strategies",
            pull(7, "OPEN", "team/app"),
        ),
        said("GET {P}/pullrequests/7/commits?pagelen=50", all(json!([commit("c2"), commit("c1")]))),
        said("POST {P}/pullrequests/7/decline", json!({})),
        said("PUT {P}/pullrequests/7", json!({})),
        said("GET {P}/diff/c1", json!("diff --git a/a b/a\n")),
    ])
    .await;
    let detail = bitbucket.pull_detail(7).await.unwrap();
    let commits: Vec<_> = detail.commits.iter().map(|it| (it.id.as_str(), it.author.as_str())).collect();
    assert_eq!(commits, [("c1", "Ben"), ("c2", "Ben")]);
    assert!(detail.can.close && detail.can.commits && !detail.can.reopen);
    assert_eq!(bitbucket.commit_diff("c1").await.unwrap().patch, "diff --git a/a b/a\n");
    bitbucket.act_on_pull(7, &PullAct::Describe { body: "Why".into() }).await.unwrap();
    bitbucket.act_on_pull(7, &PullAct::Close { body: String::new() }).await.unwrap();
    let changed = server.changed();
    assert_eq!(changed[0].1, json!({ "description": "Why" }));
    assert_eq!(changed[1].0, "POST {P}/pullrequests/7/decline");
}

#[tokio::test]
async fn a_repository_is_made_and_says_where_it_is() {
    let clone = json!([
        { "name": "https", "href": "https://bitbucket.org/team/app.git" },
        { "name": "ssh", "href": "git@bitbucket.org:team/app.git" },
    ]);
    let page = "https://bitbucket.org/team/app";
    let made = json!({ "full_name": "team/app", "links": { "html": { "href": page }, "clone": clone } });
    let (bitbucket, server) = bitbucket(vec![said("POST {P}", made)]).await;
    let made = bitbucket.make(true).await.unwrap();
    assert_eq!((made.page.as_str(), made.ssh.as_str()), (page, "git@bitbucket.org:team/app.git"));
    assert_eq!(made.https, "https://bitbucket.org/team/app.git");
    assert_eq!(server.changed(), [("POST {P}".to_owned(), json!({ "scm": "git", "is_private": true }))]);
}
