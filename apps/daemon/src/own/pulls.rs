//! What an agent does with the pull requests of its project. All of it others see, so the user is asked each time.

use crucible_proto::{
    Discussion, Failure, FailureKind, LineRemark, MergeAct, Merging, OwnTool, PullAct, PullDetail, PullEdit,
    PullFacet, PullState, Verdict,
};
use serde_json::{Value, json};

pub const OPEN: &str = "open_pull_request";
pub const CHANGE: &str = "change_pull_request";
pub const REVIEW: &str = "review_pull_request";
pub const MERGE: &str = "merge_pull_request";
pub const RERUN: &str = "rerun_check";
pub const WATCH: &str = "watch_pull_request";
pub const ALL: [&str; 6] = [OPEN, CHANGE, REVIEW, MERGE, RERUN, WATCH];

/// More would be a list, not a review.
const MOST_REMARKS: usize = 50;

fn wrong(said: &str) -> Failure {
    Failure::new(FailureKind::Invalid, said)
}

pub(super) fn text<'a>(from: &'a Value, key: &str) -> Option<&'a str> {
    from[key].as_str().map(str::trim).filter(|it| !it.is_empty())
}

pub(super) fn names(from: &Value, key: &str) -> Vec<String> {
    let all = from[key].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::trim);
    all.filter(|it| !it.is_empty()).map(str::to_owned).collect()
}

/// A single thing to do with a pull request. What an agent asks for in one call may take some.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Act(PullAct),
    Edit(PullEdit),
}

/// What `change_pull_request` comes to, and in words for the user.
pub fn changes(arguments: &Value) -> Result<(Vec<Step>, String), Failure> {
    let (mut steps, mut said) = (Vec::new(), Vec::new());
    if let Some(title) = text(arguments, "title") {
        steps.push(Step::Act(PullAct::Rename { title: title.into() }));
        said.push("rename".to_owned());
    }
    if let Some(body) = arguments["body"].as_str() {
        steps.push(Step::Act(PullAct::Describe { body: body.trim().into() }));
        said.push("describe".into());
    }
    let edits = [
        ("add_labels", PullFacet::Labels, true, "label"),
        ("remove_labels", PullFacet::Labels, false, "take labels from"),
        ("reviewers", PullFacet::Reviewers, true, "ask for a review of"),
    ];
    for (key, facet, on, verb) in edits {
        let names = names(arguments, key);
        if !names.is_empty() {
            said.push(verb.into());
        }
        steps.extend(names.into_iter().map(|name| Step::Edit(PullEdit { facet, name, on })));
    }
    // Last, because a closed one takes no changes on some forges.
    let state = match arguments["state"].as_str() {
        None => None,
        Some("ready") => Some((PullAct::Ready, "mark as ready")),
        Some("draft") => Some((PullAct::Draft, "make a draft of")),
        Some("closed") => Some((PullAct::Close { body: String::new() }, "close")),
        Some("open") => Some((PullAct::Reopen { body: String::new() }, "reopen")),
        Some(_) => return Err(wrong("state is one of ready, draft, open and closed")),
    };
    if let Some((act, verb)) = state {
        said.push(verb.into());
        match act {
            // One that is closed takes nothing before it is open again.
            PullAct::Reopen { .. } => steps.insert(0, Step::Act(act)),
            _ => steps.push(Step::Act(act)),
        }
    }
    if steps.is_empty() {
        return Err(wrong("say what to change"));
    }
    let mut said = said.join(", ");
    if let Some(first) = said.get(..1).map(str::to_uppercase) {
        said.replace_range(..1, &first);
    }
    Ok((steps, said))
}

pub struct Review {
    pub verdict: Verdict,
    pub body: String,
    pub remarks: Vec<LineRemark>,
}

