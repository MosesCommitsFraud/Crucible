//! The issues of a team in Linear.

use crucible_proto::{
    Failure, Issue, IssueAct, IssueCan, IssueDetail, IssueLink, IssueQuery, IssueRole, Label, Reason, Remark,
    Service, ServiceKey, is_me,
};
use serde_json::{Value, json};

use crate::keys;
use crate::read::{failed, instant, label, list, long, text};
use crate::run::Trouble;
use crate::tracker::number;
use crate::web::{self, Asked};

const SERVER: &str = "https://api.linear.app/graphql";
/// The kinds of states in which nobody works on an issue any more. Each team names its states itself.
const ENDED: [&str; 3] = ["completed", "canceled", "duplicate"];
const ISSUE: &str = "number identifier title url createdAt updatedAt completedAt canceledAt state{type} team{key} \
    creator{displayName} botActor{name userDisplayName} assignee{displayName} \
    labels(first:20){nodes{name color description}}";
/// As much as it gives at once.
const MOST: usize = 250;
const LINK: &str = "number identifier title url state{type} team{key}";

pub struct Linear {
    server: String,
    /// The key of the team, such as `ENG`.
    team: String,
    /// The header that says who asks, or `None` to take the one of the user's key.
    header: Option<String>,
    /// Which of the user's keys that is.
    account: String,
}

impl Linear {
    pub fn new(team: &str, account: &str) -> Self {
        Self {
            header: None,
            account: account.to_owned(),
            ..Self::through(SERVER.into(), String::new(), team)
        }
    }

    /// Asks this server, with this header.
    pub fn through(server: String, header: String, team: &str) -> Self {
        Self { server, team: team.to_uppercase(), header: Some(header), account: String::new() }
    }

    async fn ask(&self, query: &str, variables: Value) -> Result<Value, Failure> {
        let header = match &self.header {
            Some(header) => header.clone(),
            None => header(&keys::key(Service::Linear, &self.account).ok_or(Reason::NoLinearKey)?),
        };
        ask(&self.server, header, query, variables).await
    }

    fn called(&self, number: u64) -> String {
        format!("{}-{number}", self.team)
    }

    /// The key and name of each team.
    pub async fn places(&self) -> Result<Vec<(String, String)>, Failure> {
        let said = self.ask("query{teams(first:250){nodes{key name}}}", json!({})).await?;
        let teams = list(&said["teams"]["nodes"]).iter();
        Ok(teams.map(|it| (text(&it["key"]), text(&it["name"]))).filter(|it| !it.0.is_empty()).collect())
    }

    /// It does not say how much was said about each.
    pub async fn issues(&self, query: &IssueQuery, most: usize) -> Result<(Vec<Issue>, bool), Failure> {
        let mut filter = json!({ "team": { "key": { "eq": self.team } } });
        if let Some(closed) = query.closed {
            filter["state"] = json!({ "type": { (if closed { "in" } else { "nin" }): ENDED } });
        }
        let me = json!({ "isMe": { "eq": true } });
        let mut all: Vec<Value> = Vec::new();
        match query.role {
            Some(IssueRole::Assigned) => all.push(json!({ "assignee": me })),
            Some(IssueRole::Author) => all.push(json!({ "creator": me })),
            Some(IssueRole::Mentioned) => return Err(Reason::NotOffered.into()),
            None => {}
        }
        all.extend(query.assignee.as_deref().map(|it| {
            json!({ "assignee": if is_me(it) { me.clone() } else { json!({ "displayName": { "eq": it } }) } })
        }));
        all.extend(query.labels.iter().map(|it| json!({ "labels": { "some": { "name": { "eq": it } } } })));
        if !all.is_empty() {
            filter["and"] = all.into();
        }
        let search = query.words.trim();
        if !search.is_empty() {
            let has = json!({ "containsIgnoreCase": search });
            let number = number(search, &self.team).map(|it| json!({ "number": { "eq": it } }));
            let any = [json!({ "title": has }), json!({ "description": has })].into_iter().chain(number);
            filter["or"] = any.collect();
        }
        let (first, order) = ((most + 1).min(MOST), if query.newest { "createdAt" } else { "updatedAt" });
        let query = format!(
            "query($filter:IssueFilter!){{issues(first:{first},orderBy:{order},filter:$filter){{nodes{{{ISSUE}}}}}}}"
        );
        let said = self.ask(&query, json!({ "filter": filter })).await?;
        let mut found: Vec<Issue> = list(&said["issues"]["nodes"]).iter().filter_map(read).collect();
        let more = found.len() > most;
        found.truncate(most);
        Ok((found, more))
    }

