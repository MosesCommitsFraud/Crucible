use std::cmp::Reverse;

use crucible_proto::{
    Failure, Issue, IssueAct, IssueCan, IssueDetail, IssueLink, IssueQuery, IssueRole, Reason, Remark, is_me,
};
use serde_json::{Value, json};

use super::{Forgejo, MOST};
use crate::read::{each, failed, instant, label, list, long, query as query_of, text};

/// As many as [`MOST`] says, and as many of them as a list may take.
const PAGE: usize = 50;
const PAGES: usize = 5;

impl Forgejo {
    pub async fn issues(&self, query: &IssueQuery, most: usize) -> Result<(Vec<Issue>, bool), Failure> {
        let state = query.closed.map_or("all", |it| if it { "closed" } else { "open" });
        let me = if asks_for_me(query) { self.me().await } else { String::new() };
        if asks_for_me(query) && me.is_empty() {
            return Err(Reason::NotOffered.into());
        }
        let of = |role: IssueRole| if query.role == Some(role) { me.as_str() } else { "" };
        let assignee = query.assignee.as_deref().map_or("", |it| if is_me(it) { &me } else { it });
        let assigned = [of(IssueRole::Assigned), assignee].into_iter().find(|it| !it.is_empty());
        let wanted = query_of(&[
            ("type", "issues"),
            ("state", state),
            ("q", query.words.trim()),
            ("labels", &query.labels.join(",")),
            ("created_by", of(IssueRole::Author)),
            ("assigned_by", assigned.unwrap_or_default()),
            ("mentioned_by", of(IssueRole::Mentioned)),
        ]);
        let (mut found, mut more) = (Vec::new(), false);
        for page in 1..=PAGES {
            let next = if page > 1 { format!("&page={page}") } else { String::new() };
            let said = self.ask(&self.at(&format!("issues?{wanted}&{MOST}{next}"))).await?;
            more = list(&said).len() >= PAGE;
            // Some versions take one that has any of the labels.
            let fits = |it: &Issue| {
                query.labels.iter().all(|label| it.labels.contains(label))
                    && (assignee.is_empty() || it.assignees.iter().any(|it| it == assignee))
            };
            found.extend(list(&said).iter().filter_map(issue).filter(fits));
            if !more || found.len() > most {
                break;
            }
        }
        found.sort_by_key(|it| Reverse(if query.newest { it.created } else { it.updated }));
        more |= found.len() > most;
        found.truncate(most);
        Ok((found, more))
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
            can: IssueCan { reasons: false, describe: true, give: true, ..IssueCan::default() },
            ..IssueDetail::default()
        })
    }

    pub async fn create_issue(
        &self,
        title: &str,
        body: &str,
        labels: &[String],
        assignees: &[String],
    ) -> Result<u64, Failure> {
        let mut asked = json!({ "title": title, "body": body });
        if !assignees.is_empty() {
            asked["assignees"] = json!(assignees);
        }
        if !labels.is_empty() {
            let known = self.labels().await?;
            let id = |name: &String| known.iter().find(|it| it["name"] == *name)?["id"].as_u64();
            let ids: Option<Vec<u64>> = labels.iter().map(id).collect();
            asked["labels"] = json!(ids.ok_or(Reason::Unknown)?);
        }
        let made = self.send("POST", &self.at("issues"), &asked).await?;
        made["number"].as_u64().ok_or_else(|| failed(format!("{}: no number", self.host)))
    }

    pub async fn change_issue(&self, number: u64, act: &IssueAct) -> Result<(), Failure> {
        let asked = match act {
            IssueAct::Comment { body } => {
                let path = self.issue_at(number, "/comments");
                return self.send("POST", &path, &json!({ "body": body })).await.map(drop);
            }
            // An issue and a pull request take them in the same way.
            IssueAct::Give { change } => return self.edit(number, change).await,
            // It does not tell why one is closed.
            IssueAct::Close { .. } => json!({ "state": "closed" }),
            IssueAct::Reopen => json!({ "state": "open" }),
            IssueAct::Rename { title } => json!({ "title": title.trim() }),
            IssueAct::Describe { body } => json!({ "body": body }),
            IssueAct::React { .. } => return Err(Reason::NotOffered.into()),
        };
        self.send("PATCH", &self.issue_at(number, ""), &asked).await.map(drop)
    }
}

/// Whether it takes the name of whoever is signed in.
fn asks_for_me(query: &IssueQuery) -> bool {
    query.role.is_some() || query.assignee.as_deref().is_some_and(is_me)
}

fn issue(said: &Value) -> Option<Issue> {
    let closed = said["state"] == "closed";
    Some(Issue {
        number: said["number"].as_u64()?,
        title: text(&said["title"]),
        closed,
        author: text(&said["user"]["login"]),
        labels: each(&said["labels"], "name"),
        tags: list(&said["labels"]).iter().filter_map(|it| label(it, "name")).collect(),
        assignees: each(&said["assignees"], "login"),
        created: instant(&said["created_at"]),
        ended: instant(&said["closed_at"]).filter(|_| closed),
        comments: said["comments"].as_u64().unwrap_or(0).try_into().unwrap_or(u32::MAX),
        updated: instant(&said["updated_at"]),
        url: text(&said["html_url"]),
        pinned: said["pin_order"].as_u64().is_some_and(|it| it > 0),
        ..Issue::default()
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
