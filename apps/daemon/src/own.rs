//! Crucible's own tools, which every agent gets over MCP for its own thread. `crucible mcp` serves them; the
//! daemon decides what a token may do.

use std::collections::HashMap;

use crucible_core::State;
use crucible_proto::{Conversation, Failure, FailureKind, ItemKind, OwnTool, Reason, ThreadId, ThreadState};
use serde_json::json;

pub const RENAME: &str = "rename_thread";
pub const ABOUT: &str = "about_thread";
pub const SIBLINGS: &str = "list_threads";
pub const SEND: &str = "agent_send";
pub const READ: &str = "agent_read";
pub const TASK_START: &str = "task_start";
pub const TASK_STATUS: &str = "task_status";
pub const TASK_CANCEL: &str = "task_cancel";
pub const TASK_REPORT: &str = "task_report";
pub const ACCOUNTS: &str = "list_accounts";

/// What an agent asks for with `task_start`.
#[derive(Debug)]
pub struct TaskWish {
    pub title: String,
    pub task: String,
    pub worktree: bool,
    /// Another account than the parent's, by its id.
    pub account: Option<String>,
}

/// How often a message may be passed on from agent to agent before the user has to write again.
pub const MOST_HOPS: u8 = 8;
/// How many of the newest messages `agent_read` gives.
const NEWEST: usize = 10;

/// The tools, as the agent sees them.
pub fn tools() -> Vec<OwnTool> {
    let none = json!({ "type": "object", "properties": {} });
    vec![
        OwnTool {
            name: RENAME.into(),
            description: "Give this thread a short title that says what it is about.".into(),
            schema: json!({
                "type": "object",
                "properties": { "title": { "type": "string", "description": "A few words, in the user's language" } },
                "required": ["title"],
            }),
        },
        OwnTool {
            name: ABOUT.into(),
            description: "Say what this thread is: its title, project, branch, folder and state.".into(),
            schema: none.clone(),
        },
        OwnTool {
            name: SIBLINGS.into(),
            description: "List the other threads of this project with their id, state and branch.".into(),
            schema: none,
        },
        OwnTool {
            name: SEND.into(),
            description:
                "Send a message to the agent of another thread of this project. It does not wait for an \
                          answer: the other agent answers with a message of its own. The user sees both. \
                          Mark it urgent only if the other agent must change what it does right now: then it \
                          reaches its running turn, where the agent allows that."
                    .into(),
            schema: json!({
                "type": "object",
                "properties": {
                    "thread": { "type": "string", "description": "The id of the thread, from list_threads" },
                    "text": { "type": "string" },
                    "urgent": { "type": "boolean", "description": "Into the other agent's running turn" },
                },
                "required": ["thread", "text"],
            }),
        },
        OwnTool {
            name: ACCOUNTS.into(),
            description: "List the accounts that a subagent can run with: their id, name and agent.".into(),
            schema: json!({ "type": "object", "properties": {} }),
        },
        OwnTool {
            name: TASK_START.into(),
            description: "Give a task to a subagent: a new thread of this project with the same agent and folder. \
                          It works on its own and reports back with a message; you do not need to ask. Tasks go \
                          two deep and six at once. With worktree it works in a folder of its own on a new branch \
                          that starts at yours, so that it changes none of your files. With account it runs with \
                          another account, even another agent, from list_accounts, with that account's usual model."
                .into(),
            schema: json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "A few words that name the task" },
                    "task": { "type": "string", "description": "What to do, with all it needs to know" },
                    "worktree": { "type": "boolean", "description": "A folder and a branch of its own" },
                    "account": { "type": "string", "description": "The id of an account, from list_accounts" },
                },
                "required": ["title", "task"],
            }),
        },
        OwnTool {
            name: TASK_STATUS.into(),
            description: "List the tasks this thread gave, with their id and state.".into(),
            schema: json!({ "type": "object", "properties": {} }),
        },
        OwnTool {
            name: TASK_CANCEL.into(),
            description: "Stop a task this thread gave, and the tasks it gave in turn.".into(),
            schema: json!({
                "type": "object",
                "properties": { "thread": { "type": "string", "description": "The id of the task's thread" } },
                "required": ["thread"],
            }),
        },
        OwnTool {
            name: TASK_REPORT.into(),
            description: "Report the result of the task this thread was given to the thread that gave it.".into(),
            schema: json!({
                "type": "object",
                "properties": { "result": { "type": "string" } },
                "required": ["result"],
            }),
        },
        OwnTool {
            name: READ.into(),
            description: "Read the newest messages of another thread of this project.".into(),
            schema: json!({
                "type": "object",
                "properties": { "thread": { "type": "string", "description": "The id of the thread, from list_threads" } },
                "required": ["thread"],
            }),
        },
    ]
}

