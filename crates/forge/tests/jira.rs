//! What is asked of Jira, with a small server that stands in for it.

#![allow(clippy::unwrap_used)]

mod server;

use crucible_forge::Jira;
use crucible_proto::{IssueAct, IssueQuery, IssueRole, Reason};
use serde_json::{Value, json};
use server::{Server, said};

const HEADER: &str = "Authorization: Basic YUBiLm9yZzp0";

async fn jira(answers: Vec<(String, Value)>) -> (Jira, Server) {
    let short = |path: &str| path.strip_prefix("/rest/api/3/").unwrap().to_owned();
    let server = Server::new(answers, HEADER, short).await;
    (Jira::through(server.base.clone(), HEADER.into(), "eng"), server)
}

fn state(kind: &str) -> Value {
    json!({ "name": kind, "statusCategory": { "key": kind } })
}

fn issue(key: &str, kind: &str, resolution: Value) -> Value {
    json!({ "id": "1", "key": key, "fields": {
        "summary": "Crash", "status": state(kind), "resolution": resolution, "labels": ["bug"],
        "reporter": { "accountId": "a1", "displayName": "Ada" }, "updated": "2026-12-20T10:00:00.000+0100",
    } })
}

fn text(said: &str) -> Value {
    json!({ "type": "doc", "version": 1, "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": said }] }] })
}

const FIELDS: &str = "summary,status,resolution,reporter,labels,updated,assignee,created,resolutiondate";

#[tokio::test]
async fn the_issues_of_the_project_are_listed_and_searched() {
    let all = json!({ "issues": [
        issue("ENG-12", "done", json!({ "name": "Done" })),
        issue("ENG-9", "done", json!({ "name": "Won't Do" })),
    ] });
    let (jira, server) = jira(vec![
        said("POST search/jql", all),
        said(&format!("GET issue/ENG-9?fields={FIELDS}"), issue("ENG-9", "done", Value::Null)),
    ])
    .await;
    let issues = jira.issues(&IssueQuery::plain(true, "a \"b\""), 50).await.unwrap().0;
    let first = &issues[0];
    assert_eq!((first.number, first.key.as_str(), first.author.as_str()), (12, "ENG-12", "Ada"));
    assert_eq!((first.closed, first.not_planned, first.updated), (true, false, Some(1_797_757_200_000)));
    assert_eq!(first.url, format!("{}/browse/ENG-12", server.base));
    assert!(issues[1].not_planned);
    // One is asked for by its number, and not told among the open ones if it is closed.
    assert_eq!(jira.issues(&IssueQuery::plain(true, "eng-9"), 50).await.unwrap().0.len(), 1);
    assert!(jira.issues(&IssueQuery::plain(false, "9"), 50).await.unwrap().0.is_empty());
    // No issue has this number, so it may be part of a text.
    jira.issues(&IssueQuery::plain(false, "404"), 50).await.unwrap();
    let mine = IssueQuery {
        role: Some(IssueRole::Assigned),
        labels: vec!["bug".into()],
        newest: true,
        ..IssueQuery::default()
    };
    // Of two that fit it tells one, and that there is another.
    let (found, more) = jira.issues(&mine, 1).await.unwrap();
    assert_eq!((found.len(), more), (1, true));
    let asked: Vec<_> = server.changed().into_iter().map(|it| it.1["jql"].clone()).collect();
    assert_eq!(
        asked,
        [
            r#"project = "ENG" AND statusCategory = Done AND text ~ "a \"b\"" ORDER BY updated DESC"#,
            r#"project = "ENG" AND statusCategory != Done AND text ~ "404" ORDER BY updated DESC"#,
            r#"project = "ENG" AND assignee = currentUser() AND labels = "bug" ORDER BY created DESC"#,
        ]
    );
}

#[tokio::test]
async fn an_issue_says_what_was_said_and_what_waits_for_it() {
    let mut detail = issue("ENG-12", "indeterminate", Value::Null);
    let blocks = json!({ "name": "Blocks" });
    detail["fields"]["description"] = text("It crashes");
    detail["fields"]["issuetype"] = json!({ "name": "Bug" });
    detail["fields"]["parent"] = issue("ENG-3", "new", Value::Null);
    detail["fields"]["subtasks"] = json!([issue("ENG-13", "done", Value::Null)]);
    detail["fields"]["issuelinks"] = json!([
        { "type": blocks, "outwardIssue": issue("OPS-4", "new", Value::Null) },
        { "type": blocks, "inwardIssue": issue("ENG-6", "new", Value::Null) },
        { "type": { "name": "Relates" }, "inwardIssue": issue("ENG-7", "new", Value::Null) },
    ]);
    let comment = |body: &str, at: &str| json!({ "author": { "displayName": "Ben" }, "body": text(body), "created": at });
    let comments = json!({ "total": 120, "comments": [
        comment("Later", "2026-12-20T12:00:00.000+0100"), comment("First", "2026-12-20T11:00:00.000+0100"),
    ] });
    let (jira, _server) = jira(vec![
        said(
            &format!("GET issue/ENG-12?fields={FIELDS},description,issuetype,parent,subtasks,issuelinks"),
            detail,
        ),
        said("GET issue/ENG-12/comment?orderBy=-created&maxResults=100", comments),
    ])
    .await;
    let found = jira.issue(12).await.unwrap();
    assert_eq!((found.body.as_str(), found.kind.as_deref()), ("It crashes", Some("Bug")));
    assert_eq!(found.issue.as_ref().unwrap().comments, 120);
    assert_eq!(found.remarks.iter().map(|it| it.body.as_str()).collect::<Vec<_>>(), ["First", "Later"]);
    assert_eq!((found.parent.unwrap().number, found.parts[0].closed), (3, true));
    let other = &found.blocking[0];
    assert_eq!((found.blocking.len(), other.repository.as_str(), other.key.as_str()), (1, "OPS", "OPS-4"));
    assert_eq!((found.blocked_by.len(), found.blocked_by[0].key.as_str()), (1, "ENG-6"));
}

