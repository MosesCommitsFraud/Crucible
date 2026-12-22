//! The issues of a project in Jira, as Atlassian runs it.

mod rich;

use crucible_proto::{
    Failure, Issue, IssueAct, IssueCan, IssueDetail, IssueLink, IssueQuery, IssueRole, Label, Reason, Remark,
    Service, ServiceKey, is_me,
};
use serde_json::{Value, json};

use crate::keys;
use crate::read::{failed, instant, list, part, text};
use crate::run::Trouble;
use crate::tracker::number;
use crate::web::{self, Asked};

const FIELDS: [&str; 9] = [
    "summary",
    "status",
    "resolution",
    "reporter",
    "labels",
    "updated",
    "assignee",
    "created",
    "resolutiondate",
];
/// As many issues as it tells of at once.
const MOST: usize = 100;
/// Words in the name of a state, a step or a resolution that say an issue was not done.
const NOT_DONE: [&str; 9] =
    ["won't", "wont", "cancel", "declin", "reject", "duplicate", "reproduce", "invalid", "abandon"];
/// So many projects are listed, in pages of [`PAGE`].
const PAGES: usize = 5;
const PAGE: usize = 50;

pub struct Jira {
    /// The key of the project, such as `ENG`.
    project: String,
    /// The site and the header that says who asks, or `None` to take those of the user's token.
    access: Option<(String, String)>,
    /// Which of the user's tokens that is.
    account: String,
}

impl Jira {
    pub fn new(project: &str, account: &str) -> Self {
        Self { project: project.to_uppercase(), access: None, account: account.to_owned() }
    }

    /// Asks this site, with this header.
    pub fn through(site: String, header: String, project: &str) -> Self {
        Self { access: Some((site, header)), ..Self::new(project, "") }
    }

    fn access(&self) -> Result<(String, String), Failure> {
        match &self.access {
            Some(access) => Ok(access.clone()),
            None => {
                let key = keys::key(Service::Jira, &self.account).ok_or(Reason::NoJiraKey)?;
                Ok((key.site.clone(), keys::header(&key)))
            }
        }
    }

    async fn ask(&self, path: &str) -> Result<Value, Failure> {
        self.send("GET", path, None).await
    }

    async fn send(&self, method: &str, path: &str, body: Option<Value>) -> Result<Value, Failure> {
        let (site, header) = self.access()?;
        send(&site, header, method, path, body).await
    }

    fn called(&self, number: u64) -> String {
        format!("{}-{number}", self.project)
    }

    /// The key and name of each project.
    pub async fn places(&self) -> Result<Vec<(String, String)>, Failure> {
        let mut places = Vec::new();
        for page in 0..PAGES {
            let path = format!("project/search?orderBy=name&maxResults={PAGE}&startAt={}", page * PAGE);
            let said = self.ask(&path).await?;
            let found = list(&said["values"]);
            places.extend(found.iter().map(|it| (text(&it["key"]), text(&it["name"]))));
            if found.len() < PAGE {
                break;
            }
        }
        Ok(places)
    }