/// What a tool that only reads says about the thread.
pub fn told(state: &State, id: ThreadId, tool: &str) -> Result<String, Failure> {
    let thread = state.threads.get(&id).ok_or(Failure::from(Reason::NoThread))?;
    let project = thread.project.and_then(|it| state.projects.get(&it));
    match tool {
        ABOUT => {
            let mut said = vec![format!(
                "Title: {}",
                if thread.title.is_empty() { "(none yet)" } else { &thread.title }
            )];
            said.push(format!("Id: {id}"));
            said.extend(project.map(|it| format!("Project: {}", it.name)));
            said.extend(thread.branch.as_ref().map(|it| format!("Branch: {it}")));
            said.push(format!("Folder: {}", thread.workdir));
            said.push(format!("State: {}", name(thread.state)));
            Ok(said.join("\n"))
        }
        SIBLINGS => {
            let others = state.threads.values().filter(|it| {
                it.id != id && it.project == thread.project && it.state != ThreadState::Archived
            });
            let lines: Vec<String> = others
                .map(|it| {
                    let title = if it.title.is_empty() { "(no title)" } else { &it.title };
                    let branch = it.branch.as_ref().map(|it| format!(", branch {it}")).unwrap_or_default();
                    format!("- {title} ({}{branch}), id {}", name(it.state), it.id)
                })
                .collect();
            Ok(if lines.is_empty() { "No other threads.".into() } else { lines.join("\n") })
        }
        _ => Err(Failure::new(
            crucible_proto::FailureKind::NotFound,
            format!("there is no tool called {tool}"),
        )),
    }
}

/// The thread that the agent names, from the text of its id.
pub fn named(arguments: &serde_json::Value) -> Result<ThreadId, Failure> {
    let id = arguments.get("thread").and_then(serde_json::Value::as_str).unwrap_or_default();
    id.trim()
        .parse()
        .map_err(|_| Failure::new(FailureKind::Invalid, "name the thread by its id from list_threads"))
}

/// The title of the thread `from`, if it may reach `to`: another thread of the same project that is not put away.
pub fn peer(state: &State, from: ThreadId, to: ThreadId) -> Result<String, Failure> {
    let sender = state.threads.get(&from).ok_or(Failure::from(Reason::NoThread))?;
    let other = state.threads.get(&to).ok_or(Failure::from(Reason::NoThread))?;
    if from == to {
        return Err(Failure::new(FailureKind::Invalid, "this is the thread itself"));
    }
    if other.project != sender.project || other.state == ThreadState::Archived {
        return Err(Failure::new(
            FailureKind::NotAllowed,
            "only threads of the same project that are not archived",
        ));
    }
    Ok(if sender.title.is_empty() { "(no title)".into() } else { sender.title.clone() })
}

/// Passes a message on: `to` gets one hop more than `from` had. Refused after [`MOST_HOPS`].
pub fn hop(hops: &mut HashMap<ThreadId, u8>, from: ThreadId, to: ThreadId) -> Result<u8, Failure> {
    let next = hops.get(&from).copied().unwrap_or_default() + 1;
    if next > MOST_HOPS {
        let said =
            format!("this chain of messages was passed on {MOST_HOPS} times: wait until the user writes");
        return Err(Failure::new(FailureKind::NotAllowed, said));
    }
    let known = hops.entry(to).or_default();
    *known = (*known).max(next);
    Ok(next)
}

/// The message as the other agent gets it, so that it never takes it for one of the user.
pub fn from_agent(title: &str, from: ThreadId, text: &str) -> String {
    format!("Message from the agent of the thread \"{title}\" (id {from}), not from the user:\n\n{text}")
}

/// The task as the subagent gets it.
pub fn task(title: &str, from: ThreadId, task: &str) -> String {
    format!(
        "Task from the agent of the thread \"{title}\" (id {from}), not from the user. When it is done, \
         report the result with the tool task_report.\n\n{task}"
    )
}

