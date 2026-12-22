//! The issues of a project on its forge, read and changed through `gh` like everything else there.

mod about;

use std::path::{Path, PathBuf};

use crucible_forge::{Forge, Tracker};
use crucible_proto::{
    Failure, FailureKind, Issue, IssueAct, IssueDetail, IssueLink, IssueQuery, IssueRole, IssueSource,
    IssueTemplate, PullAct, PullFacet, Reason, Remark, is_me,
};
use serde_json::Value;

use crate::forge::{AT_ONCE, act, ask, edit_flag, instant, labels, quote};

/// How many are listed unless somebody asks for more, and the most there are to be had.
const USUAL: u16 = 50;
const MOST: u16 = 500;
/// Nobody reads more than this of one text here, and it is sent to a window.
const LONGEST: usize = 60_000;
const FIELDS: &str =
    "number,title,state,stateReason,author,labels,assignees,comments,createdAt,updatedAt,closedAt,url";

/// Where the issues of a project are.
pub struct Place {
    pub root: PathBuf,
    /// A team or project of a service, instead of the server of the repository.
    pub source: Option<IssueSource>,
}

impl Place {
    fn tracker(&self) -> Option<Tracker> {
        self.source.as_ref().and_then(Tracker::of)
    }

    /// What one with this number is called there.
    pub fn called(&self, number: u64) -> String {
        self.source.as_ref().map_or_else(|| format!("#{number}"), |it| format!("{}-{number}", it.place))
    }
}

/// Those that fit, in the order that is asked for, and whether there are more.
pub async fn list(
    place: &Place,
    query: &IssueQuery,
    most: Option<u16>,
) -> Result<(Vec<Issue>, bool), Failure> {
    let most = usize::from(most.unwrap_or(USUAL).clamp(1, MOST));
    let _turn = AT_ONCE.acquire().await;
    if let Some(it) = place.tracker() {
        return it.issues(query, most).await;
    }
    let folder = place.root.as_path();
    if let Some(it) = Forge::of(folder).await {
        return it.issues(query, most).await;
    }
    // One more tells whether there are more.
    let (search, limit) = (search(query), (most + 1).to_string());
    let all = ["issue", "list", "--state", "all", "--search", &search, "--limit", &limit, "--json", FIELDS];
    let said = ask(folder, &all).await?;
    let mut issues: Vec<Issue> =
        said.as_array().map_or(&[][..], Vec::as_slice).iter().filter_map(read).collect();
    let more = issues.len() > most;
    issues.truncate(most);
    // Pinned ones are worth knowing, but not worth failing the list for.
    let pinned = pinned(folder).await.unwrap_or_default();
    for issue in &mut issues {
        issue.pinned = pinned.contains(&issue.number);
    }
    issues.sort_by_key(|it| !it.pinned);
    Ok((issues, more))
}

/// What GitHub's own search takes.
fn search(query: &IssueQuery) -> String {
    let mut said: Vec<String> = Vec::new();
    said.extend(query.closed.map(|it| if it { "is:closed" } else { "is:open" }.to_owned()));
    said.extend(query.role.map(|it| match it {
        IssueRole::Assigned => "assignee:@me".to_owned(),
        IssueRole::Author => "author:@me".to_owned(),
        IssueRole::Mentioned => "mentions:@me".to_owned(),
    }));
    said.extend(
        query
            .assignee
            .as_deref()
            .map(|it| if is_me(it) { "assignee:@me".to_owned() } else { format!("assignee:{}", quote(it)) }),
    );
    said.extend(query.labels.iter().map(|it| format!("label:{}", quote(it))));
    said.push(query.words.trim().to_owned());
    said.push(format!("sort:{}-desc", if query.newest { "created" } else { "updated" }));
    said.retain(|it| !it.is_empty());
    said.join(" ")
}

async fn pinned(folder: &Path) -> Result<Vec<u64>, Failure> {
    let query = "query=query($owner:String!,$name:String!){repository(owner:$owner,name:$name)\
        {pinnedIssues(first:3){nodes{issue{number}}}}}";
    let said =
        ask(folder, &["api", "graphql", "-f", query, "-F", "owner={owner}", "-F", "name={repo}"]).await?;
    let nodes = said["data"]["repository"]["pinnedIssues"]["nodes"].as_array().map_or(&[][..], Vec::as_slice);
    Ok(nodes.iter().filter_map(|it| it["issue"]["number"].as_u64()).collect())
}