    /// It does not say how much was said about each.
    pub async fn issues(&self, query: &IssueQuery, most: usize) -> Result<(Vec<Issue>, bool), Failure> {
        let mut wanted = vec![format!("project = {}", quoted(&self.project))];
        if let Some(closed) = query.closed {
            wanted.push(format!("statusCategory {} Done", if closed { "=" } else { "!=" }));
        }
        match query.role {
            Some(IssueRole::Assigned) => wanted.push("assignee = currentUser()".into()),
            Some(IssueRole::Author) => wanted.push("reporter = currentUser()".into()),
            Some(IssueRole::Mentioned) => return Err(Reason::NotOffered.into()),
            None => {}
        }
        wanted.extend(query.assignee.as_deref().map(|it| {
            if is_me(it) { "assignee = currentUser()".into() } else { format!("assignee = {}", quoted(it)) }
        }));
        wanted.extend(query.labels.iter().map(|it| format!("labels = {}", quoted(it))));
        let search = query.words.trim();
        let number = number(search, &self.project).map(|it| self.called(it));
        if let Some(key) = &number {
            // Asked by itself: it refuses a search for a number that no issue has.
            let path = format!("issue/{key}?fields={}", FIELDS.join(","));
            if let Ok(said) = self.ask(&path).await {
                let found =
                    self.read(&said)?.filter(|it| query.closed.is_none_or(|closed| it.closed == closed));
                return Ok((found.into_iter().collect(), false));
            }
        }
        if !search.is_empty() {
            wanted.push(format!("text ~ {}", quoted(search)));
        }
        let order = if query.newest { "created" } else { "updated" };
        let asked = format!("{} ORDER BY {order} DESC", wanted.join(" AND "));
        let body = json!({ "jql": asked, "maxResults": (most + 1).min(MOST), "fields": FIELDS });
        let said = self.send("POST", "search/jql", Some(body)).await?;
        let found = list(&said["issues"]).iter().filter_map(|it| self.read(it).transpose());
        let mut found = found.collect::<Result<Vec<_>, _>>()?;
        let more = found.len() > most;
        found.truncate(most);
        Ok((found, more))
    }

    pub async fn issue(&self, number: u64) -> Result<IssueDetail, Failure> {
        let key = self.called(number);
        let path = format!(
            "issue/{key}?fields={},description,issuetype,parent,subtasks,issuelinks",
            FIELDS.join(",")
        );
        let comments = format!("issue/{key}/comment?orderBy=-created&maxResults=100");
        let (said, comments) = tokio::try_join!(self.ask(&path), self.ask(&comments))?;
        let (site, _) = self.access()?;
        let mut remarks: Vec<Remark> = list(&comments["comments"])
            .iter()
            .map(|it| Remark {
                author: text(&it["author"]["displayName"]),
                at: instant(&it["created"]).unwrap_or_default(),
                body: rich::read(&it["body"]),
                ..Remark::default()
            })
            .filter(|it| !it.body.trim().is_empty())
            .collect();
        remarks.sort_by_key(|it| it.at);
        let fields = &said["fields"];
        let link = |it: &Value| self.link(it, &site);
        // Each has the other issue on one of its two ends. Seen from here, that one blocks this one or waits for it.
        let waiting = |end: &str| {
            let all = list(&fields["issuelinks"]).iter().filter(|it| it["type"]["name"] == "Blocks");
            all.filter_map(|it| link(&it[end])).collect()
        };
        let mut issue = self.read(&said)?.ok_or_else(|| failed("Jira: no such issue"))?;
        issue.comments = comments["total"].as_u64().unwrap_or(0).try_into().unwrap_or(u32::MAX);
        Ok(IssueDetail {
            issue: Some(Box::new(issue)),
            body: rich::read(&fields["description"]),
            remarks,
            kind: fields["issuetype"]["name"].as_str().map(str::to_owned),
            parent: link(&fields["parent"]),
            parts: list(&fields["subtasks"]).iter().filter_map(link).collect(),
            blocked_by: waiting("inwardIssue"),
            blocking: waiting("outwardIssue"),
            can: IssueCan { describe: true, ..IssueCan::default() },
            ..IssueDetail::default()
        })
    }

    fn read(&self, said: &Value) -> Result<Option<Issue>, Failure> {
        let (site, _) = self.access()?;
        let fields = &said["fields"];
        let Some((_, number)) = key(said) else { return Ok(None) };
        let closed = done(&fields["status"]);
        let called = text(&said["key"]);
        let labels: Vec<String> = list(&fields["labels"]).iter().map(text).collect();
        Ok(Some(Issue {
            number,
            title: text(&fields["summary"]),
            closed,
            not_planned: closed && (not_done(&fields["resolution"]) || not_done(&fields["status"])),
            author: text(&fields["reporter"]["displayName"]),
            tags: labels.iter().map(|it| Label { name: it.clone(), ..Label::default() }).collect(),
            labels,
            assignees: fields["assignee"]["displayName"].as_str().map(str::to_owned).into_iter().collect(),
            created: instant(&fields["created"]),
            ended: instant(&fields["resolutiondate"]).filter(|_| closed),
            updated: instant(&fields["updated"]),
            url: format!("{site}/browse/{called}"),
            key: called,
            ..Issue::default()
        }))
    }

