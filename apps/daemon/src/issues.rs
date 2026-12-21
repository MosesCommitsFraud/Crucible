//! The issues of a project on its forge, read and changed through `gh` like everything else there.

use std::path::Path;

use crucible_proto::{Failure, FailureKind, Issue, IssueAct, IssueDetail, Reason, Remark};
use serde_json::Value;

use crate::forge::{act, ask, instant};

/// More than anybody scrolls through. The rest is on the forge.
const MOST: &str = "50";
/// Nobody reads more than this of one text here, and it is sent to a window.
const LONGEST: usize = 60_000;
const FIELDS: &str = "number,title,state,stateReason,author,labels,comments,updatedAt,url";

/// Those that are open, or closed, the ones updated last first.
pub async fn list(folder: &Path, closed: bool, search: &str) -> Result<Vec<Issue>, Failure> {
    let state = if closed { "closed" } else { "open" };
    let search = format!("{} sort:updated-desc", search.trim());
    let all =
        ["issue", "list", "--state", state, "--search", search.trim(), "--limit", MOST, "--json", FIELDS];
    let said = ask(folder, &all).await?;
    Ok(said.as_array().map_or(&[][..], Vec::as_slice).iter().filter_map(read).collect())
}

fn read(said: &Value) -> Option<Issue> {
    let text = |it: &Value| it.as_str().unwrap_or_default().to_owned();
    let labels = said["labels"].as_array().map_or(&[][..], Vec::as_slice);
    Some(Issue {
        number: said["number"].as_u64()?,
        title: text(&said["title"]),
        closed: said["state"].as_str() == Some("CLOSED"),
        not_planned: said["stateReason"].as_str() == Some("NOT_PLANNED"),
        author: text(&said["author"]["login"]),
        labels: labels.iter().map(|it| text(&it["name"])).filter(|it| !it.is_empty()).collect(),
        // The list counts them, or holds them all.
        comments: said["comments"]
            .as_array()
            .map_or_else(|| said["comments"].as_u64().unwrap_or(0), |it| it.len() as u64)
            .try_into()
            .unwrap_or(u32::MAX),
        updated: said["updatedAt"].as_str().and_then(instant),
        url: text(&said["url"]),
    })
}

pub async fn detail(folder: &Path, number: u64) -> Result<IssueDetail, Failure> {
    let said = ask(folder, &["issue", "view", &number.to_string(), "--json", "body,comments"]).await?;
    Ok(read_detail(&said))
}

fn read_detail(said: &Value) -> IssueDetail {
    let cut = |it: &Value| it.as_str().unwrap_or_default().chars().take(LONGEST).collect::<String>();
    let comments = said["comments"].as_array().map_or(&[][..], Vec::as_slice);
    let mut remarks: Vec<Remark> = comments
        .iter()
        .map(|it| Remark {
            author: it["author"]["login"].as_str().unwrap_or_default().to_owned(),
            at: it["createdAt"].as_str().and_then(instant).unwrap_or_default(),
            body: cut(&it["body"]),
            review: None,
            on: None,
        })
        .filter(|it| !it.body.trim().is_empty())
        .collect();
    remarks.sort_by_key(|it| it.at);
    IssueDetail { body: cut(&said["body"]), remarks }
}

/// Makes one, and says its number.
pub async fn create(folder: &Path, title: &str, body: &str) -> Result<u64, Failure> {
    let title = title.trim();
    if title.is_empty() {
        return Err(Reason::Unknown.into());
    }
    // The API answers with the issue, and so with its number.
    let (title, body) = (format!("title={title}"), format!("body={body}"));
    let path = "repos/{owner}/{repo}/issues";
    let made = ask(folder, &["api", path, "--method", "POST", "-f", &title, "-f", &body]).await?;
    made["number"].as_u64().ok_or_else(|| Failure::new(FailureKind::Internal, "gh: no number"))
}

pub async fn change(folder: &Path, number: u64, what: &IssueAct) -> Result<(), Failure> {
    let number = number.to_string();
    let done = match what {
        IssueAct::Comment { body } if body.trim().is_empty() => return Err(Reason::Unknown.into()),
        IssueAct::Comment { body } => {
            act(folder, &["issue", "comment", &number, "--body-file", "-"], body).await
        }
        IssueAct::Close { not_planned } => {
            let reason = if *not_planned { "not planned" } else { "completed" };
            act(folder, &["issue", "close", &number, "--reason", reason], "").await
        }
        IssueAct::Reopen => act(folder, &["issue", "reopen", &number], "").await,
        IssueAct::Rename { title } if title.trim().is_empty() => return Err(Reason::Unknown.into()),
        IssueAct::Rename { title } => {
            act(folder, &["issue", "edit", &number, "--title", title.trim()], "").await
        }
    };
    done.map_err(|error| refused(&error))
}

fn refused(error: &anyhow::Error) -> Failure {
    Failure::new(FailureKind::Internal, format!("{error:#}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_issue_is_read_as_the_forge_lists_it() {
        let said = serde_json::json!({
            "number": 7, "title": "Crash", "state": "CLOSED", "stateReason": "NOT_PLANNED",
            "author": { "login": "anna" }, "labels": [{ "name": "bug" }, { "name": "" }],
            "comments": [{}, {}], "updatedAt": "2026-12-20T09:00:00Z", "url": "https://example.invalid/7"
        });
        let issue = read(&said).unwrap();
        assert_eq!((issue.number, issue.closed, issue.not_planned, issue.comments), (7, true, true, 2));
        assert_eq!((issue.author.as_str(), issue.labels.as_slice()), ("anna", ["bug".to_owned()].as_slice()));
        assert!(read(&serde_json::json!({ "title": "no number" })).is_none());
    }

    #[test]
    fn comments_come_the_oldest_first_and_empty_ones_not_at_all() {
        let said = serde_json::json!({
            "body": "What happened",
            "comments": [
                { "author": { "login": "b" }, "createdAt": "2026-12-20T10:00:00Z", "body": "later" },
                { "author": { "login": "a" }, "createdAt": "2026-12-20T09:00:00Z", "body": "first" },
                { "author": { "login": "c" }, "createdAt": "2026-12-20T11:00:00Z", "body": " " },
            ]
        });
        let detail = read_detail(&said);
        let said: Vec<_> = detail.remarks.iter().map(|it| it.body.as_str()).collect();
        assert_eq!((detail.body.as_str(), said.as_slice()), ("What happened", ["first", "later"].as_slice()));
    }
}