fn read(said: &Value) -> Option<Issue> {
    let text = |it: &Value| it.as_str().unwrap_or_default().to_owned();
    let mut tags = labels(&said["labels"]);
    tags.retain(|it| !it.name.is_empty());
    let assignees = said["assignees"].as_array().map_or(&[][..], Vec::as_slice);
    let at = |name: &str| said[name].as_str().and_then(instant);
    Some(Issue {
        number: said["number"].as_u64()?,
        title: text(&said["title"]),
        closed: said["state"].as_str() == Some("CLOSED"),
        not_planned: said["stateReason"].as_str() == Some("NOT_PLANNED"),
        duplicate: said["stateReason"].as_str() == Some("DUPLICATE"),
        author: text(&said["author"]["login"]),
        labels: tags.iter().map(|it| it.name.clone()).collect(),
        tags,
        assignees: assignees.iter().filter_map(|it| it["login"].as_str()).map(str::to_owned).collect(),
        created: at("createdAt"),
        ended: at("closedAt"),
        // The list counts them, or holds them all.
        comments: said["comments"]
            .as_array()
            .map_or_else(|| said["comments"].as_u64().unwrap_or(0), |it| it.len() as u64)
            .try_into()
            .unwrap_or(u32::MAX),
        updated: at("updatedAt"),
        url: text(&said["url"]),
        ..Issue::default()
    })
}

pub async fn detail(place: &Place, number: u64) -> Result<IssueDetail, Failure> {
    if let Some(it) = place.tracker() {
        return it.issue(number).await;
    }
    let folder = place.root.as_path();
    if let Some(it) = Forge::of(folder).await {
        return it.issue(number).await;
    }
    let fields = format!("{FIELDS},body");
    let said = ask(folder, &["issue", "view", &number.to_string(), "--json", &fields]).await?;
    let mut detail = read_detail(&said);
    detail.issue = read(&said).map(Box::new);
    // What it is linked with is worth knowing, but not worth failing the issue for.
    let path = format!("repos/{{owner}}/{{repo}}/issues/{number}");
    let of = format!("number={number}");
    let more = ["api", "graphql", "-F", "owner={owner}", "-F", "name={repo}", "-F", &of, "-f", about::QUERY];
    let plain = ["api", &path];
    let (more, known) = tokio::join!(ask(folder, &more), ask(folder, &plain));
    if let Ok(more) = more {
        about::add(&mut detail, &more);
    }
    let Ok(about) = known else { return Ok(detail) };
    detail.kind = about["type"]["name"].as_str().map(str::to_owned);
    let count = |summary: &str, field: &str| about[summary][field].as_u64().unwrap_or(0) > 0;
    let links = async |end: &str| match ask(folder, &["api", &format!("{path}/{end}")]).await {
        Ok(said) => said.as_array().map_or(&[][..], Vec::as_slice).iter().filter_map(link).collect(),
        Err(_) => Vec::new(),
    };
    if count("sub_issues_summary", "total") {
        detail.parts = links("sub_issues").await;
    }
    if count("issue_dependencies_summary", "blocked_by") {
        detail.blocked_by = links("dependencies/blocked_by").await;
    }
    if count("issue_dependencies_summary", "blocking") {
        detail.blocking = links("dependencies/blocking").await;
    }
    // The forge says there is none by failing.
    detail.parent = ask(folder, &["api", &format!("{path}/parent")]).await.ok().as_ref().and_then(link);
    Ok(detail)
}

fn link(said: &Value) -> Option<IssueLink> {
    Some(IssueLink {
        number: said["number"].as_u64()?,
        title: said["title"].as_str().unwrap_or_default().to_owned(),
        closed: said["state"].as_str() == Some("closed"),
        repository: said["repository"]["full_name"].as_str().map_or_else(
            || {
                // Without the repository, its address names it.
                let url = said["repository_url"].as_str().unwrap_or_default();
                url.rsplitn(3, '/')
                    .take(2)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<Vec<_>>()
                    .join("/")
            },
            str::to_owned,
        ),
        url: String::new(),
        key: String::new(),
    })
}