pub fn review(arguments: &Value) -> Result<Review, Failure> {
    let verdict = match arguments["verdict"].as_str() {
        Some("comment") => Verdict::Comment,
        Some("approve") => Verdict::Approve,
        Some("request_changes") => Verdict::RequestChanges,
        _ => return Err(wrong("verdict is one of comment, approve and request_changes")),
    };
    let body = text(arguments, "body").unwrap_or_default().to_owned();
    let given = arguments["comments"].as_array().cloned().unwrap_or_default();
    if given.len() > MOST_REMARKS {
        return Err(wrong("a review takes 50 comments at most"));
    }
    let remark = |it: &Value| {
        let line = |key: &str| it[key].as_u64().and_then(|it| u32::try_from(it).ok()).filter(|it| *it > 0);
        let to = line("line")?;
        Some(LineRemark {
            path: text(it, "path")?.into(),
            removed: it["removed"].as_bool() == Some(true),
            from: line("from").unwrap_or(to).min(to),
            to,
            text: text(it, "text")?.into(),
        })
    };
    let remarks: Option<Vec<_>> = given.iter().map(remark).collect();
    let remarks = remarks.ok_or_else(|| wrong("each comment needs a path, a line and a text"))?;
    if verdict != Verdict::Approve && body.is_empty() && remarks.is_empty() {
        return Err(wrong("a review that approves nothing needs a body or comments"));
    }
    Ok(Review { verdict, body, remarks })
}

/// The commit the agent looked at, so that nothing is approved or merged that came after it.
pub fn head(arguments: &Value) -> Result<String, Failure> {
    let head = text(arguments, "head").ok_or_else(|| wrong("give the head from read_pull_request"))?;
    Ok(head.to_owned())
}

pub fn merging(arguments: &Value) -> Result<MergeAct, Failure> {
    let how = match arguments["how"].as_str() {
        None | Some("squash") => Merging::Squash,
        Some("merge") => Merging::Merge,
        Some("rebase") => Merging::Rebase,
        Some(_) => return Err(wrong("how is one of squash, merge and rebase")),
    };
    Ok(match arguments["auto"].as_bool() {
        Some(true) => MergeAct::Auto(how),
        _ => MergeAct::Merge { how, delete: false },
    })
}

/// How it stands and which commit is its last, for an agent.
pub fn standing(found: &PullDetail) -> String {
    let Some(pull) = &found.pull else { return String::new() };
    let state = match pull.state {
        PullState::Open => "open",
        PullState::Draft => "draft",
        PullState::Merged => "merged",
        PullState::Closed => "closed",
    };
    let conflicts = if pull.conflicts { ", conflicts with its base" } else { "" };
    let (branch, base) = (&pull.branch, &pull.base);
    format!("{state}{conflicts}, from {branch} into {base}, head {}\n{}", pull.head, pull.title)
}

/// The talks on lines that are not settled, for an agent.
pub fn discussions(found: &[Discussion]) -> Vec<String> {
    let open: Vec<&Discussion> = found.iter().filter(|it| !it.settled).collect();
    if open.is_empty() {
        return Vec::new();
    }
    let mut said = vec!["\nUnresolved discussions:".to_owned()];
    for it in open {
        let outdated = if it.outdated { ", outdated" } else { "" };
        said.push(format!("- id {} at {}:{}{outdated}", it.id, it.path, it.line));
        said.extend(it.remarks.iter().map(|it| format!("  {}: {}", it.author, it.body.trim())));
    }
    said
}

