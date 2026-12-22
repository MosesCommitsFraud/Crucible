//! What is asked of Linear, with a small server that stands in for it.

#![allow(clippy::unwrap_used)]

mod server;

use crucible_forge::Linear;
use crucible_proto::{IssueAct, IssueQuery, IssueRole, Reason};
use serde_json::{Value, json};
use server::{Server, said};

const HEADER: &str = "Authorization: lin_api_key";

async fn linear(answers: Vec<(String, Value)>) -> (Linear, Server) {
    let server = Server::new(answers, HEADER, str::to_owned).await;
    (Linear::through(format!("{}/graphql", server.base), HEADER.into(), "eng"), server)
}

fn issue(number: f64, state: &str) -> Value {
    let key = format!("ENG-{number}");
    json!({
        "number": number, "identifier": key, "title": "Crash", "url": format!("https://linear.app/acme/issue/{key}/crash"),
        "updatedAt": "2026-12-20T09:00:00.000Z", "state": { "type": state }, "team": { "key": "ENG" },
        "creator": { "displayName": "anna" }, "botActor": null, "labels": { "nodes": [{ "name": "bug" }] },
    })
}

/// The variables of what was asked, each behind the name of what it was about.
fn asked(server: &Server) -> Vec<(String, Value)> {
    server.changed().into_iter().map(|(about, body)| (about, body["variables"].clone())).collect()
}

#[tokio::test]
async fn the_issues_of_the_team_are_listed_and_searched() {
    let mut second = issue(9.0, "canceled");
    (second["creator"], second["botActor"]) =
        (Value::Null, json!({ "name": "github", "userDisplayName": null }));
    let found = json!({ "data": { "issues": { "nodes": [issue(12.0, "completed"), second] } } });
    let (linear, server) = linear(vec![said("ask issues", found)]).await;
    let issues = linear.issues(&IssueQuery::plain(true, " eng-12 "), 50).await.unwrap().0;
    let first = &issues[0];
    assert_eq!((first.number, first.key.as_str(), first.author.as_str()), (12, "ENG-12", "anna"));
    assert_eq!(
        (first.closed, first.not_planned, first.labels.as_slice()),
        (true, false, ["bug".to_owned()].as_slice())
    );
    assert_eq!((issues[1].author.as_str(), issues[1].not_planned), ("github", true));
    linear.issues(&IssueQuery::plain(false, ""), 50).await.unwrap();
    let mine = IssueQuery {
        role: Some(IssueRole::Author),
        labels: vec!["bug".into()],
        assignee: Some("ben".into()),
        ..IssueQuery::default()
    };
    linear.issues(&mine, 50).await.unwrap();
    let mentioned = IssueQuery { role: Some(IssueRole::Mentioned), ..IssueQuery::default() };
    assert_eq!(linear.issues(&mentioned, 50).await.unwrap_err().reason, Some(Reason::NotOffered));
    let ended = json!(["completed", "canceled", "duplicate"]);
    let has = json!({ "containsIgnoreCase": "eng-12" });
    let searched = json!({
        "team": { "key": { "eq": "ENG" } }, "state": { "type": { "in": ended } },
        "or": [{ "title": has }, { "description": has }, { "number": { "eq": 12 } }],
    });
    let open = json!({ "team": { "key": { "eq": "ENG" } }, "state": { "type": { "nin": ended } } });
    let mine = json!({ "team": { "key": { "eq": "ENG" } }, "and": [
        { "creator": { "isMe": { "eq": true } } },
        { "assignee": { "displayName": { "eq": "ben" } } },
        { "labels": { "some": { "name": { "eq": "bug" } } } },
    ] });
    let ask = |filter: Value| ("ask issues".to_owned(), json!({ "filter": filter }));
    assert_eq!(asked(&server), [ask(searched), ask(open), ask(mine)]);
}