/// The tasks of a thread, one a line.
pub fn tasks(state: &State, children: &[ThreadId]) -> String {
    let lines: Vec<String> = children
        .iter()
        .filter_map(|id| state.threads.get(id))
        .map(|it| {
            let busy = if state.turns.values().any(|turn| turn.thread == it.id && turn.state.is_active()) {
                "working"
            } else {
                name(it.state)
            };
            format!("- {} ({busy}), id {}", if it.title.is_empty() { "(no title)" } else { &it.title }, it.id)
        })
        .collect();
    if lines.is_empty() { "No tasks yet.".into() } else { lines.join("\n") }
}

/// The newest messages of a conversation, the oldest of them first.
pub fn recent(conversation: &Conversation) -> String {
    let said: Vec<String> = conversation
        .items
        .iter()
        .filter_map(|it| match &it.kind {
            ItemKind::User { text, .. } => Some(format!("User: {text}")),
            ItemKind::Text { text } => Some(format!("Agent: {text}")),
            _ => None,
        })
        .collect();
    let newest = &said[said.len().saturating_sub(NEWEST)..];
    if newest.is_empty() { "No messages yet.".into() } else { newest.join("\n\n") }
}

fn name(state: ThreadState) -> &'static str {
    match state {
        ThreadState::Active => "active",
        ThreadState::Settled => "settled",
        ThreadState::Archived => "archived",
    }
}

/// The branch of a subagent's worktree: its title in a few plain words, and part of its id, so that two of the
/// same name do not meet.
pub fn task_branch(title: &str, child: ThreadId) -> String {
    let words: String =
        title.to_lowercase().chars().map(|it| if it.is_ascii_alphanumeric() { it } else { ' ' }).collect();
    let mut name = words.split_whitespace().collect::<Vec<_>>().join("-");
    if let Some((cut, _)) = name.char_indices().nth(40) {
        name.truncate(cut);
        name = name.trim_end_matches('-').to_owned();
    }
    let id = child.to_string();
    let short = &id[id.len() - 6..];
    if name.is_empty() { format!("task/{short}") } else { format!("task/{name}-{short}") }
}

/// Whether a subagent can run with the account now.
pub fn usable(account: &crucible_proto::Account) -> bool {
    !account.missing && account.problem.is_none() && account.same_as.is_none()
}

/// What `list_accounts` says.
pub fn accounts(found: impl Iterator<Item = crucible_proto::Account>) -> String {
    let lines: Vec<String> = found
        .filter(usable)
        .map(|it| {
            let agent =
                if it.provider.is_empty() { String::new() } else { format!(", agent {}", it.provider) };
            format!("- {}: {}{agent}", it.id, it.name)
        })
        .collect();
    if lines.is_empty() { "No account can be used now.".into() } else { lines.join("\n") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_usable_accounts_are_listed() {
        let account = |id: &str, problem: Option<&str>| crucible_proto::Account {
            id: id.into(),
            name: id.to_uppercase(),
            provider: "codex".into(),
            problem: problem.map(Into::into),
            ..Default::default()
        };
        let said = accounts([account("a", None), account("b", Some("signed out"))].into_iter());
        assert_eq!(said, "- a: A, agent codex");
        assert_eq!(accounts(std::iter::empty()), "No account can be used now.");
    }

    #[test]
    fn a_task_branch_is_named_after_its_title() {
        let child = ThreadId::new();
        let id = child.to_string();
        let short = &id[id.len() - 6..];
        assert_eq!(
            task_branch("Look it up, über Nacht!", child),
            format!("task/look-it-up-ber-nacht-{short}")
        );
        assert_eq!(task_branch("…", child), format!("task/{short}"));
        let long = task_branch(&"word ".repeat(20), child);
        assert!(long.len() <= "task/".len() + 40 + 7 && !long.contains("--"), "{long}");
    }

    #[test]
    fn a_chain_of_messages_stops_after_so_many_hops() {
        let (a, b) = (ThreadId::new(), ThreadId::new());
        let mut hops = HashMap::new();
        for step in 1..=MOST_HOPS {
            let (from, to) = if step % 2 == 1 { (a, b) } else { (b, a) };
            assert_eq!(hop(&mut hops, from, to).unwrap(), step);
        }
        let refused = hop(&mut hops, a, b).unwrap_err();
        assert_eq!(refused.kind, FailureKind::NotAllowed);
        // Once the user writes, it starts again.
        hops.remove(&a);
        assert_eq!(hop(&mut hops, a, b).unwrap(), 1);
    }
}