    fn link(&self, said: &Value, site: &str) -> Option<IssueLink> {
        let (project, number) = key(said)?;
        let called = text(&said["key"]);
        Some(IssueLink {
            number,
            title: text(&said["fields"]["summary"]),
            closed: done(&said["fields"]["status"]),
            repository: if project == self.project { String::new() } else { project.to_owned() },
            url: format!("{site}/browse/{called}"),
            key: called,
        })
    }

    pub async fn create_issue(&self, title: &str, body: &str) -> Result<u64, Failure> {
        let title = title.trim();
        if title.is_empty() {
            return Err(Reason::Unknown.into());
        }
        // Each is of some kind. Nearly every project has tasks.
        let path = format!("issue/createmeta/{}/issuetypes?maxResults={PAGE}", part(&self.project));
        let said = self.ask(&path).await?;
        let kinds = list(&said["issueTypes"]).iter().filter(|it| it["subtask"] != true);
        let kinds: Vec<&Value> = kinds.collect();
        let kind = kinds.iter().find(|it| it["name"] == "Task").or(kinds.first());
        let kind = kind.ok_or(Reason::NotOffered)?;
        let mut fields = json!({
            "project": { "key": self.project }, "issuetype": { "id": kind["id"] }, "summary": title,
        });
        if !body.trim().is_empty() {
            fields["description"] = rich::write(body);
        }
        let made = self.send("POST", "issue", Some(json!({ "fields": fields }))).await?;
        key(&made).map(|it| it.1).ok_or_else(|| failed("Jira: no number"))
    }

    pub async fn change_issue(&self, number: u64, what: &IssueAct) -> Result<(), Failure> {
        let path = format!("issue/{}", self.called(number));
        match what {
            IssueAct::Comment { body } if body.trim().is_empty() => Err(Reason::Unknown.into()),
            IssueAct::Comment { body } => {
                let about = self.ask(&format!("{path}?fields=project")).await?;
                let mut comment = json!({ "body": rich::write(body) });
                if about["fields"]["project"]["projectTypeKey"] == "service_desk" {
                    // Otherwise it would be a reply to the customer.
                    let inside = json!({ "key": "sd.public.comment", "value": { "internal": true } });
                    comment["properties"] = json!([inside]);
                }
                self.send("POST", &format!("{path}/comment"), Some(comment)).await.map(drop)
            }
            IssueAct::Close { not_planned, duplicate } => {
                let given_up = *not_planned || *duplicate;
                self.go(&path, |step| done(&step["to"]) && not_planned_by(step) == given_up).await
            }
            IssueAct::Reopen => {
                let to = |kind: &'static str| move |it: &Value| it["to"]["statusCategory"]["key"] == kind;
                match self.go(&path, to("new")).await {
                    Err(failure) if failure.reason == Some(Reason::NotOffered) => {
                        self.go(&path, to("indeterminate")).await
                    }
                    done => done,
                }
            }
            IssueAct::Rename { title } if title.trim().is_empty() => Err(Reason::Unknown.into()),
            IssueAct::Rename { title } => {
                let fields = json!({ "fields": { "summary": title.trim() } });
                self.send("PUT", &path, Some(fields)).await.map(drop)
            }
            IssueAct::Describe { body } => {
                let fields = json!({ "fields": { "description": rich::write(body) } });
                self.send("PUT", &path, Some(fields)).await.map(drop)
            }
            IssueAct::React { .. } | IssueAct::Give { .. } => Err(Reason::NotOffered.into()),
        }
    }