/// The templates in the project's folder, which are for the server of the repository. Forms in YAML need fields of
/// their own and are left out.
pub fn templates(place: &Place) -> Vec<IssueTemplate> {
    if place.source.is_some() {
        return Vec::new();
    }
    let places = [
        (".github", "ISSUE_TEMPLATE"),
        (".gitlab", "issue_templates"),
        (".forgejo", "ISSUE_TEMPLATE"),
        (".gitea", "ISSUE_TEMPLATE"),
    ];
    let folders = places.map(|it| place.root.join(it.0).join(it.1));
    let mut found = Vec::new();
    for entry in folders.iter().filter_map(|it| std::fs::read_dir(it).ok()).flatten().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|it| it.eq_ignore_ascii_case("md"))
            && let Ok(text) = std::fs::read_to_string(&path)
        {
            let name = path.file_stem().map(|it| it.to_string_lossy().into_owned()).unwrap_or_default();
            found.push(template(&text, name));
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

/// Front matter with `name`, `about` and `title`, and the body below it.
fn template(text: &str, name: String) -> IssueTemplate {
    let mut template = IssueTemplate { name, ..IssueTemplate::default() };
    let text = text.trim_start_matches('\u{feff}');
    let Some(rest) = text.strip_prefix("---").and_then(|it| it.split_once("\n---")) else {
        template.body = text.trim().to_owned();
        return template;
    };
    for line in rest.0.lines() {
        let Some((key, value)) = line.split_once(':') else { continue };
        let value = value.trim().trim_matches(['"', '\'']).to_owned();
        match key.trim() {
            "name" if !value.is_empty() => template.name = value,
            "about" => template.about = value,
            "title" => template.title = value,
            "labels" => template.labels = names(&value),
            "assignees" => template.assignees = names(&value),
            _ => {}
        }
    }
    template.body = rest.1.trim_start_matches(|it| it != '\n').trim().to_owned();
    template
}

/// Names in one line, with commas between them, maybe as a list.
fn names(said: &str) -> Vec<String> {
    let said = said.trim_matches(['[', ']']).split(',');
    let names = said.map(|it| it.trim().trim_matches(['"', '\'']).trim()).filter(|it| !it.is_empty());
    names.map(str::to_owned).collect()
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
            id: it["id"].as_str().unwrap_or_default().to_owned(),
            ..Remark::default()
        })
        .filter(|it| !it.body.trim().is_empty())
        .collect();
    remarks.sort_by_key(|it| it.at);
    IssueDetail { body: cut(&said["body"]), remarks, ..IssueDetail::default() }
}

/// Makes one, and says its number.
pub async fn create(place: &Place, issue: &IssueTemplate) -> Result<u64, Failure> {
    let IssueTemplate { title, body, labels, assignees, .. } = issue;
    if let Some(it) = place.tracker() {
        if !(labels.is_empty() && assignees.is_empty()) {
            return Err(Reason::NotOffered.into());
        }
        return it.create_issue(title, body).await;
    }
    let folder = place.root.as_path();
    if let Some(it) = Forge::of(folder).await {
        return it.create_issue(title, body, labels, assignees).await;
    }
    let title = title.trim();
    if title.is_empty() {
        return Err(Reason::Unknown.into());
    }
    // The API answers with the issue, and so with its number.
    let (title, body) = (format!("title={title}"), format!("body={body}"));
    let path = "repos/{owner}/{repo}/issues";
    let labels = labels.iter().map(|it| format!("labels[]={it}"));
    let given: Vec<String> = labels.chain(assignees.iter().map(|it| format!("assignees[]={it}"))).collect();
    let mut asked = vec!["api", path, "--method", "POST", "-f", &title, "-f", &body];
    asked.extend(given.iter().flat_map(|it| ["-f", it.as_str()]));
    let made = ask(folder, &asked).await?;
    made["number"].as_u64().ok_or_else(|| Failure::new(FailureKind::Internal, "gh: no number"))
}

