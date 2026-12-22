use crucible_proto::{
    Failure, Issue, IssueAct, IssueCan, IssueDetail, IssueLink, IssuePull, IssueQuery, IssueRole, Label,
    PullFacet, PullState, Reason, Remark, is_me,
};
use serde_json::{Value, json};

use super::{ALL, GitLab};
use crate::read::{each, failed, instant, label, list, long, query as query_of, text};

/// As much as GitLab gives at once.
const PAGE: usize = 100;

impl GitLab {
    pub async fn issues(&self, query: &IssueQuery, most: usize) -> Result<(Vec<Issue>, bool), Failure> {
        // GitLab does not look for those that mention somebody.
        if query.role == Some(IssueRole::Mentioned) {
            return Err(Reason::NotOffered.into());
        }
        let asks_for_me = query.role.is_some() || query.assignee.as_deref().is_some_and(is_me);
        let me = if asks_for_me { self.me().await } else { String::new() };
        if asks_for_me && me.is_empty() {
            return Err(Reason::NotOffered.into());
        }
        let author = if query.role == Some(IssueRole::Author) { me.as_str() } else { "" };
        let assignee = match query.assignee.as_deref() {
            Some(it) if !is_me(it) => it,
            None if query.role != Some(IssueRole::Assigned) => "",
            _ => &me,
        };
        let page = (most + 1).min(PAGE);
        let wanted = query_of(&[
            ("scope", "all"),
            ("state", query.closed.map_or("all", |it| if it { "closed" } else { "opened" })),
            ("order_by", if query.newest { "created_at" } else { "updated_at" }),
            ("sort", "desc"),
            ("per_page", &page.to_string()),
            ("with_labels_details", "true"),
            ("search", query.words.trim()),
            ("labels", &query.labels.join(",")),
            ("author_username", author),
            ("assignee_username", assignee),
        ]);
        let mut found: Vec<Issue> = Vec::new();
        for number in 1.. {
            let next = if number > 1 { format!("&page={number}") } else { String::new() };
            let said = self.ask(&self.at(&format!("issues?{wanted}{next}"))).await?;
            found.extend(list(&said).iter().filter_map(issue));
            if list(&said).len() < page || found.len() > most {
                break;
            }
        }
        // Both may be wanted at once, and only one can be said.
        if query.role == Some(IssueRole::Assigned) && assignee != me {
            found.retain(|it| it.assignees.contains(&me));
        }
        let more = found.len() > most;
        found.truncate(most);
        Ok((found, more))
    }

    fn issue_at(&self, number: u64, rest: &str) -> String {
        self.at(&format!("issues/{number}{rest}"))
    }