    pub async fn issue(&self, number: u64) -> Result<IssueDetail, Failure> {
        let query = format!(
            "query($id:String!){{issue(id:$id){{{ISSUE} description parent{{{LINK}}} \
             children(first:100){{nodes{{{LINK}}}}} \
             relations(first:50){{nodes{{type relatedIssue{{{LINK}}}}}}} \
             inverseRelations(first:50){{nodes{{type issue{{{LINK}}}}}}} \
             comments(first:100,orderBy:createdAt){{nodes{{body createdAt user{{displayName}} \
             botActor{{name userDisplayName}}}}}}}}}}"
        );
        let said = self.ask(&query, json!({ "id": self.called(number) })).await?;
        let said = &said["issue"];
        // Of the relations only those in which one waits for the other.
        let waiting = |all: &Value, end: &str| {
            let all = list(&all["nodes"]).iter().filter(|it| it["type"] == "blocks");
            all.filter_map(|it| self.link(&it[end])).collect()
        };
        let mut remarks: Vec<Remark> = list(&said["comments"]["nodes"])
            .iter()
            .map(|it| Remark {
                author: who(&it["user"], &it["botActor"]),
                at: instant(&it["createdAt"]).unwrap_or_default(),
                body: long(&it["body"]),
                ..Remark::default()
            })
            .filter(|it| !it.body.trim().is_empty())
            .collect();
        remarks.sort_by_key(|it| it.at);
        let issue = read(said).ok_or_else(|| failed("Linear: no such issue"))?;
        Ok(IssueDetail {
            issue: Some(Box::new(Issue { comments: remarks.len().try_into().unwrap_or(u32::MAX), ..issue })),
            body: long(&said["description"]),
            remarks,
            parent: self.link(&said["parent"]),
            parts: list(&said["children"]["nodes"]).iter().filter_map(|it| self.link(it)).collect(),
            blocked_by: waiting(&said["inverseRelations"], "issue"),
            blocking: waiting(&said["relations"], "relatedIssue"),
            can: IssueCan { describe: true, ..IssueCan::default() },
            ..IssueDetail::default()
        })
    }

    fn link(&self, said: &Value) -> Option<IssueLink> {
        let team = text(&said["team"]["key"]);
        Some(IssueLink {
            number: count(&said["number"])?,
            title: text(&said["title"]),
            closed: ended(said),
            repository: if team == self.team { String::new() } else { team },
            url: text(&said["url"]),
            key: text(&said["identifier"]),
        })
    }

    pub async fn create_issue(&self, title: &str, body: &str) -> Result<u64, Failure> {
        let title = title.trim();
        if title.is_empty() {
            return Err(Reason::Unknown.into());
        }
        let query = "query($key:String!){teams(first:1,filter:{key:{eq:$key}}){nodes{id}}}";
        let said = self.ask(query, json!({ "key": self.team })).await?;
        let team = &said["teams"]["nodes"][0]["id"];
        if team.is_null() {
            return Err(failed(format!("Linear: no team {}", self.team)));
        }
        let query = "mutation($input:IssueCreateInput!){issueCreate(input:$input){success issue{number}}}";
        let input = json!({ "teamId": team, "title": title, "description": body });
        let said = self.ask(query, json!({ "input": input })).await?;
        count(&said["issueCreate"]["issue"]["number"]).ok_or_else(|| failed("Linear: no number"))
    }

    pub async fn change_issue(&self, number: u64, what: &IssueAct) -> Result<(), Failure> {
        let query =
            "query($id:String!){issue(id:$id){id team{key states(first:100){nodes{id type position}}}}}";
        let said = self.ask(query, json!({ "id": self.called(number) })).await?;
        let (issue, team) = (&said["issue"], &said["issue"]["team"]);
        // One that went to another team is still found by the number it had here.
        if team["key"] != self.team.as_str() {
            return Err(failed(format!("Linear: {} is in another team now", self.called(number))));
        }
        // The first state of the first of these kinds that the team has.
        let state = |kinds: &[&str]| {
            let states = list(&team["states"]["nodes"]);
            let place = |it: &&Value| it["position"].as_f64().unwrap_or_default();
            let first = |kind: &&str| {
                let of_kind = states.iter().filter(|it| it["type"] == **kind);
                of_kind.min_by(|a, b| place(a).total_cmp(&place(b))).map(|it| it["id"].clone())
            };
            kinds.iter().find_map(first).ok_or(Reason::NotOffered)
        };
        let input = match what {
            IssueAct::Comment { body } if body.trim().is_empty() => return Err(Reason::Unknown.into()),
            IssueAct::Comment { body } => {
                let query = "mutation($input:CommentCreateInput!){commentCreate(input:$input){success}}";
                let input = json!({ "issueId": issue["id"], "body": body });
                return self.ask(query, json!({ "input": input })).await.map(drop);
            }
            IssueAct::Close { duplicate: true, .. } => {
                json!({ "stateId": state(&["duplicate", "canceled"])? })
            }
            IssueAct::Close { not_planned: true, .. } => json!({ "stateId": state(&["canceled"])? }),
            IssueAct::Close { .. } => json!({ "stateId": state(&["completed"])? }),
            IssueAct::Reopen => json!({ "stateId": state(&["unstarted", "backlog", "triage", "started"])? }),
            IssueAct::Rename { title } if title.trim().is_empty() => return Err(Reason::Unknown.into()),
            IssueAct::Rename { title } => json!({ "title": title.trim() }),
            IssueAct::Describe { body } => json!({ "description": body }),
            IssueAct::React { .. } | IssueAct::Give { .. } => return Err(Reason::NotOffered.into()),
        };
        let query =
            "mutation($id:String!,$input:IssueUpdateInput!){issueUpdate(id:$id,input:$input){success}}";
        self.ask(query, json!({ "id": issue["id"], "input": input })).await.map(drop)
    }
}

