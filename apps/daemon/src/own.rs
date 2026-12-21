//! Crucible's own tools, which every agent gets over MCP for its own thread. `crucible mcp` serves them; the
//! daemon decides what a token may do.

use crucible_core::State;
use crucible_proto::{Failure, OwnTool, Reason, ThreadId, ThreadState};
use serde_json::json;

pub const RENAME: &str = "rename_thread";
pub const ABOUT: &str = "about_thread";
pub const SIBLINGS: &str = "list_threads";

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
            description: "List the other threads of this project with their state and branch.".into(),
            schema: none,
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
                    format!("- {title} ({}{branch})", name(it.state))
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

fn name(state: ThreadState) -> &'static str {
    match state {
        ThreadState::Active => "active",
        ThreadState::Settled => "settled",
        ThreadState::Archived => "archived",
    }
}