#[tokio::test]
async fn an_issue_says_what_was_said_and_what_waits_for_it() {
    let link = |key: &str, team: &str, state: &str| {
        let number: f64 = key.split_once('-').unwrap().1.parse().unwrap();
        json!({ "number": number, "identifier": key, "title": key, "url": format!("https://linear.app/acme/issue/{key}"),
            "state": { "type": state }, "team": { "key": team } })
    };
    let comment = |body: &str, at: &str| json!({ "body": body, "createdAt": at, "user": { "displayName": "ben" }, "botActor": null });
    let mut detail = issue(12.0, "started");
    detail["description"] = "It crashes".into();
    detail["parent"] = link("ENG-3", "ENG", "started");
    detail["children"] = json!({ "nodes": [link("ENG-13", "ENG", "completed")] });
    detail["relations"] = json!({ "nodes": [
        { "type": "blocks", "relatedIssue": link("OPS-4", "OPS", "backlog") },
        { "type": "related", "relatedIssue": link("ENG-5", "ENG", "backlog") },
    ] });
    detail["inverseRelations"] =
        json!({ "nodes": [{ "type": "blocks", "issue": link("ENG-6", "ENG", "started") }] });
    detail["comments"] = json!({ "nodes": [comment("Later", "2026-12-20T11:00:00Z"), comment("First", "2026-12-20T10:00:00Z")] });
    let (linear, server) = linear(vec![said("ask issue", json!({ "data": { "issue": detail } }))]).await;
    let found = linear.issue(12).await.unwrap();
    assert_eq!((found.body.as_str(), found.issue.as_ref().unwrap().comments), ("It crashes", 2));
    assert_eq!(found.remarks.iter().map(|it| it.body.as_str()).collect::<Vec<_>>(), ["First", "Later"]);
    assert_eq!(found.parent.unwrap().number, 3);
    assert!(found.parts[0].closed && found.parts[0].repository.is_empty());
    let other = &found.blocking[0];
    assert_eq!((found.blocking.len(), other.repository.as_str(), other.key.as_str()), (1, "OPS", "OPS-4"));
    assert_eq!(found.blocked_by[0].key, "ENG-6");
    assert_eq!(asked(&server), [("ask issue".into(), json!({ "id": "ENG-12" }))]);
}

#[tokio::test]
async fn an_issue_is_made_and_goes_through_the_states_of_its_team() {
    let state = |id: &str, kind: &str, position: f64| json!({ "id": id, "type": kind, "position": position });
    let states = json!({ "nodes": [
        state("shipped", "completed", 2.0), state("done", "completed", 1.0), state("backlog", "backlog", 0.0),
        state("no", "canceled", 5.0),
    ] });
    let of = json!({ "issue": { "id": "u12", "team": { "key": "ENG", "states": states } } });
    let (linear, server) = linear(vec![
        said(
            "ask teams",
            json!({ "data": { "teams": { "nodes": [{ "id": "t1", "key": "ENG", "name": "Engine" }] } } }),
        ),
        said(
            "ask issueCreate",
            json!({ "data": { "issueCreate": { "success": true, "issue": { "number": 14.0 } } } }),
        ),
        said("ask issue", json!({ "data": of })),
        said("ask issueUpdate", json!({ "data": { "issueUpdate": { "success": true } } })),
        said("ask commentCreate", json!({ "data": { "commentCreate": { "success": false } } })),
    ])
    .await;
    assert_eq!(linear.places().await.unwrap(), [("ENG".to_owned(), "Engine".to_owned())]);
    assert_eq!(linear.create_issue(" Crash ", "Why").await.unwrap(), 14);
    linear.change_issue(12, &IssueAct::Close { not_planned: false, duplicate: false }).await.unwrap();
    linear.change_issue(12, &IssueAct::Close { not_planned: true, duplicate: false }).await.unwrap();
    linear.change_issue(12, &IssueAct::Reopen).await.unwrap();
    linear.change_issue(12, &IssueAct::Rename { title: "Crash on start".into() }).await.unwrap();
    let failure = linear.change_issue(12, &IssueAct::Comment { body: "Hm".into() }).await.unwrap_err();
    assert_eq!(failure.message, "Linear did not make the change");
    let changed: Vec<Value> =
        asked(&server).into_iter().map(|it| it.1["input"].clone()).filter(|it| !it.is_null()).collect();
    assert_eq!(
        changed,
        [
            json!({ "teamId": "t1", "title": "Crash", "description": "Why" }),
            json!({ "stateId": "done" }),
            json!({ "stateId": "no" }),
            json!({ "stateId": "backlog" }),
            json!({ "title": "Crash on start" }),
            json!({ "issueId": "u12", "body": "Hm" }),
        ]
    );
}

#[tokio::test]
async fn an_issue_that_moved_away_is_left_alone_and_refusals_are_told() {
    let refused =
        json!({ "errors": [{ "message": "no", "extensions": { "code": "AUTHENTICATION_ERROR" } }] });
    let limit =
        json!({ "errors": [{ "message": "Rate limit exceeded", "extensions": { "code": "RATELIMITED" } }] });
    let (linear, server) = linear(vec![
        said("ask issue", json!({ "data": { "issue": { "id": "u1", "team": { "key": "OPS" } } } })),
        said("ask teams", refused),
        said("ask issues", limit),
    ])
    .await;
    let failure = linear.change_issue(12, &IssueAct::Reopen).await.unwrap_err();
    assert_eq!(failure.message, "Linear: ENG-12 is in another team now");
    assert_eq!(asked(&server).len(), 1);
    assert_eq!(linear.places().await.unwrap_err().reason, Some(Reason::NoLinearKey));
    assert_eq!(
        linear.issues(&IssueQuery::plain(false, ""), 50).await.unwrap_err().message,
        "Linear: Rate limit exceeded"
    );
}