/// Whose key it is.
pub async fn owner(key: &ServiceKey) -> Result<String, Failure> {
    let said = ask(SERVER, header(key), "query{viewer{displayName}}", json!({})).await?;
    Ok(text(&said["viewer"]["displayName"]))
}

/// A key goes as it is. Only what a program was given for a person would be a `Bearer`.
fn header(key: &ServiceKey) -> String {
    format!("Authorization: {}", key.token)
}

async fn ask(server: &str, header: String, query: &str, variables: Value) -> Result<Value, Failure> {
    let body = json!({ "query": query, "variables": variables }).to_string();
    let asked = Asked { method: "POST", url: server, headers: &[header], body: Some(&body) };
    let answer = web::send(asked).await.map_err(|trouble| match trouble {
        Trouble::Missing => failed("curl is missing"),
        Trouble::Failed(said) => failed(format!("Linear: {said}")),
    })?;
    let mut said: Value = serde_json::from_str(&answer.text).unwrap_or_default();
    // It answers with 400 where others have a status for it.
    let error = &said["errors"][0];
    let is = |code: &str| error["extensions"]["code"] == code;
    if matches!(answer.status, 401 | 403) || is("AUTHENTICATION_ERROR") {
        return Err(Reason::NoLinearKey.into());
    }
    if !error.is_null() || !(200..=299).contains(&answer.status) {
        let words = [&error["extensions"]["userPresentableMessage"], &error["message"]];
        let why = words.into_iter().find_map(Value::as_str);
        let why = why.map_or_else(|| format!("HTTP {}", answer.status), str::to_owned);
        return Err(failed(format!("Linear: {why}")));
    }
    let said = said["data"].take();
    // A change it did not make it tells only here.
    if said.as_object().is_some_and(|it| it.values().any(|it| it["success"] == false)) {
        return Err(failed("Linear did not make the change"));
    }
    Ok(said)
}

fn read(said: &Value) -> Option<Issue> {
    let tags: Vec<Label> = list(&said["labels"]["nodes"]).iter().filter_map(|it| label(it, "name")).collect();
    let over = instant(&said["completedAt"]).or_else(|| instant(&said["canceledAt"]));
    Some(Issue {
        number: count(&said["number"])?,
        title: text(&said["title"]),
        closed: ended(said),
        not_planned: ended(said) && said["state"]["type"] != "completed",
        author: who(&said["creator"], &said["botActor"]),
        labels: tags.iter().map(|it| it.name.clone()).collect(),
        tags,
        assignees: said["assignee"]["displayName"].as_str().map(str::to_owned).into_iter().collect(),
        created: instant(&said["createdAt"]),
        ended: over.filter(|_| ended(said)),
        duplicate: said["state"]["type"] == "duplicate",
        updated: instant(&said["updatedAt"]),
        url: text(&said["url"]),
        key: text(&said["identifier"]),
        ..Issue::default()
    })
}

fn ended(said: &Value) -> bool {
    ENDED.iter().any(|it| said["state"]["type"] == *it)
}

/// The person, or the program that did it for one.
fn who(person: &Value, program: &Value) -> String {
    let names = [&person["displayName"], &program["userDisplayName"], &program["name"]];
    names.into_iter().find_map(Value::as_str).unwrap_or_default().to_owned()
}

/// Its schema has all numbers as fractions.
fn count(said: &Value) -> Option<u64> {
    said.as_f64().filter(|it| *it >= 1.0).map(|it| it as u64)
}
