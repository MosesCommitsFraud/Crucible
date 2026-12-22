//! Work items, which are called issues here. They belong to the project, not to one of its repositories.

use std::collections::HashMap;

use crucible_proto::{
    Failure, Issue, IssueAct, IssueCan, IssueDetail, IssueLink, IssueQuery, IssueRole, Label, PullFacet,
    Reason, Remark, is_me,
};
use serde_json::{Value, json};

use super::Azure;
use crate::html;
use crate::read::{failed, instant, list, long, part, text};

/// What a new one is, the first that the project has.
const KINDS: [&str; 5] = ["Issue", "Bug", "Task", "User Story", "Product Backlog Item"];
const FIELDS: &str = "System.Id,System.Title,System.State,System.CreatedBy,System.Tags,System.ChangedDate,\
    System.CommentCount,System.WorkItemType,System.AssignedTo,System.CreatedDate,\
    Microsoft.VSTS.Common.ClosedDate";
/// So many are told of at once.
const MOST: usize = 200;

/// The kinds of items a project has, each with its states and what they mean.
struct Kinds(Vec<Value>);

impl Kinds {
    fn states<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
        let states = self.0.iter().filter(move |it| it["name"] == kind).flat_map(|it| list(&it["states"]));
        states.filter_map(|it| Some((it["name"].as_str()?, it["category"].as_str()?)))
    }

    fn closed(&self, kind: &str, state: &str) -> bool {
        self.states(kind).any(|it| it.0 == state && ends(it.1))
    }
}

fn ends(category: &str) -> bool {
    matches!(category, "Completed" | "Removed")
}

impl Azure {
    async fn kinds(&self) -> Result<Kinds, Failure> {
        Ok(Kinds(self.all(&self.at("wit/workitemtypes")).await?))
    }

    pub async fn issues(&self, query: &IssueQuery, most: usize) -> Result<(Vec<Issue>, bool), Failure> {
        let kinds = self.kinds().await?;
        let mut ended: Vec<String> = kinds
            .0
            .iter()
            .flat_map(|it| list(&it["states"]))
            .filter(|it| it["category"].as_str().is_some_and(ends))
            .filter_map(|it| it["name"].as_str().map(quoted))
            .collect();
        ended.sort();
        ended.dedup();
        let mut wanted = "[System.TeamProject] = @project".to_owned();
        if let Some(closed) = query.closed
            && !ended.is_empty()
        {
            let not = if closed { "" } else { "NOT " };
            wanted.push_str(&format!(" AND [System.State] {not}IN ({})", ended.join(", ")));
        }
        match query.role {
            Some(IssueRole::Assigned) => wanted.push_str(" AND [System.AssignedTo] = @me"),
            Some(IssueRole::Author) => wanted.push_str(" AND [System.CreatedBy] = @me"),
            // Only those of the last days could be asked for.
            Some(IssueRole::Mentioned) => return Err(Reason::NotOffered.into()),
            None => {}
        }
        if let Some(it) = &query.assignee {
            let who = if is_me(it) { "@me".to_owned() } else { quoted(it) };
            wanted.push_str(&format!(" AND [System.AssignedTo] = {who}"));
        }
        for label in &query.labels {
            wanted.push_str(&format!(" AND [System.Tags] CONTAINS {}", quoted(label)));
        }
        let search = query.words.trim();
        if !search.is_empty() {
            wanted.push_str(&format!(" AND [System.Title] CONTAINS {}", quoted(search)));
        }
        let order = if query.newest { "System.CreatedDate" } else { "System.ChangedDate" };
        let asked = format!("SELECT [System.Id] FROM WorkItems WHERE {wanted} ORDER BY [{order}] DESC");
        let path = self.at(&format!("wit/wiql?$top={}", (most + 1).min(MOST)));
        let said = self.send("POST", &path, &json!({ "query": asked })).await?;
        let ids: Vec<u64> = list(&said["workItems"]).iter().filter_map(|it| it["id"].as_u64()).collect();
        let items = self.items(&ids).await?;
        // They come in the order of their numbers.
        let read = |id: &u64| self.read_item(items.get(id)?, &kinds);
        Ok((ids.iter().take(most).filter_map(read).collect(), ids.len() > most))
    }