    /// Takes the first step that fits. The project says which ones lead on from where an issue is.
    async fn go(&self, path: &str, fits: impl Fn(&Value) -> bool) -> Result<(), Failure> {
        let path = format!("{path}/transitions");
        let said = self.ask(&path).await?;
        let step = list(&said["transitions"]).iter().find(|it| fits(it)).ok_or(Reason::NotOffered)?;
        let step = json!({ "transition": { "id": step["id"] } });
        self.send("POST", &path, Some(step)).await.map(drop)
    }
}

/// Whose token it is.
pub async fn owner(key: &ServiceKey) -> Result<String, Failure> {
    let said = send(&key.site, keys::header(key), "GET", "myself", None).await?;
    Ok(text(&said["displayName"]))
}

/// Where requests go for `acme`, `acme.atlassian.net` or any page there. Only a server that keeps them secret, since
/// the token goes along.
pub fn site(said: &str) -> Option<String> {
    let said = said.trim();
    let name = |it: &str| !it.is_empty() && it.bytes().all(|it| it.is_ascii_alphanumeric() || it == b'-');
    let host = match said.split_once("://") {
        Some(("https", rest)) => rest,
        Some(_) => return None,
        None => said,
    };
    let host = host.split(['/', '?', '#']).next()?.to_ascii_lowercase();
    if name(&host) {
        return Some(format!("https://{host}.atlassian.net"));
    }
    (host.contains('.') && host.split('.').all(name)).then(|| format!("https://{host}"))
}

async fn send(
    site: &str,
    header: String,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> Result<Value, Failure> {
    let (url, body) = (format!("{site}/rest/api/3/{path}"), body.map(|it| it.to_string()));
    let headers = [header, "Accept: application/json".to_owned()];
    let asked = Asked { method, url: &url, headers: &headers, body: body.as_deref() };
    let answer = web::send(asked).await.map_err(|trouble| match trouble {
        Trouble::Missing => failed("curl is missing"),
        Trouble::Failed(said) => failed(format!("Jira: {said}")),
    })?;
    let said: Value = serde_json::from_str(&answer.text).unwrap_or_default();
    match answer.status {
        200..=299 => Ok(said),
        401 => Err(Reason::NoJiraKey.into()),
        status => {
            let of_fields = said["errors"].as_object().into_iter().flat_map(|it| it.values());
            let mut words = list(&said["errorMessages"]).iter().chain(of_fields).filter_map(Value::as_str);
            let why = words.next().map_or_else(|| format!("HTTP {status}"), str::to_owned);
            Err(failed(format!("Jira: {why}")))
        }
    }
}

/// `ENG-12` in its parts.
fn key(said: &Value) -> Option<(&str, u64)> {
    let (project, number) = said["key"].as_str()?.rsplit_once('-')?;
    Some((project, number.parse().ok()?))
}

fn done(state: &Value) -> bool {
    state["statusCategory"]["key"] == "done"
}

/// Whether its name says so, as far as that is in English.
fn not_done(said: &Value) -> bool {
    let name = text(&said["name"]).to_lowercase().replace('’', "'");
    NOT_DONE.iter().any(|it| name.contains(it))
}

fn not_planned_by(step: &Value) -> bool {
    not_done(step) || not_done(&step["to"])
}

/// A text in its query language.
fn quoted(said: &str) -> String {
    format!("\"{}\"", said.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_is_known_by_its_name_or_any_page() {
        for said in ["acme", " acme.atlassian.net/", "https://Acme.atlassian.net/browse/ENG-1?x=1"] {
            assert_eq!(site(said).as_deref(), Some("https://acme.atlassian.net"), "{said}");
        }
        assert_eq!(site("jira.acme.org").as_deref(), Some("https://jira.acme.org"));
        for said in ["", "http://acme.atlassian.net", "a b", "https://a@b.org", "https://b.org:8080", "a..b"]
        {
            assert_eq!(site(said), None, "{said}");
        }
    }

    #[test]
    fn a_text_cannot_leave_its_quotes() {
        assert_eq!(quoted(r#"a" OR "\"#), r#""a\" OR \"\\""#);
    }
}