pub fn tools() -> [OwnTool; 6] {
    let tool = |name: &str, description: &str, properties: Value, required: Value| OwnTool {
        name: name.into(),
        description: description.into(),
        schema: json!({ "type": "object", "properties": properties, "required": required }),
    };
    let text = |said: &str| json!({ "type": "string", "description": said });
    let list = |said: &str| json!({ "type": "array", "items": { "type": "string" }, "description": said });
    let number = json!({ "type": "integer" });
    [
        tool(
            OPEN,
            "Push the branch of this thread and open its pull request. Commit first. Asks the user.",
            json!({
                "title": { "type": "string" },
                "body": text("In Markdown"),
                "draft": { "type": "boolean" },
            }),
            json!(["title", "body"]),
        ),
        tool(
            CHANGE,
            "Change the title, body, labels, reviewers or state of a pull request. Asks the user.",
            json!({
                "number": number,
                "title": { "type": "string" },
                "body": text("Takes the place of the old one"),
                "state": { "type": "string", "enum": ["ready", "draft", "open", "closed"] },
                "add_labels": list("Names"),
                "remove_labels": list("Names"),
                "reviewers": list("Who to ask for a review"),
            }),
            json!(["number"]),
        ),
        tool(
            REVIEW,
            "Hand in a review of a pull request in the user's name. Asks the user. Refused if its head moved.",
            json!({
                "number": number,
                "head": text("From read_pull_request"),
                "verdict": { "type": "string", "enum": ["comment", "approve", "request_changes"] },
                "body": { "type": "string" },
                "comments": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "path": { "type": "string" },
                            "line": number,
                            "from": { "type": "integer", "description": "The first line, for some lines" },
                            "removed": { "type": "boolean", "description": "The lines are gone, counted as before" },
                            "text": { "type": "string" },
                        },
                        "required": ["path", "line", "text"],
                    },
                },
            }),
            json!(["number", "head", "verdict"]),
        ),
        tool(
            MERGE,
            "Merge a pull request. Asks the user. Refused if its head moved.",
            json!({
                "number": number,
                "head": text("From read_pull_request"),
                "how": { "type": "string", "enum": ["squash", "merge", "rebase"], "description": "Squash if left out" },
                "auto": { "type": "boolean", "description": "Merge by itself once nothing stands in the way" },
            }),
            json!(["number", "head"]),
        ),
        tool(
            RERUN,
            "Run a check of a pull request again. Asks the user.",
            json!({ "number": number, "url": text("Of the check, from read_pull_request") }),
            json!(["number", "url"]),
        ),
        tool(
            WATCH,
            "Watch the pull request of this thread's branch: this thread is sent a message when checks fail or \
             pass, somebody comments or reviews, or it conflicts, until it is merged or closed. End your turn \
             afterwards. Not for tasks.",
            json!({ "on": { "type": "boolean", "description": "False to stop. On if left out" } }),
            json!([]),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_comes_in_steps_that_the_forge_takes() {
        let (steps, said) =
            changes(&json!({ "title": "New", "add_labels": ["bug", " "], "state": "closed" })).unwrap();
        assert_eq!(said, "Rename, label, close");
        assert_eq!(steps.len(), 3);
        assert_eq!(steps[2], Step::Act(PullAct::Close { body: String::new() }));
        // One that is closed is opened before anything else.
        let (steps, _) = changes(&json!({ "body": "", "state": "open" })).unwrap();
        assert_eq!(steps[0], Step::Act(PullAct::Reopen { body: String::new() }));
        assert!(changes(&json!({})).is_err() && changes(&json!({ "state": "gone" })).is_err());
    }

    #[test]
    fn a_review_needs_something_to_say() {
        assert!(review(&json!({ "verdict": "approve" })).is_ok());
        assert!(review(&json!({ "verdict": "comment" })).is_err());
        let of = |it: Value| review(&json!({ "verdict": "comment", "comments": [it] }));
        let found = of(json!({ "path": "a.rs", "line": 9, "from": 7, "text": "Why?" })).unwrap();
        assert_eq!((found.remarks[0].from, found.remarks[0].to), (7, 9));
        assert!(of(json!({ "path": "a.rs", "text": "Why?" })).is_err());
    }

    #[test]
    fn a_merge_names_what_was_looked_at() {
        assert!(head(&json!({ "head": " " })).is_err());
        assert_eq!(merging(&json!({})).unwrap(), MergeAct::Merge { how: Merging::Squash, delete: false });
        assert_eq!(
            merging(&json!({ "auto": true, "how": "rebase" })).unwrap(),
            MergeAct::Auto(Merging::Rebase)
        );
        assert!(merging(&json!({ "how": "fast" })).is_err());
    }
}
