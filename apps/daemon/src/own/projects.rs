//! What an agent does with the projects of the user, with the folder of its own thread, and with MCP servers.

use std::path::{Path, PathBuf};

use crucible_core::State;
use crucible_proto::{Failure, FailureKind, McpSetup, OwnTool, ProjectId, ThreadId, ThreadState};
use serde_json::{Value, json};

use super::pulls::text;

pub const LIST: &str = "list_projects";
pub const CHANGE: &str = "change_project";
pub const WORKTREE: &str = "thread_worktree";
pub const MCP: &str = "mcp_servers";
pub const TELL: &str = "tell_user";
pub const ALL: [&str; 5] = [LIST, CHANGE, WORKTREE, MCP, TELL];

/// The longest message that `tell_user` shows.
const LONGEST: usize = 30_000;
/// What an MCP server may be called, as most agents take it.
const NAMED: usize = 40;

fn wrong(said: &str) -> Failure {
    Failure::new(FailureKind::Invalid, said)
}

/// The projects, a line each.
pub fn list(state: &State, own: ThreadId) -> String {
    let own = state.threads.get(&own).and_then(|it| it.project);
    let lines = state.projects.values().map(|it| {
        let live = |thread: &&crucible_proto::Thread| {
            thread.project == Some(it.id) && thread.state != ThreadState::Archived
        };
        let threads = state.threads.values().filter(live).count();
        let own = if own == Some(it.id) { ", this thread's own" } else { "" };
        let trust = if it.trusted { "" } else { ", not trusted yet" };
        format!("- {} in {} ({threads} threads{own}{trust}), id {}", it.name, it.root, it.id)
    });
    let lines: Vec<String> = lines.collect();
    if lines.is_empty() { "No projects.".into() } else { lines.join("\n") }
}

/// What `change_project` does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Add {
        folder: PathBuf,
    },
    /// Makes the folder with an empty repository.
    Create {
        folder: PathBuf,
    },
    Clone {
        address: String,
        folder: PathBuf,
    },
    Rename {
        project: ProjectId,
        name: String,
    },
    Archive {
        project: ProjectId,
        archived: bool,
    },
    Remove {
        project: ProjectId,
    },
}

impl Change {
    pub fn of(arguments: &Value) -> Result<Self, Failure> {
        let project = || {
            let id = text(arguments, "project").and_then(|it| it.parse::<ProjectId>().ok());
            id.ok_or_else(|| wrong("name the project by its id, from list_projects"))
        };
        let folder = || {
            let folder = text(arguments, "folder").map(PathBuf::from).filter(|it| it.is_absolute());
            folder.ok_or_else(|| wrong("give the whole path of the folder"))
        };
        Ok(match arguments["act"].as_str().unwrap_or_default() {
            "add" => Self::Add { folder: folder()? },
            "create" => Self::Create { folder: folder()? },
            "clone" => {
                let address = text(arguments, "address").filter(|it| !it.starts_with('-'));
                let address = address.ok_or_else(|| wrong("give the address of the repository"))?;
                Self::Clone { address: address.into(), folder: folder()? }
            }
            "rename" => {
                let name = text(arguments, "name").ok_or_else(|| wrong("give the name"))?;
                Self::Rename { project: project()?, name: name.into() }
            }
            "archive" => Self::Archive { project: project()?, archived: true },
            "reopen" => Self::Archive { project: project()?, archived: false },
            "remove" => Self::Remove { project: project()? },
            _ => return Err(wrong("act is one of add, create, clone, rename, archive, reopen and remove")),
        })
    }

    /// The one it is about, unless it makes one.
    pub fn project(&self) -> Option<ProjectId> {
        match self {
            Self::Rename { project, .. } | Self::Archive { project, .. } | Self::Remove { project } => {
                Some(*project)
            }
            Self::Add { .. } | Self::Create { .. } | Self::Clone { .. } => None,
        }
    }

    /// What the user is asked, with the name of the project.
    pub fn question(&self, name: &str) -> String {
        match self {
            Self::Add { folder } => format!("Add the folder {} as a project", folder.display()),
            Self::Create { folder } => format!("Create a project in {}", folder.display()),
            Self::Clone { address, folder } => format!("Clone {address} into {}", folder.display()),
            Self::Rename { name: new, .. } => format!("Rename the project \"{name}\" to \"{new}\""),
            Self::Archive { archived: true, .. } => format!("Archive the project \"{name}\""),
            Self::Archive { .. } => format!("Reopen the project \"{name}\""),
            Self::Remove { .. } => {
                format!("Remove the project \"{name}\" from Crucible. Its folder stays")
            }
        }
    }
}

/// What `thread_worktree` does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Status,
    /// Into a worktree of its own on this new branch, or back into the folder of the project, once the turn has ended.
    /// `then` is what the thread is sent there.
    Move {
        branch: Option<String>,
        carry: bool,
        then: Option<String>,
    },
}