    pub async fn issue(&self, number: u64) -> Result<IssueDetail, Failure> {
        let paths = [
            "".to_owned(),
            format!("/notes?sort=asc&{ALL}"),
            "/links".to_owned(),
            "/related_merge_requests".to_owned(),
            "/closed_by".to_owned(),
        ];
        let paths = paths.map(|it| self.issue_at(number, &it));
        let (said, notes, links, related, closing) = tokio::join!(
            self.ask(&paths[0]),
            self.ask(&paths[1]),
            self.ask(&paths[2]),
            self.ask(&paths[3]),
            self.ask(&paths[4])
        );
        let (said, notes, links) = (said?, notes?, links.unwrap_or_default());
        let linked = |kind: &str| {
            let links = list(&links).iter().filter(|it| it["link_type"] == kind);
            links.filter_map(|it| link(it, &self.project)).collect()
        };
        let closing = closing.unwrap_or_default();
        let mut pulls: Vec<_> = list(&closing).iter().filter_map(|it| pull(it, true)).collect();
        for it in list(&related.unwrap_or_default()).iter().filter_map(|it| pull(it, false)) {
            if !pulls.iter().any(|known| known.url == it.url) {
                pulls.push(it);
            }
        }
        let page = text(&said["web_url"]);
        let mut remarks: Vec<Remark> = list(&notes).iter().filter_map(remark).collect();
        for it in &mut remarks {
            it.url = page.starts_with("https://").then(|| format!("{page}#note_{}", it.id));
        }
        Ok(IssueDetail {
            issue: issue(&said).map(Box::new),
            body: long(&said["description"]),
            remarks,
            // Everything is an issue there, so only what is more than that is worth a word.
            kind: said["issue_type"].as_str().filter(|it| *it != "issue").map(str::to_owned),
            blocked_by: linked("is_blocked_by"),
            blocking: linked("blocks"),
            pulls,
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
        // GitLab takes a comma between two labels.
        if labels.iter().any(|it| it.contains(',')) {
            return Err(Reason::Unknown.into());
        }
        let mut asked = json!({ "title": title, "description": body });
        if !labels.is_empty() {
            asked["labels"] = labels.join(",").into();
        }
        let mut ids = Vec::new();
        for name in assignees {
            ids.push(self.person(name).await?);
        }
        if !ids.is_empty() {
            asked["assignee_ids"] = json!(ids);
        }
        let made = self.send("POST", &self.at("issues"), &asked).await?;
        made["iid"].as_u64().ok_or_else(|| failed("GitLab: no number"))
    }

    pub async fn change_issue(&self, number: u64, act: &IssueAct) -> Result<(), Failure> {
        let state = |event: &str| json!({ "state_event": event });
        let path = self.issue_at(number, "");
        let asked = match act {
            IssueAct::Comment { body } => {
                let path = self.issue_at(number, "/notes");
                return self.send("POST", &path, &json!({ "body": body })).await.map(drop);
            }
            // GitLab does not tell why one is closed.
            IssueAct::Close { .. } => state("close"),
            IssueAct::Reopen => state("reopen"),
            IssueAct::Rename { title } => json!({ "title": title.trim() }),
            IssueAct::Describe { body } => json!({ "description": body }),
            IssueAct::Give { change } => {
                let name = change.name.trim();
                if name.is_empty() || name.contains(['\n', '\r', ',']) {
                    return Err(Reason::Unknown.into());
                }
                match change.facet {
                    PullFacet::Labels => {
                        json!({ (if change.on { "add_labels" } else { "remove_labels" }): name })
                    }
                    PullFacet::Assignees => self.people(&path, "assignees", "assignee_ids", change).await?,
                    PullFacet::Reviewers | PullFacet::Milestone => return Err(Reason::NotOffered.into()),
                }
            }
            IssueAct::React { .. } => return Err(Reason::NotOffered.into()),
        };
        self.send("PUT", &path, &asked).await.map(drop)
    }
}

fn issue(said: &Value) -> Option<Issue> {
    // A list tells all of each label, an issue by itself only their names.
    let read = |it: &Value| match it.as_str() {
        Some(name) => Some(Label { name: name.to_owned(), ..Label::default() }),
        None => label(it, "name"),
    };
    let tags: Vec<Label> = list(&said["labels"]).iter().filter_map(read).collect();
    let closed = said["state"] == "closed";
    Some(Issue {
        number: said["iid"].as_u64()?,
        title: text(&said["title"]),
        closed,
        author: text(&said["author"]["username"]),
        labels: tags.iter().map(|it| it.name.clone()).collect(),
        tags,
        assignees: each(&said["assignees"], "username"),
        created: instant(&said["created_at"]),
        ended: instant(&said["closed_at"]).filter(|_| closed),
        comments: said["user_notes_count"].as_u64().unwrap_or(0).try_into().unwrap_or(u32::MAX),
        updated: instant(&said["updated_at"]),
        url: text(&said["web_url"]),
        ..Issue::default()
    })
}

fn pull(said: &Value, closes: bool) -> Option<IssuePull> {
    let full = said["references"]["full"].as_str().unwrap_or_default();
    Some(IssuePull {
        number: said["iid"].as_u64()?,
        title: text(&said["title"]),
        url: said["web_url"].as_str().filter(|it| it.starts_with("https://"))?.to_owned(),
        repository: full.split('!').next().unwrap_or_default().to_owned(),
        state: match (said["state"].as_str()?, said["draft"] == true) {
            ("merged", _) => PullState::Merged,
            ("closed", _) => PullState::Closed,
            (_, true) => PullState::Draft,
            _ => PullState::Open,
        },
        closes,
    })
}

fn remark(said: &Value) -> Option<Remark> {
    let body = long(&said["body"]);
    // GitLab writes down as a remark what happened, too.
    (said["system"] != true && !body.trim().is_empty()).then(|| Remark {
        author: text(&said["author"]["username"]),
        at: instant(&said["created_at"]).unwrap_or_default(),
        body,
        id: said["id"].as_u64().map(|it| it.to_string()).unwrap_or_default(),
        ..Remark::default()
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
