use crucible_proto::{Failure, Issue, IssueAct, IssueDetail, IssueLink, Remark};
use serde_json::{Value, json};

use super::{ALL, GitLab, MOST};
use crate::read::{failed, instant, list, long, query, text};

impl GitLab {
    pub async fn issues(&self, closed: bool, search: &str) -> Result<Vec<Issue>, Failure> {
        let wanted = query(&[
            ("state", if closed { "closed" } else { "opened" }),
            ("order_by", "updated_at"),
            ("sort", "desc"),
            ("per_page", MOST),
            ("search", search.trim()),
        ]);
        let said = self.ask(&self.at(&format!("issues?{wanted}"))).await?;
        Ok(list(&said).iter().filter_map(issue).collect())
    }

    fn issue_at(&self, number: u64, rest: &str) -> String {
        self.at(&format!("issues/{number}{rest}"))
    }

    pub async fn issue(&self, number: u64) -> Result<IssueDetail, Failure> {
        let paths = ["".to_owned(), format!("/notes?sort=asc&{ALL}"), "/links".to_owned()];
        let paths = paths.map(|it| self.issue_at(number, &it));
        let (said, notes, links) =
            tokio::join!(self.ask(&paths[0]), self.ask(&paths[1]), self.ask(&paths[2]));
        let (said, notes, links) = (said?, notes?, links.unwrap_or_default());
        let linked = |kind: &str| {
            let links = list(&links).iter().filter(|it| it["link_type"] == kind);
            links.filter_map(|it| link(it, &self.project)).collect()
        };
        Ok(IssueDetail {
            issue: issue(&said).map(Box::new),
            body: long(&said["description"]),
            remarks: list(&notes).iter().filter_map(remark).collect(),
            // Everything is an issue there, so only what is more than that is worth a word.
            kind: said["issue_type"].as_str().filter(|it| *it != "issue").map(str::to_owned),
            blocked_by: linked("is_blocked_by"),
            blocking: linked("blocks"),
            ..IssueDetail::default()
        })
    }

    pub async fn create_issue(&self, title: &str, body: &str) -> Result<u64, Failure> {
        let asked = json!({ "title": title, "description": body });
        let made = self.send("POST", &self.at("issues"), &asked).await?;
        made["iid"].as_u64().ok_or_else(|| failed("GitLab: no number"))
    }

    pub async fn change_issue(&self, number: u64, act: &IssueAct) -> Result<(), Failure> {
        let state = |event: &str| json!({ "state_event": event });
        let asked = match act {
            IssueAct::Comment { body } => {
                let path = self.issue_at(number, "/notes");
                return self.send("POST", &path, &json!({ "body": body })).await.map(drop);
            }
            // GitLab does not tell why one is closed.
            IssueAct::Close { .. } => state("close"),
            IssueAct::Reopen => state("reopen"),
            IssueAct::Rename { title } => json!({ "title": title.trim() }),
        };
        self.send("PUT", &self.issue_at(number, ""), &asked).await.map(drop)
    }
}

fn issue(said: &Value) -> Option<Issue> {
    let labels = list(&said["labels"]).iter().filter_map(Value::as_str);
    Some(Issue {
        number: said["iid"].as_u64()?,
        title: text(&said["title"]),
        closed: said["state"] == "closed",
        not_planned: false,
        author: text(&said["author"]["username"]),
        labels: labels.map(str::to_owned).collect(),
        comments: said["user_notes_count"].as_u64().unwrap_or(0).try_into().unwrap_or(u32::MAX),
        updated: instant(&said["updated_at"]),
        url: text(&said["web_url"]),
        pinned: false,
        key: String::new(),
    })
}

fn remark(said: &Value) -> Option<Remark> {
    let body = long(&said["body"]);
    // GitLab writes down as a remark what happened, too.
    (said["system"] != true && !body.trim().is_empty()).then(|| Remark {
        author: text(&said["author"]["username"]),
        at: instant(&said["created_at"]).unwrap_or_default(),
        body,
        review: None,
        on: None,
    })
}

fn link(said: &Value, own: &str) -> Option<IssueLink> {
    // Such as `team/app#12`.
    let full = said["references"]["full"].as_str().unwrap_or_default();
    let repository = full.split('#').next().unwrap_or_default();
    Some(IssueLink {
        number: said["iid"].as_u64()?,
        title: text(&said["title"]),
        closed: said["state"] == "closed",
        repository: if repository.eq_ignore_ascii_case(own) { "" } else { repository }.to_owned(),
        url: text(&said["web_url"]),
        key: String::new(),
    })
}