impl Place {
    pub fn of(arguments: &Value) -> Result<Self, Failure> {
        let carry = arguments["carry"] != false;
        let then = text(arguments, "then").map(str::to_owned);
        match arguments["act"].as_str() {
            Some("status") => Ok(Self::Status),
            Some("enter") => {
                let branch = text(arguments, "branch").ok_or_else(|| wrong("name the new branch"))?;
                Ok(Self::Move { branch: Some(branch.into()), carry, then })
            }
            Some("leave") => Ok(Self::Move { branch: None, carry, then }),
            _ => Err(wrong("act is one of status, enter and leave")),
        }
    }
}

/// What `mcp_servers` does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Servers {
    List,
    Set(Box<McpSetup>),
    Remove(String),
}

impl Servers {
    /// `project` is the one of the thread, for a server that is only for that.
    pub fn of(arguments: &Value, project: Option<ProjectId>) -> Result<Self, Failure> {
        let name = || {
            let plain = |it: &&str| {
                it.len() <= NAMED && it.chars().all(|it| it.is_ascii_alphanumeric() || "-_".contains(it))
            };
            let name = text(arguments, "name").filter(plain);
            let name = name.filter(|it| !it.eq_ignore_ascii_case(crucible_agent::Crucible::NAME));
            name.map(str::to_owned).ok_or_else(|| wrong("name it with letters, digits, - and _"))
        };
        let pairs = |key: &str| {
            let given = arguments[key].as_object().into_iter().flatten();
            given.filter_map(|(name, it)| Some((name.clone(), it.as_str()?.to_owned()))).collect::<Vec<_>>()
        };
        match arguments["act"].as_str() {
            Some("list") => Ok(Self::List),
            Some("remove") => Ok(Self::Remove(name()?)),
            Some("set") => {
                let (command, url) = (text(arguments, "command"), text(arguments, "url"));
                if command.is_some() == url.is_some() {
                    return Err(wrong("give either a command or a url"));
                }
                if url.is_some_and(|it| !it.starts_with("https://") && !it.starts_with("http://")) {
                    return Err(wrong("the url starts with https:// or http://"));
                }
                let (env, headers) = (pairs("env"), pairs("headers"));
                // Shown to nobody again, whatever is in there.
                let secrets = env.iter().chain(&headers).map(|it| it.0.clone()).collect();
                let args = arguments["args"].as_array().into_iter().flatten().filter_map(Value::as_str);
                Ok(Self::Set(Box::new(McpSetup {
                    name: name()?,
                    project,
                    command: command.unwrap_or_default().into(),
                    args: args.map(str::to_owned).collect(),
                    env,
                    url: url.map(str::to_owned),
                    headers,
                    secrets,
                    ..McpSetup::default()
                })))
            }
            _ => Err(wrong("act is one of list, set and remove")),
        }
    }
}

/// The MCP servers that the agents of the project get, a line each. Never what is in their variables and headers.
pub fn servers(found: &[McpSetup], project: Option<ProjectId>) -> String {
    let here = found.iter().filter(|it| it.project.is_none() || it.project == project);
    let lines = here.map(|it| {
        let way = it.url.clone().unwrap_or_else(|| format!("{} {}", it.command, it.args.join(" ")));
        let all = if it.project.is_some() { "this project" } else { "all projects" };
        let off = if it.off { ", off" } else { "" };
        format!("- {}: {} ({all}{off})", it.name, way.trim())
    });
    let lines: Vec<String> = lines.collect();
    if lines.is_empty() { "None is set up in Crucible.".into() } else { lines.join("\n") }
}

/// What `tell_user` shows.
pub fn told(arguments: &Value) -> Result<String, Failure> {
    let said = text(arguments, "text").ok_or_else(|| wrong("say something"))?;
    if said.chars().count() > LONGEST {
        return Err(wrong("at most 30000 characters"));
    }
    Ok(said.to_owned())
}

/// A file in the folder of the thread, for another one to get. Nothing outside of it.
pub fn file(folder: &Path, path: &str) -> Result<PathBuf, Failure> {
    let none = || wrong(&format!("there is no file {path} in the folder of this thread"));
    let found = std::fs::canonicalize(folder.join(path)).map_err(|_| none())?;
    let folder = std::fs::canonicalize(folder).map_err(|_| none())?;
    if found.starts_with(&folder) && found.is_file() { Ok(found) } else { Err(none()) }
}