#[tokio::test]
async fn an_issue_is_made_and_takes_the_steps_its_project_has() {
    let kinds = json!({ "issueTypes": [{ "id": "1", "name": "Sub", "subtask": true }, { "id": "2", "name": "Bug" }, { "id": "3", "name": "Task" }] });
    let step = |id: &str, name: &str, to: &str| json!({ "id": id, "name": name, "to": state(to) });
    let steps = json!({ "transitions": [
        step("5", "Reject", "done"), step("6", "Resolve", "done"), step("7", "Start", "indeterminate"),
    ] });
    let (jira, server) = jira(vec![
        said("GET issue/createmeta/ENG/issuetypes?maxResults=50", kinds),
        said("POST issue", json!({ "id": "9", "key": "ENG-14" })),
        said("GET issue/ENG-12/transitions", steps),
        said("POST issue/ENG-12/transitions", json!("")),
        said("PUT issue/ENG-12", json!("")),
    ])
    .await;
    assert_eq!(jira.create_issue(" Crash ", "Why").await.unwrap(), 14);
    jira.change_issue(12, &IssueAct::Close { not_planned: false, duplicate: false }).await.unwrap();
    jira.change_issue(12, &IssueAct::Close { not_planned: true, duplicate: false }).await.unwrap();
    jira.change_issue(12, &IssueAct::Reopen).await.unwrap();
    jira.change_issue(12, &IssueAct::Rename { title: "Crash on start".into() }).await.unwrap();
    let step = |id: &str| ("POST issue/ENG-12/transitions".to_owned(), json!({ "transition": { "id": id } }));
    let made = json!({ "project": { "key": "ENG" }, "issuetype": { "id": "3" }, "summary": "Crash", "description": text("Why") });
    assert_eq!(
        server.changed(),
        [
            ("POST issue".into(), json!({ "fields": made })),
            step("6"),
            step("5"),
            step("7"),
            ("PUT issue/ENG-12".into(), json!({ "fields": { "summary": "Crash on start" } })),
        ]
    );
}

#[tokio::test]
async fn a_comment_never_goes_to_a_customer() {
    let project = |kind: &str| json!({ "key": "ENG-1", "fields": { "project": { "key": "ENG", "projectTypeKey": kind } } });
    let (jira, server) = jira(vec![
        said("GET issue/ENG-1?fields=project", project("service_desk")),
        said("GET issue/ENG-2?fields=project", project("software")),
        said("POST issue/ENG-1/comment", json!({ "id": "1" })),
        said("POST issue/ENG-2/comment", json!({ "id": "1" })),
    ])
    .await;
    for number in [1, 2] {
        jira.change_issue(number, &IssueAct::Comment { body: "Hm".into() }).await.unwrap();
    }
    let inside = json!([{ "key": "sd.public.comment", "value": { "internal": true } }]);
    let said: Vec<_> = server.changed().into_iter().map(|it| it.1).collect();
    assert_eq!(said, [json!({ "body": text("Hm"), "properties": inside }), json!({ "body": text("Hm") })]);
}

#[tokio::test]
async fn projects_come_from_all_pages_and_a_missing_step_is_told() {
    let project = |at: usize| json!({ "key": format!("P{at}"), "name": format!("Project {at}") });
    let page = |from: usize, to: usize| json!({ "values": (from..to).map(project).collect::<Vec<_>>() });
    let (jira, _server) = jira(vec![
        said("GET project/search?orderBy=name&maxResults=50&startAt=0", page(0, 50)),
        said("GET project/search?orderBy=name&maxResults=50&startAt=50", page(50, 51)),
        said("GET issue/ENG-12/transitions", json!({ "transitions": [] })),
    ])
    .await;
    let places = jira.places().await.unwrap();
    assert_eq!((places.len(), places[50].1.as_str()), (51, "Project 50"));
    let act = IssueAct::Close { not_planned: true, duplicate: false };
    assert_eq!(jira.change_issue(12, &act).await.unwrap_err().reason, Some(Reason::NotOffered));
}