pub async fn change(place: &Place, number: u64, what: &IssueAct) -> Result<(), Failure> {
    if let Some(it) = place.tracker() {
        return it.change_issue(number, what).await;
    }
    let folder = place.root.as_path();
    if let Some(it) = Forge::of(folder).await {
        return it.change_issue(number, what).await;
    }
    let number = number.to_string();
    let done = match what {
        IssueAct::Comment { body } if body.trim().is_empty() => return Err(Reason::Unknown.into()),
        IssueAct::Comment { body } => {
            act(folder, &["issue", "comment", &number, "--body-file", "-"], body).await
        }
        IssueAct::Close { duplicate: true, .. } => {
            // Older versions of `gh` do not know the reason.
            let path = format!("repos/{{owner}}/{{repo}}/issues/{number}");
            let state = ["-f", "state=closed", "-f", "state_reason=duplicate"];
            let asked = [&["api", path.as_str(), "--method", "PATCH"][..], &state].concat();
            return ask(folder, &asked).await.map(drop);
        }
        IssueAct::Close { not_planned, .. } => {
            let reason = if *not_planned { "not planned" } else { "completed" };
            act(folder, &["issue", "close", &number, "--reason", reason], "").await
        }
        IssueAct::Reopen => act(folder, &["issue", "reopen", &number], "").await,
        IssueAct::Rename { title } if title.trim().is_empty() => return Err(Reason::Unknown.into()),
        IssueAct::Rename { title } => {
            act(folder, &["issue", "edit", &number, &format!("--title={}", title.trim())], "").await
        }
        IssueAct::Describe { body } => {
            act(folder, &["issue", "edit", &number, "--body-file", "-"], body).await
        }
        IssueAct::Give { change } if !matches!(change.facet, PullFacet::Labels | PullFacet::Assignees) => {
            return Err(Reason::NotOffered.into());
        }
        IssueAct::Give { change } => act(folder, &["issue", "edit", &number, &edit_flag(change)?], "").await,
        // GitHub knows a remark by its own name, whatever it is about.
        IssueAct::React { remark, kind, on } => {
            let act = PullAct::React { remark: remark.clone(), kind: *kind, on: *on };
            return crate::forge::act_on_pull(folder, 0, &act).await;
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
            "author": { "login": "anna" }, "labels": [{ "name": "bug", "color": "d73a4a" }, { "name": "" }],
            "assignees": [{ "login": "ben" }],
            "comments": [{}, {}], "updatedAt": "2026-12-20T09:00:00Z", "url": "https://example.invalid/7"
        });
        let issue = read(&said).unwrap();
        assert_eq!((issue.number, issue.closed, issue.not_planned, issue.comments), (7, true, true, 2));
        assert_eq!((issue.author.as_str(), issue.labels.as_slice()), ("anna", ["bug".to_owned()].as_slice()));
        assert_eq!(
            (issue.assignees.as_slice(), issue.tags[0].color),
            (["ben".to_owned()].as_slice(), Some(0xd7_3a_4a))
        );
        assert!(read(&serde_json::json!({ "title": "no number" })).is_none());
    }

    #[test]
    fn the_search_is_written_for_github() {
        let labels = vec!["good first issue".into(), "bug".into()];
        let query = IssueQuery {
            role: Some(IssueRole::Mentioned),
            words: " csv ".into(),
            labels,
            ..IssueQuery::open()
        };
        assert_eq!(
            search(&query),
            r#"is:open mentions:@me label:"good first issue" label:"bug" csv sort:updated-desc"#
        );
        let query = IssueQuery { assignee: Some("me".into()), newest: true, ..IssueQuery::default() };
        assert_eq!(search(&query), "assignee:@me sort:created-desc");
        let query = IssueQuery { assignee: Some("ben".into()), ..IssueQuery::plain(true, "label:bug") };
        assert_eq!(search(&query), r#"is:closed assignee:"ben" label:bug sort:updated-desc"#);
    }

    #[test]
    fn a_template_is_read_from_its_front_matter() {
        let text = "---\nname: Bug report\nabout: Something is broken\ntitle: '[Bug] '\nlabels: bug, 'needs help'\nassignees: ''\n---\n\n## Steps\n";
        let bug = template(text, "bug".into());
        assert_eq!((bug.name.as_str(), bug.about.as_str()), ("Bug report", "Something is broken"));
        assert_eq!((bug.title.as_str(), bug.body.as_str()), ("[Bug] ", "## Steps"));
        assert_eq!((bug.labels.join("|"), bug.assignees.len()), ("bug|needs help".into(), 0));
        assert_eq!(names("[a, \"b c\"]"), ["a", "b c"]);
        assert_eq!(template("Just text", "plain".into()).body, "Just text");
    }

    #[test]
    fn a_link_knows_its_repository() {
        let said = serde_json::json!({
            "number": 3, "title": "Part", "state": "closed", "repository_url": "https://api.github.com/repos/a/b"
        });
        let link = link(&said).unwrap();
        assert_eq!((link.number, link.closed, link.repository.as_str()), (3, true, "a/b"));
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