pub fn tools() -> [OwnTool; 5] {
    let tool = |name: &str, description: &str, properties: Value, required: Value| OwnTool {
        name: name.into(),
        description: description.into(),
        schema: json!({ "type": "object", "properties": properties, "required": required }),
    };
    let text = |said: &str| json!({ "type": "string", "description": said });
    let act = |acts: &[&str]| json!({ "type": "string", "enum": acts });
    [
        tool(
            TELL,
            "Show the user a message in Markdown word for word before your turn ends, such as a draft or what a \
             question of yours is about. Do not repeat it in your answer.",
            json!({ "text": { "type": "string" } }),
            json!(["text"]),
        ),
        tool(
            LIST,
            "List the user's projects in Crucible with their id, folder and number of threads. Reads only.",
            json!({}),
            json!([]),
        ),
        tool(
            CHANGE,
            "Add a folder as a project, create or clone one, rename, archive, reopen or remove one. Asks the user. \
             Removing leaves the folder on the disk, and only works once its threads are archived. A new project \
             has to be trusted by the user before agents work there.",
            json!({
                "act": act(&["add", "create", "clone", "rename", "archive", "reopen", "remove"]),
                "project": text("Its id, for rename, archive, reopen and remove"),
                "folder": text("The whole path, for add, create and clone"),
                "address": text("Of the repository, for clone"),
                "name": text("For rename"),
            }),
            json!(["act"]),
        ),
        tool(
            WORKTREE,
            "Say where this thread works and which worktrees there are, or move this thread: enter a worktree of \
             its own on a new branch, or leave it for the folder of the project. It moves when your turn ends, so \
             call it last.",
            json!({
                "act": act(&["status", "enter", "leave"]),
                "branch": text("The new one, for enter"),
                "carry": { "type": "boolean", "description": "Take changes that are not committed along. Yes if left out" },
                "then": text("What you are told there to go on. Without it the thread waits for the user"),
            }),
            json!(["act"]),
        ),
        tool(
            MCP,
            "List the MCP servers that Crucible gives the agents of this project, set one up for this project or \
             remove one of its own. Asks the user before a change, and works only where this thread may do \
             everything without asking. Agents get it with their next session. Write a secret as ${NAME} of an \
             environment variable, never as it is.",
            json!({
                "act": act(&["list", "set", "remove"]),
                "name": { "type": "string" },
                "command": text("The program, or else url"),
                "args": { "type": "array", "items": { "type": "string" } },
                "env": { "type": "object", "additionalProperties": { "type": "string" } },
                "url": text("For one over HTTP"),
                "headers": { "type": "object", "additionalProperties": { "type": "string" } },
            }),
            json!(["act"]),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_is_only_made_in_a_whole_path() {
        let of = |it: Value| Change::of(&it);
        assert!(of(json!({ "act": "create", "folder": "here" })).is_err());
        let folder = std::env::temp_dir();
        let add = of(json!({ "act": "add", "folder": folder })).unwrap();
        assert_eq!(add, Change::Add { folder: folder.clone() });
        assert!(of(json!({ "act": "clone", "folder": folder, "address": "--upload-pack=x" })).is_err());
        let project = ProjectId::new();
        let gone = of(json!({ "act": "remove", "project": project.to_string() })).unwrap();
        assert_eq!(gone.project(), Some(project));
        assert!(gone.question("Old").contains("Its folder stays"));
    }

    #[test]
    fn a_thread_enters_a_worktree_only_on_a_named_branch() {
        assert!(Place::of(&json!({ "act": "enter" })).is_err());
        let enter = Place::of(&json!({ "act": "enter", "branch": "new", "carry": false })).unwrap();
        assert_eq!(enter, Place::Move { branch: Some("new".into()), carry: false, then: None });
        assert_eq!(Place::of(&json!({ "act": "status" })).unwrap(), Place::Status);
    }

    #[test]
    fn what_a_server_is_given_is_a_secret() {
        let of = |it: Value| Servers::of(&it, None);
        let set = json!({ "act": "set", "name": "docs", "command": "docs-mcp", "env": { "KEY": "${KEY}" } });
        let Servers::Set(server) = of(set).unwrap() else { panic!() };
        assert_eq!(server.secrets, ["KEY"]);
        assert_eq!(servers(&[*server], None), "- docs: docs-mcp (all projects)");
        assert!(of(json!({ "act": "set", "name": "docs" })).is_err());
        assert!(of(json!({ "act": "set", "name": "docs", "url": "file:///etc" })).is_err());
        assert!(of(json!({ "act": "remove", "name": "Crucible" })).is_err());
        assert!(of(json!({ "act": "remove", "name": "a b" })).is_err());
    }

    #[test]
    fn only_files_of_the_thread_are_given_away() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("work");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("a.txt"), "a").unwrap();
        std::fs::write(dir.path().join("b.txt"), "b").unwrap();
        assert!(file(&folder, "a.txt").is_ok());
        assert!(file(&folder, "../b.txt").is_err() && file(&folder, ".").is_err());
    }
}