    async fn items(&self, ids: &[u64]) -> Result<HashMap<u64, Value>, Failure> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let ids = ids.iter().take(MOST).map(u64::to_string).collect::<Vec<_>>().join(",");
        let said =
            self.all(&self.at(&format!("wit/workitems?ids={ids}&errorPolicy=omit&fields={FIELDS}"))).await?;
        Ok(said.into_iter().filter_map(|it| Some((it["id"].as_u64()?, it))).collect())
    }

    fn read_item(&self, said: &Value, kinds: &Kinds) -> Option<Issue> {
        let number = said["id"].as_u64()?;
        let fields = &said["fields"];
        let word = |name: &str| fields[name].as_str().unwrap_or_default();
        let closed = kinds.closed(word("System.WorkItemType"), word("System.State"));
        let labels = tags(fields);
        Some(Issue {
            number,
            title: text(&fields["System.Title"]),
            closed,
            not_planned: word("System.State") == "Removed",
            author: text(&fields["System.CreatedBy"]["displayName"]),
            tags: labels.iter().map(|it| Label { name: it.clone(), ..Label::default() }).collect(),
            labels,
            assignees: assigned(fields).into_iter().collect(),
            created: instant(&fields["System.CreatedDate"]),
            ended: instant(&fields["Microsoft.VSTS.Common.ClosedDate"]).filter(|_| closed),
            comments: fields["System.CommentCount"].as_u64().unwrap_or(0).try_into().unwrap_or(u32::MAX),
            updated: instant(&fields["System.ChangedDate"]),
            url: self.item_page(number),
            ..Issue::default()
        })
    }

    fn item_page(&self, number: u64) -> String {
        self.page(&format!("_workitems/edit/{number}"))
    }

    fn item(&self, number: u64) -> String {
        self.at(&format!("wit/workitems/{number}"))
    }

    fn comments(&self, number: u64, more: &str) -> String {
        self.at(&format!("wit/workItems/{number}/comments?api-version=7.1-preview.4{more}"))
    }

    pub async fn issue(&self, number: u64) -> Result<IssueDetail, Failure> {
        let paths = [
            format!("{}?$expand=relations", self.item(number)),
            self.comments(number, "&$top=200&order=asc"),
        ];
        let (said, comments, kinds) = tokio::join!(self.ask(&paths[0]), self.ask(&paths[1]), self.kinds());
        let (said, comments, kinds) = (said?, comments?, kinds?);
        let related = |kind: &str| -> Vec<u64> {
            let related = list(&said["relations"]).iter().filter(|it| it["rel"] == kind);
            related.filter_map(|it| it["url"].as_str()?.rsplit('/').next()?.parse().ok()).collect()
        };
        let [before, after, above, below] =
            ["Dependency-Reverse", "Dependency-Forward", "Hierarchy-Reverse", "Hierarchy-Forward"]
                .map(|it| related(&format!("System.LinkTypes.{it}")));
        let all: Vec<u64> = [&before, &after, &above, &below].into_iter().flatten().copied().collect();
        let known = self.items(&all).await.unwrap_or_default();
        let links = |ids: &[u64]| -> Vec<IssueLink> {
            ids.iter().filter_map(|id| self.read_item(known.get(id)?, &kinds)).map(link).collect()
        };
        Ok(IssueDetail {
            issue: self.read_item(&said, &kinds).map(Box::new),
            body: body(&said),
            remarks: list(&comments["comments"]).iter().filter_map(remark).collect(),
            kind: said["fields"]["System.WorkItemType"].as_str().map(str::to_owned),
            parent: links(&above).pop(),
            parts: links(&below),
            blocked_by: links(&before),
            blocking: links(&after),
            can: IssueCan { describe: true, give: true, ..IssueCan::default() },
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
        let kinds = self.kinds().await?;
        let there = |kind: &&&str| kinds.0.iter().any(|it| it["name"] == **kind && it["isDisabled"] != true);
        let kind = KINDS.iter().find(there).ok_or(Reason::NotOffered)?;
        let mut asked = vec![set("System.Title", title)];
        if !body.trim().is_empty() {
            asked.extend(described("System.Description", body));
        }
        if !labels.is_empty() {
            asked.push(set("System.Tags", &labels.join("; ")));
        }
        // It takes only one.
        asked.extend(assignees.first().map(|it| set("System.AssignedTo", it)));
        let path = self.at(&format!("wit/workitems/${}", part(kind)));
        let made = self.send("POST", &path, &asked.into()).await?;
        made["id"].as_u64().ok_or_else(|| failed("Azure DevOps: no number"))
    }

    pub async fn change_issue(&self, number: u64, act: &IssueAct) -> Result<(), Failure> {
        let change = match act {
            IssueAct::Comment { body } => {
                let path = self.comments(number, "&format=markdown");
                return self.send("POST", &path, &json!({ "text": body })).await.map(drop);
            }
            IssueAct::Rename { title } => vec![set("System.Title", title.trim())],
            IssueAct::Describe { body } => {
                let said = self.ask(&self.item(number)).await?;
                described(body_of(&said).unwrap_or("System.Description"), body).into()
            }
            IssueAct::Give { change } => {
                let name = change.name.trim();
                if name.is_empty() || name.contains(';') {
                    return Err(Reason::Unknown.into());
                }
                let fields = self.ask(&self.item(number)).await?["fields"].take();
                match change.facet {
                    PullFacet::Labels => {
                        let mut tags = tags(&fields);
                        tags.retain(|it| it != name);
                        tags.extend(change.on.then(|| name.to_owned()));
                        vec![set("System.Tags", &tags.join("; "))]
                    }
                    PullFacet::Assignees if change.on => vec![set("System.AssignedTo", name)],
                    PullFacet::Assignees if assigned(&fields).as_deref() == Some(name) => {
                        vec![set("System.AssignedTo", "")]
                    }
                    PullFacet::Assignees => return Ok(()),
                    PullFacet::Reviewers | PullFacet::Milestone => return Err(Reason::NotOffered.into()),
                }
            }
            IssueAct::React { .. } => return Err(Reason::NotOffered.into()),
            IssueAct::Close { .. } | IssueAct::Reopen => {
                let path = self.item(number);
                let (said, kinds) = tokio::join!(self.ask(&path), self.kinds());
                let (said, kinds) = (said?, kinds?);
                let kind = said["fields"]["System.WorkItemType"].as_str().unwrap_or_default();
                let wanted = match act {
                    IssueAct::Close { not_planned, duplicate } if *not_planned || *duplicate => {
                        ["Removed", "Completed"]
                    }
                    IssueAct::Close { .. } => ["Completed", "Completed"],
                    _ => ["Proposed", "InProgress"],
                };
                let state = wanted.iter().find_map(|wanted| kinds.states(kind).find(|it| it.1 == *wanted));
                vec![set("System.State", state.ok_or(Reason::NotOffered)?.0)]
            }
        };
        self.send("PATCH", &self.item(number), &change.into()).await.map(drop)
    }
}

/// In a question a quote stands twice.
fn quoted(said: &str) -> String {
    format!("'{}'", said.replace('\'', "''"))
}

fn set(field: &str, value: &str) -> Value {
    json!({ "op": "add", "path": format!("/fields/{field}"), "value": value })
}

fn tags(fields: &Value) -> Vec<String> {
    let all = fields["System.Tags"].as_str().unwrap_or_default().split(';').map(str::trim);
    all.filter(|it| !it.is_empty()).map(str::to_owned).collect()
}

fn assigned(fields: &Value) -> Option<String> {
    fields["System.AssignedTo"]["displayName"].as_str().map(str::to_owned)
}

fn described(field: &str, body: &str) -> [Value; 2] {
    let format =
        json!({ "op": "add", "path": format!("/multilineFieldsFormat/{field}"), "value": "Markdown" });
    [set(field, body), format]
}

/// The field with the description. Bugs keep it in another one.
fn body_of(said: &Value) -> Option<&'static str> {
    let filled = |name: &&str| said["fields"][*name].as_str().is_some_and(|it| !it.is_empty());
    ["System.Description", "Microsoft.VSTS.TCM.ReproSteps"].into_iter().find(filled)
}

fn body(said: &Value) -> String {
    let Some(field) = body_of(said) else { return String::new() };
    written(&said["fields"][field], &said["multilineFieldsFormat"][field])
}

/// Newer texts are kept as they were written, older ones as a page.
fn written(said: &Value, format: &Value) -> String {
    let as_written = format.as_str().is_some_and(|it| it.eq_ignore_ascii_case("markdown"));
    if as_written { long(said) } else { long(&html::plain(said.as_str().unwrap_or_default()).into()) }
}

fn remark(said: &Value) -> Option<Remark> {
    let body = written(&said["text"], &said["format"]);
    (!body.trim().is_empty() && said["isDeleted"] != true).then(|| Remark {
        author: text(&said["createdBy"]["displayName"]),
        at: instant(&said["createdDate"]).unwrap_or_default(),
        body,
        ..Remark::default()
    })
}

fn link(it: Issue) -> IssueLink {
    IssueLink {
        number: it.number,
        title: it.title,
        closed: it.closed,
        repository: String::new(),
        url: it.url,
        key: it.key,
    }
}
