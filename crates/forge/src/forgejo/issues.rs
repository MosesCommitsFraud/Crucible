use crucible_proto::{Failure, Issue, IssueAct, IssueDetail, IssueLink, Remark};
use serde_json::{Value, json};

use super::{Forgejo, MOST};
use crate::read::{each, failed, instant, list, long, query, text};

impl Forgejo {
    pub async fn issues(&self, closed: bool, search: &str) -> Result<Vec<Issue>, Failure> {
        let state = if closed { "closed" } else { "open" };
        let wanted = query(&[("type", "issues"), ("state", state), ("q", search.trim())]);
        let said = self.ask(&self.at(&format!("issues?{wanted}&{MOST}"))).await?;
        let mut all: Vec<Issue> = list(&said).iter().filter_map(issue).collect();
        all.sort_by_key(|it| std::cmp::Reverse(it.updated));
        Ok(all)
    }

    pub async fn issue(&self, number: u64) -> Result<IssueDetail, Failure> {
        let paths = ["", "/comments", "/dependencies", "/blocks"].map(|it| self.issue_at(number, it));
        let (said, comments, before, after) =
            tokio::join!(self.ask(&paths[0]), self.ask(&paths[1]), self.ask(&paths[2]), self.ask(&paths[3]));
        let (said, comments) = (said?, comments?);
        // A project may have them switched off.
        let linked = |said: Result<Value, Failure>| {
            let said = said.unwrap_or_default();
            list(&said).iter().filter_map(|it| link(it, &self.project)).collect()
        };
        Ok(IssueDetail {
            issue: issue(&said).map(Box::new),
            body: long(&said["body"]),
            remarks: list(&comments).iter().filter_map(remark).collect(),
            blocked_by: linked(before),
            blocking: linked(after),
            ..IssueDetail::default()
        })
    }

    pub async fn create_issue(&self, title: &str, body: &str) -> Result<u64, Failure> {
        let asked = json!({ "title": title, "body": body });
        let made = self.send("POST", &self.at("issues"), &asked).await?;
        made["number"].as_u64().ok_or_else(|| failed(format!("{}: no number", self.host)))
    }

    pub async fn change_issue(&self, number: u64, act: &IssueAct) -> Result<(), Failure> {
        let asked = match act {
            IssueAct::Comment { body } => {
                let path = self.issue_at(number, "/comments");
                return self.send("POST", &path, &json!({ "body": body })).await.map(drop);
            }
            // It does not tell why one is closed.
            IssueAct::Close { .. } => json!({ "state": "closed" }),
            IssueAct::Reopen => json!({ "state": "open" }),
            IssueAct::Rename { title } => json!({ "title": title.trim() }),
        };
        self.send("PATCH", &self.issue_at(number, ""), &asked).await.map(drop)
    }
}

fn issue(said: &Value) -> Option<Issue> {
    Some(Issue {
        number: said["number"].as_u64()?,
        title: text(&said["title"]),
        closed: said["state"] == "closed",
        not_planned: false,
        author: text(&said["user"]["login"]),
        labels: each(&said["labels"], "name"),
        comments: said["comments"].as_u64().unwrap_or(0).try_into().unwrap_or(u32::MAX),
        updated: instant(&said["updated_at"]),
        url: text(&said["html_url"]),
        pinned: said["pin_order"].as_u64().is_some_and(|it| it > 0),
        key: String::new(),
    })
}

/// What somebody wrote below an issue or a pull request.
pub fn remark(said: &Value) -> Option<Remark> {
    let body = long(&said["body"]);
    (!body.trim().is_empty()).then(|| Remark {
        author: text(&said["user"]["login"]),
        at: instant(&said["created_at"]).unwrap_or_default(),
        body,
        id: said["id"].as_u64().map(|it| it.to_string()).unwrap_or_default(),
        url: said["html_url"].as_str().filter(|it| it.starts_with("https://")).map(str::to_owned),
        ..Remark::default()
    })
}

fn link(said: &Value, own: &str) -> Option<IssueLink> {
    let repository = said["repository"]["full_name"].as_str().unwrap_or_default();
    Some(IssueLink {
        number: said["number"].as_u64()?,
        title: text(&said["title"]),
        closed: said["state"] == "closed",
        repository: if repository.eq_ignore_ascii_case(own) { "" } else { repository }.to_owned(),
        url: text(&said["html_url"]),
        key: String::new(),
    })
}
