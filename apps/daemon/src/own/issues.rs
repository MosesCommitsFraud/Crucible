//! What an agent does with the issues of its project. Others see it, so the user is asked each time.

use crucible_proto::{
    Failure, FailureKind, IssueAct, IssueQuery, IssueTemplate, OwnTool, PullEdit, PullFacet,
};
use serde_json::{Value, json};

use super::pulls::{names, text};

pub const LIST: &str = "list_issues";
pub const CREATE: &str = "create_issue";
pub const CHANGE: &str = "change_issue";
pub const COMMENT: &str = "comment";
/// Those that change something.
pub const WRITES: [&str; 3] = [CREATE, CHANGE, COMMENT];

/// How many a list gives, unless it is told otherwise and at most.
const USUAL: u16 = 30;
const MOST: u16 = 100;

fn wrong(said: &str) -> Failure {
    Failure::new(FailureKind::Invalid, said)
}

/// How many a list is to give.
pub fn limit(arguments: &Value) -> u16 {
    arguments["limit"].as_u64().map_or(USUAL, |it| it.clamp(1, u64::from(MOST)) as u16)
}

/// What to say below a list that is not all there is.
pub fn more(found: usize, more: bool) -> String {
    if more {
        format!("\nThere are more than these {found}: raise the limit or search.")
    } else {
        String::new()
    }
}

pub fn query(arguments: &Value) -> Result<IssueQuery, Failure> {
    let closed = match arguments["state"].as_str() {
        None | Some("open") => Some(false),
        Some("closed") => Some(true),
        Some("all") => None,
        Some(_) => return Err(wrong("state is one of open, closed and all")),
    };
    Ok(IssueQuery {
        closed,
        words: text(arguments, "search").unwrap_or_default().to_owned(),
        labels: names(arguments, "labels"),
        assignee: text(arguments, "assignee").map(str::to_owned),
        ..IssueQuery::default()
    })
}

pub fn created(arguments: &Value) -> Result<IssueTemplate, Failure> {
    let title = text(arguments, "title").ok_or_else(|| wrong("give a title"))?;
    Ok(IssueTemplate {
        title: title.into(),
        body: text(arguments, "body").unwrap_or_default().into(),
        labels: names(arguments, "labels"),
        assignees: names(arguments, "assignees"),
        ..IssueTemplate::default()
    })
}

/// What `change_issue` comes to, in the order it is done.
pub fn changes(arguments: &Value) -> Result<Vec<IssueAct>, Failure> {
    let mut acts = Vec::new();
    if let Some(title) = text(arguments, "title") {
        acts.push(IssueAct::Rename { title: title.into() });
    }
    if let Some(body) = arguments["body"].as_str() {
        acts.push(IssueAct::Describe { body: body.trim().into() });
    }
    for (key, facet, on) in [
        ("add_labels", PullFacet::Labels, true),
        ("remove_labels", PullFacet::Labels, false),
        ("add_assignees", PullFacet::Assignees, true),
        ("remove_assignees", PullFacet::Assignees, false),
    ] {
        let give = |name| IssueAct::Give { change: PullEdit { facet, name, on } };
        acts.extend(names(arguments, key).into_iter().map(give));
    }
    match arguments["state"].as_str() {
        None => {}
        Some("open") => acts.push(IssueAct::Reopen),
        Some("done") => acts.push(IssueAct::Close { not_planned: false, duplicate: false }),
        Some("not_planned") => acts.push(IssueAct::Close { not_planned: true, duplicate: false }),
        Some("duplicate") => acts.push(IssueAct::Close { not_planned: false, duplicate: true }),
        Some(_) => return Err(wrong("state is one of open, done, not_planned and duplicate")),
    }
    if acts.is_empty() { Err(wrong("say what to change")) } else { Ok(acts) }
}

pub fn list() -> OwnTool {
    OwnTool {
        name: LIST.into(),
        description: "List the issues of this thread's project, the newest first, from where it has them: \
                      GitHub, GitLab, Forgejo, Azure DevOps, Linear or Jira. Reads only."
            .into(),
        schema: json!({
            "type": "object",
            "properties": {
                "state": { "type": "string", "enum": ["open", "closed", "all"], "description": "Open if left out" },
                "search": { "type": "string", "description": "Words to look for, as the search on the server takes them" },
                "labels": { "type": "array", "items": { "type": "string" }, "description": "They have all of these" },
                "assignee": { "type": "string" },
                "limit": { "type": "integer", "minimum": 1, "maximum": MOST, "description": "30 if left out" },
            },
        }),
    }
}

pub fn writing() -> [OwnTool; 3] {
    let tool = |name: &str, description: &str, properties: Value, required: Value| OwnTool {
        name: name.into(),
        description: description.into(),
        schema: json!({ "type": "object", "properties": properties, "required": required }),
    };
    let names = json!({ "type": "array", "items": { "type": "string" } });
    let word = json!({ "type": "string" });
    let number = json!({ "type": "integer" });
    [
        tool(
            CREATE,
            "Open an issue in this thread's project, in the user's name. Say in it that an agent wrote it. Asks \
             the user.",
            json!({ "title": word, "body": word, "labels": names, "assignees": names }),
            json!(["title", "body"]),
        ),
        tool(
            CHANGE,
            "Change an issue of this thread's project, close it or open it again. Asks the user.",
            json!({
                "number": number,
                "title": word,
                "body": { "type": "string", "description": "Takes the place of the old one" },
                "state": { "type": "string", "enum": ["open", "done", "not_planned", "duplicate"] },
                "add_labels": names,
                "remove_labels": names,
                "add_assignees": names,
                "remove_assignees": names,
            }),
            json!(["number"]),
        ),
        tool(
            COMMENT,
            "Comment on an issue or a pull request of this thread's project, in the user's name, or answer and \
             settle a discussion on lines of a pull request. Asks the user.",
            json!({
                "number": number,
                "body": word,
                "pull_request": { "type": "boolean", "description": "Whether it is the number of a pull request. An issue may have the same one" },
                "discussion": { "type": "string", "description": "The id of one, from read_pull_request" },
                "settled": { "type": "boolean", "description": "Settle the discussion, or with false open it again" },
            }),
            json!(["number"]),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_is_asked_for_in_the_words_of_the_tool() {
        let all = query(&json!({ "state": "all", "labels": ["bug"], "assignee": " ada " })).unwrap();
        assert_eq!(
            (all.closed, all.labels, all.assignee.as_deref()),
            (None, vec!["bug".into()], Some("ada"))
        );
        assert_eq!(query(&json!({})).unwrap(), IssueQuery::open());
        assert!(query(&json!({ "state": "gone" })).is_err());
        assert_eq!((limit(&json!({})), limit(&json!({ "limit": 900 }))), (USUAL, MOST));
    }

    #[test]
    fn a_change_of_an_issue_ends_with_its_state() {
        let acts =
            changes(&json!({ "state": "duplicate", "add_assignees": ["ada"], "title": "New" })).unwrap();
        assert_eq!(acts.len(), 3);
        assert_eq!(acts[2], IssueAct::Close { not_planned: false, duplicate: true });
        assert!(changes(&json!({ "title": " " })).is_err());
    }

    #[test]
    fn an_issue_needs_a_title() {
        assert!(created(&json!({ "title": " ", "body": "x" })).is_err());
        assert_eq!(created(&json!({ "title": "A", "labels": ["bug"] })).unwrap().labels, ["bug"]);
    }
}
