//! Crucible's own tools, which every agent gets over MCP for its own thread. `crucible mcp` serves them; the
//! daemon decides what a token may do.

pub mod issues;
pub mod projects;
pub mod pulls;
pub mod reading;
pub mod threads;

use std::collections::HashMap;

use crucible_core::State;
use crucible_proto::{
    Conversation, Failure, FailureKind, GuideNow, GuideRun, ItemKind, LinkedItem, MOST_FIELDS, Mode, OwnTool,
    Reason, SecretField, SecretWish, ThreadId, ThreadState, Weighs, is_key_name, question_from,
    without_quotes,
};
use serde_json::json;

use reading::SIBLINGS;

pub const RENAME: &str = "rename_thread";
pub const ABOUT: &str = "about_thread";
pub const SEND: &str = "agent_send";
pub const TASK_START: &str = "task_start";
pub const TASK_STATUS: &str = "task_status";
pub const TASK_CANCEL: &str = "task_cancel";
pub const TASK_REPORT: &str = "task_report";
pub const ACCOUNTS: &str = "list_accounts";
pub const ADVISOR: &str = "advisor_ask";
pub const SECRET: &str = "request_secret";

/// How many guides an agent may have written at once.
pub const MOST_GUIDES: usize = 20;

/// How often an agent may ask its advisor before the user writes again.
pub const MOST_ADVICE: u8 = 3;

/// What an agent asks for with `task_start`.
#[derive(Clone, Debug)]
pub struct TaskWish {
    pub title: String,
    pub task: String,
    pub worktree: bool,
    /// Another account than the parent's, by its id.
    pub account: Option<String>,
    /// One of that account's models.
    pub model: Option<String>,
    /// One of [`KINDS`].
    pub kind: Option<String>,
    /// What it may do without asking, unless that is as in the parent.
    pub mode: Option<Mode>,
    pub effort: Option<String>,
    /// Not a subagent of the thread, but a thread of the user's beside it.
    pub apart: bool,
}

/// The kinds of task `task_start` knows.
pub const KINDS: [&str; 4] = ["search", "light", "normal", "hard"];

/// The classes of model a kind of task calls for, the first that has a model that can work. Alone, a thread
/// gives tasks as the balanced team does.
pub fn classes_for(kind: &str, team: Option<crucible_proto::Team>) -> &'static [crucible_proto::ModelClass] {
    use crucible_proto::ModelClass::{Cheap, Local, Medium};
    use crucible_proto::Team::{Balanced, Frugal, Thorough};
    match (team.unwrap_or(Balanced), kind) {
        (Frugal, "search" | "light") => &[Local, Cheap],
        (Frugal, _) => &[Cheap, Local],
        (Balanced, "hard") => &[Medium, Cheap],
        (Balanced, _) => &[Cheap],
        (Thorough, _) => &[Medium],
    }
}

/// What a thread that works as a team is told with `task_start`.
pub fn team_note(team: crucible_proto::Team) -> String {
    let workers = match team {
        crucible_proto::Team::Frugal => "cheap or local models",
        crucible_proto::Team::Balanced => "cheap models, medium ones for hard parts",
        crucible_proto::Team::Thorough => "medium models",
    };
    format!(
        " The user wants you to lead a team: workers with {workers} and an advisor with a strong model. Split the \
         work into parts that each have one goal, the context they need, what they leave alone and a check that \
         says they are done, and give each with a kind. Parts that touch the same files go one after the other, \
         parallel ones with worktree. Ask advisor_ask after looking around and before settling on a way, when \
         the same error comes twice or the approach changes, and before you say you are done. Check each \
         report yourself, merge the results, and do small things yourself. If a worker fails twice, improve \
         the task, use a harder kind or ask the advisor; never try the same a third time."
    )
}

pub const MACHINE: &str = "machine_status";
pub const MODELS: &str = "local_models";
pub const VMS: &str = "list_vms";
pub const ISSUE: &str = "read_issue";
pub const PULLS: &str = "list_pull_requests";
pub const PULL: &str = "read_pull_request";
pub const CHECK_LOG: &str = "read_check_log";
pub const GUIDE: &str = "read_pull_request_guide";
pub const GUIDES_WRITE: &str = "write_pull_request_guides";
pub const VM_CONTROL: &str = "vm_control";
pub const STORAGE: &str = "storage_status";
pub const FIND: &str = "find_tools";
pub const CLEAN_BUILD: &str = "clean_build_folder";

pub const PULL_LINK: &str = "link_pull_request";
pub const PULL_UNLINK: &str = "unlink_pull_request";
pub const ISSUE_LINK: &str = "link_issue";
pub const ISSUE_UNLINK: &str = "unlink_issue";

pub const MODEL_LOAD: &str = "model_load";
pub const MODEL_UNLOAD: &str = "model_unload";
pub const LLAMA_START: &str = "llama_server_start";
pub const LLAMA_STOP: &str = "llama_server_stop";

/// The groups of tools, which the user can switch off each.
pub const GROUPS: [&str; 16] = [
    "threads",
    "thread-control",
    "projects",
    "mcp-control",
    "agents",
    "machine",
    "machines",
    "storage",
    "models",
    "model-control",
    "vms",
    "vm-control",
    "forge",
    "forge-write",
    "browser",
    LOGINS,
];
/// Not tools, but a permission: threads that another agent started use the project's browser, with the user's
/// logins there, instead of an empty one of their own.
pub const LOGINS: &str = "browser-logins";
/// The groups that change something on the computer or for others to see: off until the user switches them on.
pub const OPT_IN: [&str; 6] =
    ["mcp-control", "model-control", "vm-control", "forge-write", "browser", LOGINS];

/// The groups whose tools an agent needs seldom: not listed until it finds them with `find_tools`, to keep
/// what it reads at the start short.
pub const RARE: [&str; 9] = [
    "thread-control",
    "projects",
    "mcp-control",
    "storage",
    "vms",
    "vm-control",
    "model-control",
    "forge-write",
    "browser",
];

/// The group of the tools that use the browser.
pub const BROWSER: &str = "browser";

/// The groups that are `off` where a project says itself whether agents may use the browser.
pub fn off_in(mut off: Vec<String>, browser: Option<bool>) -> Vec<String> {
    if let Some(on) = browser {
        off.retain(|it| it != BROWSER);
        if !on {
            off.push(BROWSER.to_owned());
        }
    }
    off
}

/// The group a tool belongs to.
pub fn group(tool: &str) -> &'static str {
    match tool {
        RENAME | ABOUT | SIBLINGS | FIND | SECRET => "threads",
        tool if crate::html::TOOLS.contains(&tool) => "threads",
        projects::TELL => "threads",
        projects::LIST | projects::CHANGE => "projects",
        projects::MCP => "mcp-control",
        projects::WORKTREE => "thread-control",
        tool if threads::ALL.contains(&tool) => "thread-control",
        MACHINE => "machine",
        MODELS => "models",
        VMS => "vms",
        VM_CONTROL => "vm-control",
        STORAGE | CLEAN_BUILD => "storage",
        MODEL_LOAD | MODEL_UNLOAD | LLAMA_START | LLAMA_STOP => "model-control",
        tool if crate::browser::TOOLS.contains(&tool) => "browser",
        tool if crate::machines::agents::ALL.contains(&tool) => "machines",
        issues::LIST | ISSUE | PULLS | PULL | CHECK_LOG | GUIDE | GUIDES_WRITE => "forge",
        PULL_LINK | PULL_UNLINK | ISSUE_LINK | ISSUE_UNLINK => "forge",
        tool if issues::WRITES.contains(&tool) || pulls::ALL.contains(&tool) => "forge-write",
        _ => "agents",
    }
}

/// The tools that wait for the user or for another thread.
const WAITS: [&str; 8] =
    [SECRET, SEND, TASK_START, ADVISOR, reading::WAIT, threads::START, threads::CHANGE, threads::QUEUE];

/// Whether the tool may wait for the user or for another thread.
pub fn waits(tool: &str) -> bool {
    WAITS.contains(&tool)
        || projects::ALL.contains(&tool)
        || issues::WRITES.contains(&tool)
        || pulls::ALL.contains(&tool)
}

/// How often a message may be passed on from agent to agent before the user has to write again.
pub const MOST_HOPS: u8 = 8;
/// How many of the newest messages an advisor gets.
const NEWEST: usize = 10;

fn linking(name: &str, description: &str) -> OwnTool {
    let schema = json!({
        "type": "object",
        "properties": { "number": { "type": "integer" } },
        "required": ["number"],
    });
    OwnTool { name: name.into(), description: description.into(), schema }
}

/// The tools, as the agent sees them.
pub fn tools() -> Vec<OwnTool> {
    let none = json!({ "type": "object", "properties": {} });
    vec![
        OwnTool {
            name: FIND.into(),
            description: "Load tools that are not listed yet, by words of what they do. There are tools for \
                          storage and build folders, virtual machines and their control, the control of local \
                          models, changing issues and pull requests, the user's projects, MCP servers, and a \
                          browser. What is found is listed from then on."
                .into(),
            schema: json!({
                "type": "object",
                "properties": { "query": { "type": "string", "description": "For example: browser, vm, storage" } },
                "required": ["query"],
            }),
        },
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
            name: SECRET.into(),
            description: "Ask the user for a password, key or code in a private card, one value for each input. \
                          Open it instead of offering it, and never ask for a secret in the conversation. You get \
                          a file with the value, never the value: read it only inside a command, such as \
                          `tool login \"$(cat <file>)\"`, and never print it. It is deleted after 24 hours."
                .into(),
            schema: json!({
                "type": "object",
                "properties": {
                    "label": { "type": "string", "description": "The title of the card, such as GitHub webhook secret" },
                    "reason": { "type": "string", "description": "What it is for and where to get it. A link goes into url" },
                    "url": { "type": "string", "description": "The page to sign in or to get the value" },
                    "placeholder": { "type": "string" },
                    "fields": {
                        "type": "array",
                        "maxItems": MOST_FIELDS,
                        "description": "Several values in one card, such as an address and a password. You get files by their names",
                        "items": {
                            "type": "object",
                            "properties": {
                                "name": { "type": "string", "description": "Letters, digits and _" },
                                "label": { "type": "string" },
                                "placeholder": { "type": "string" },
                                "secret": { "type": "boolean", "description": "false shows what is typed, such as an address" },
                                "optional": { "type": "boolean" },
                            },
                            "required": ["name", "label"],
                        },
                    },
                },
                "required": ["label", "reason"],
            }),
        },
        OwnTool {
            name: MACHINE.into(),
            description: "Say how Crucible's daemon on this computer is doing: its version, since when it runs, \
                          how many threads it knows and how many agents work right now."
                .into(),
            schema: none.clone(),
        },
        OwnTool {
            name: MODELS.into(),
            description: "List the graphics cards of this computer with their memory and who uses them, and \
                          the local models of Ollama and llama-server, and what llama-server runs and \
                          on which port."
                .into(),
            schema: none.clone(),
        },
        OwnTool {
            name: MODEL_LOAD.into(),
            description: "Load a model of Ollama on this computer into memory, so that it answers at once. \
                          The name as local_models lists it."
                .into(),
            schema: json!({
                "type": "object",
                "properties": { "model": { "type": "string" } },
                "required": ["model"],
            }),
        },
        OwnTool {
            name: MODEL_UNLOAD.into(),
            description: "Unload a model of Ollama on this computer, so that its memory is free.".into(),
            schema: json!({
                "type": "object",
                "properties": { "model": { "type": "string" } },
                "required": ["model"],
            }),
        },
        OwnTool {
            name: LLAMA_START.into(),
            description: "Start llama-server on this computer with a GGUF file. It listens on 127.0.0.1, on the \
                          first free port from 8080 on, which local_models then tells. Ollama's models leave the \
                          graphics card first."
                .into(),
            schema: json!({
                "type": "object",
                "properties": {
                    "model": { "type": "string", "description": "The path of the GGUF file" },
                    "context": { "type": "integer", "description": "Tokens of context, 8192 if left out" },
                    "gpu_layers": { "type": "integer", "description": "Layers on the graphics card, all if left out" },
                },
                "required": ["model"],
            }),
        },
        OwnTool {
            name: LLAMA_STOP.into(),
            description: "Stop the llama-server that Crucible started on this computer.".into(),
            schema: none.clone(),
        },
        OwnTool {
            name: ISSUE.into(),
            description: "Read an issue of this thread's project with its comments. Reads only."
                .into(),
            schema: json!({
                "type": "object",
                "properties": { "number": { "type": "integer" } },
                "required": ["number"],
            }),
        },
        OwnTool {
            name: PULLS.into(),
            description: "List the pull requests of this thread's project on GitHub, GitLab or Azure DevOps with their checks. Reads only."
                .into(),
            schema: json!({
                "type": "object",
                "properties": {
                    "ended": { "type": "boolean", "description": "The merged and closed ones instead of the open ones" },
                    "search": { "type": "string", "description": "Words to look for, as the search on the server takes them" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100, "description": "30 if left out" },
                },
            }),
        },
        OwnTool {
            name: PULL.into(),
            description: "Read a pull request of this thread's project with its checks, comments, reviews and unresolved discussions. \
                          Reads only."
                .into(),
            schema: json!({
                "type": "object",
                "properties": { "number": { "type": "integer" } },
                "required": ["number"],
            }),
        },
        OwnTool {
            name: GUIDE.into(),
            description: "Read the guide through the changes of a pull request of this thread's project, if one \
                          was written, and whether one is being written. Never begins one."
                .into(),
            schema: json!({
                "type": "object",
                "properties": { "number": { "type": "integer" } },
                "required": ["number"],
            }),
        },
        OwnTool {
            name: GUIDES_WRITE.into(),
            description: "Have an agent write guides that lead a reviewer through pull requests of this thread's \
                          project. It takes minutes and costs the user's quota, so only do it when asked to. \
                          read_pull_request_guide says when one is there. Fails if the user has guides off."
                .into(),
            schema: json!({
                "type": "object",
                "properties": {
                    "numbers": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": MOST_GUIDES,
                        "items": { "type": "integer" },
                    },
                },
                "required": ["numbers"],
            }),
        },
        linking(
            PULL_LINK,
            "Link a pull request of this thread's project to this thread, so that the user sees it beside the \
             thread. The one of the thread's branch is there without that.",
        ),
        linking(PULL_UNLINK, "Remove the link to a pull request from this thread. The pull request stays as it is."),
        linking(
            ISSUE_LINK,
            "Link an issue of this thread's project to this thread, so that the user sees it beside the thread. \
             Link every issue you work on or open.",
        ),
        linking(ISSUE_UNLINK, "Remove the link to an issue from this thread. The issue stays as it is."),
        OwnTool {
            name: STORAGE.into(),
            description: "Measure how much room is free where the projects are, and the build folders of this \
                          thread's folder with their size. Measuring takes a moment. Reads only."
                .into(),
            schema: json!({ "type": "object", "properties": {} }),
        },
        OwnTool {
            name: CLEAN_BUILD.into(),
            description: "Delete a build folder that storage_status listed, such as target or node_modules, \
                          in a folder only this thread works in. The next build makes it again."
                .into(),
            schema: json!({
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"],
            }),
        },
        OwnTool {
            name: VM_CONTROL.into(),
            description: "Start a virtual machine of this computer, shut it down, start it again or pull its plug, \
                          keep its state as a snapshot or go back to one. Going back loses what happened since. \
                          The user is asked each time, except for a start and a snapshot. The names come from \
                          list_vms."
                .into(),
            schema: json!({
                "type": "object",
                "properties": {
                    "vm": { "type": "string" },
                    "act": {
                        "type": "string",
                        "enum": ["start", "shut_down", "reboot", "power_off", "snapshot", "revert"],
                    },
                    "snapshot": { "type": "string", "description": "The name of the snapshot to keep or go back to" },
                },
                "required": ["vm", "act"],
            }),
        },
        OwnTool {
            name: CHECK_LOG.into(),
            description: "Read the log of a check of a pull request, by the address read_pull_request gives \
                          for it. Reads only."
                .into(),
            schema: json!({
                "type": "object",
                "properties": { "url": { "type": "string" } },
                "required": ["url"],
            }),
        },
        OwnTool {
            name: VMS.into(),
            description: "List the virtual machines of this computer that libvirt knows, with their state, \
                          processors, memory, addresses and snapshots. Reads only."
                .into(),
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
                    "files": { "type": "array", "items": { "type": "string" }, "description": "Up to 8 files from your folder, by their paths" },
                },
                "required": ["thread", "text"],
            }),
        },
        OwnTool {
            name: ACCOUNTS.into(),
            description: "List the accounts that a subagent can run with: their id, name and agent. With account \
                          the models, efforts and modes of that one."
                .into(),
            schema: json!({
                "type": "object",
                "properties": { "account": { "type": "string", "description": "The id of an account" } },
            }),
        },
        OwnTool {
            name: TASK_START.into(),
            description: "Give a task to a subagent: a new thread of this project with the same agent and folder. \
                          It works on its own and reports back with a message; you do not need to ask. Tasks go \
                          two deep and six at once. With worktree it works in a folder of its own on a new branch \
                          that starts at yours, so that it changes none of your files. With account it runs with \
                          another account, even another agent, from list_accounts, with that account's usual model. \
                          With model it runs with that model of the account, or of yours if none is given. \
                          With kind and neither of both it runs with the first model the user put in the class that \
                          kind calls for: cheap for search, light and normal, medium for hard. Without either it \
                          keeps your model. Explaining a task that is quicker done than said costs more than \
                          doing it yourself."
                .into(),
            schema: json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "A few words that name the task" },
                    "task": { "type": "string", "description": "What to do, with all it needs to know" },
                    "worktree": { "type": "boolean", "description": "A folder and a branch of its own" },
                    "account": { "type": "string", "description": "The id of an account, from list_accounts" },
                    "model": { "type": "string", "description": "The id of a model of that account" },
                    "kind": {
                        "type": "string",
                        "enum": ["search", "light", "normal", "hard"],
                        "description": "How hard the task is, which decides the class of model",
                    },
                    "effort": { "type": "string", "description": "How hard the model thinks, one that list_accounts names for it" },
                    "mode": {
                        "type": "string",
                        "enum": reading::MODES.map(|it| it.0),
                        "description": "What it may do without asking, never more than you. As you if left out",
                    },
                    "wait": { "type": "boolean", "description": "Up to 10 minutes for the result, if you cannot go on without it" },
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
            name: ADVISOR.into(),
            description: "Ask an advisor for a short second opinion: an agent that reads the project and this \
                          thread's newest messages but changes nothing. Ask after looking around and before \
                          choosing a way, when the same error comes twice or the approach changes, and before \
                          saying it is done. At most three questions until the user writes again. Waits for \
                          the answer, which says what it thinks, the next step and the greatest risk. If the \
                          advice contradicts what you see in the files, ask once more, then decide yourself."
                .into(),
            schema: json!({
                "type": "object",
                "properties": {
                    "question": { "type": "string", "description": "What to advise on, with what was tried" },
                    "account": { "type": "string", "description": "The id of the account the advisor runs with, from list_accounts. The first question decides it; this thread's account if left out" },
                },
                "required": ["question"],
            }),
        },
    ]
    .into_iter()
    .chain(reading::tools())
    .chain(threads::tools())
    .chain(projects::tools())
    .chain([issues::list()])
    .chain(issues::writing())
    .chain(pulls::tools())
    .chain(crate::browser::agent_tools())
    .collect()
}

/// What every agent is told about where it runs, in one line, since some programs are started through a script that
/// takes no more. `off` are the groups it does not have, and `port`
/// is the first of those that its worktree has to itself.
pub fn note(off: &[String], unsigned: bool, port: Option<u16>) -> String {
    let mut said = vec![
        "You work in Crucible, an app in which the user follows this conversation. Mention that only if it matters. \
         Your answers are shown as Markdown with tables, TeX formulas and Mermaid diagrams, and with images, films \
         and sounds from files: `![what it shows](/full/path/shot.png)`. Link the project's files that you name, \
         with the line if it matters, so that the user can open them: `[main.rs:42](src/main.rs:42)`. Neither path \
         may have spaces.",
    ];
    if !off.iter().any(|it| it == group(PULL_LINK)) {
        said.push(
            "Link every pull request and issue that you open or take on to this thread with link_pull_request and \
             link_issue. Only the pull request of the thread's branch is there without that.",
        );
    }
    if unsigned {
        said.push(
            "The user is the only author of commits and pull requests: no Co-authored-by trailer and no line there \
             that names you or your program, whatever else you were told about attribution.",
        );
    }
    let mut said = said.join(" ");
    if let Some(port) = port {
        said.push_str(&format!(
            " The ports {port} to {} belong to this worktree, and CRUCIBLE_PORT holds the first. Let servers that you \
             start here listen on these unless the user wants another, since other worktrees may run theirs now.",
            port + crucible_agent::port::COUNT - 1
        ));
    }
    said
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
            said.extend(thread.links.iter().map(|it| match &it.item {
                LinkedItem::Pull(it) => format!("Linked pull request: #{} {}", it.number, it.title),
                LinkedItem::Issue(it) => format!("Linked issue: #{} {}", it.number, it.title),
            }));
            Ok(said.join("\n"))
        }
        _ => Err(Failure::new(
            crucible_proto::FailureKind::NotFound,
            format!("there is no tool called {tool}"),
        )),
    }
}

/// What an agent asks the user for, if it can be asked like this.
pub fn secret_wish(arguments: &serde_json::Value) -> Result<SecretWish, Failure> {
    let wrong = |said: &str| Failure::new(FailureKind::Invalid, said);
    let said = |of: &serde_json::Value, key: &str| {
        of[key].as_str().map(str::trim).filter(|it| !it.is_empty()).map(str::to_owned)
    };
    let needs =
        |of: &serde_json::Value, key: &str| said(of, key).ok_or_else(|| wrong(&format!("{key} is missing")));
    let url = said(arguments, "url");
    if url.as_ref().is_some_and(|it| !(it.starts_with("https://") || it.starts_with("http://"))) {
        return Err(wrong("url has to begin with https:// or http://"));
    }
    let mut fields: Vec<SecretField> = Vec::new();
    for it in arguments["fields"].as_array().into_iter().flatten() {
        let field = SecretField {
            name: needs(it, "name")?,
            label: needs(it, "label")?,
            placeholder: said(it, "placeholder"),
            plain: it["secret"] == false,
            optional: it["optional"] == true,
        };
        if !is_key_name(&field.name) || fields.iter().any(|other| other.name == field.name) {
            return Err(wrong("each field needs a name of its own of letters, digits and _"));
        }
        fields.push(field);
    }
    if fields.len() > MOST_FIELDS {
        return Err(wrong("these are too many fields"));
    }
    let (label, reason) = (needs(arguments, "label")?, needs(arguments, "reason")?);
    Ok(SecretWish { label, reason, url, placeholder: said(arguments, "placeholder"), fields })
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

/// What an advisor gets: who asks, what was said there and the question.
pub fn advice(title: &str, asker: ThreadId, said: &str, question: &str, first: bool) -> String {
    let how = if first {
        "You advise the agent of another thread, not the user. You may read the project but change nothing. \
         Answer in under 700 tokens with three parts: what you think, the next step, the greatest risk.\n\n"
    } else {
        ""
    };
    format!("{how}{}", question_from(title, asker, said, question))
}

/// What the advisor said after the last question to it.
pub fn answer(conversation: &Conversation) -> String {
    reading::answer(conversation).unwrap_or_else(|| "The advisor gave no answer.".into())
}

/// The newest messages of a conversation, the oldest of them first.
pub fn recent(conversation: &Conversation) -> String {
    let said: Vec<String> = conversation
        .items
        .iter()
        .filter_map(|it| match &it.kind {
            ItemKind::User { text, .. } => Some(format!("User: {}", without_quotes(text))),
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
    !account.missing && !account.off() && account.problem.is_none() && account.same_as.is_none()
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

/// What `task_start` and `thread_start` are asked for.
pub fn wish(arguments: &serde_json::Value) -> Result<TaskWish, Failure> {
    let wrong = |said: &str| Failure::new(FailureKind::Invalid, said);
    let text = |key: &str| {
        let said = arguments[key].as_str().map(str::trim).filter(|it| !it.is_empty());
        said.map(str::to_owned)
    };
    let kind = text("kind");
    if kind.as_deref().is_some_and(|it| !KINDS.contains(&it)) {
        return Err(wrong("kind is one of search, light, normal and hard"));
    }
    let mode = match text("mode") {
        None => None,
        Some(mode) => {
            let known = reading::MODES.iter().find(|it| it.0 == mode);
            let known = known.ok_or_else(|| {
                wrong("mode is one of read_only, supervised, accept_edits, automatic and full")
            })?;
            Some(known.1)
        }
    };
    let (Some(title), Some(task)) = (text("title"), text("task")) else {
        return Err(wrong("a task needs a title and what to do"));
    };
    Ok(TaskWish {
        title,
        task,
        worktree: arguments["worktree"] == true,
        account: text("account"),
        model: text("model"),
        kind,
        mode,
        effort: text("effort"),
        apart: false,
    })
}

/// What `list_accounts` says about one of them.
pub fn choices(account: &crucible_proto::Account) -> String {
    let named = |it: &&(&'static str, Mode)| account.capabilities.modes.contains(&it.1);
    let modes: Vec<&str> = reading::MODES.iter().filter(named).map(|it| it.0).collect();
    let mut said = vec![format!("Modes: {}", modes.join(", "))];
    if !account.capabilities.efforts.is_empty() {
        said.push(format!("Efforts: {}", account.capabilities.efforts.join(", ")));
    }
    said.extend(account.models.iter().map(|it| {
        let efforts = if it.efforts.is_empty() || it.steady {
            String::new()
        } else {
            format!(", efforts {}", it.efforts.join(", "))
        };
        format!("- {}: {}{efforts}", it.id, it.name)
    }));
    said.join("\n")
}

/// Whether the account takes this effort for the model, or for the one it takes by itself.
pub fn effort_fits(
    account: &crucible_proto::Account,
    model: Option<&str>,
    effort: &str,
) -> Result<(), Failure> {
    let known = model.and_then(|id| account.models.iter().find(|it| it.id == id));
    let own = known.map(|it| &it.efforts).filter(|it| !it.is_empty());
    let efforts = own.unwrap_or(&account.capabilities.efforts);
    if efforts.iter().any(|it| it == effort) {
        return Ok(());
    }
    Err(Failure::new(FailureKind::Invalid, format!("effort is one of: {}", efforts.join(", "))))
}

/// What `local_models` says.
pub fn local(found: &crucible_proto::Local) -> String {
    let mut said = Vec::new();
    for gpu in &found.gpus {
        let busy = gpu.busy.map(|it| format!(", {it}% busy")).unwrap_or_default();
        said.push(format!("GPU {}: {} of {} MiB in use{busy}", gpu.name, gpu.used, gpu.total));
    }
    if found.gpus.is_empty() {
        said.push("No graphics card by NVIDIA found.".into());
    }
    for it in &found.consumers {
        let used = it.used.map(|it| format!(", {it} MiB")).unwrap_or_default();
        said.push(format!("Uses the GPU: {} (process {}{used})", it.name, it.pid));
    }
    match &found.ollama {
        None => said.push("Ollama is not installed.".into()),
        Some(ollama) => {
            said.push(format!("Ollama {}", ollama.version.as_deref().unwrap_or("(version unknown)")));
            match &ollama.models {
                Ok(models) if models.is_empty() => said.push("No models yet.".into()),
                Ok(models) => said.extend(models.iter().map(|it| {
                    let loaded = it.loaded.as_ref().map(|it| format!(", loaded on {it}")).unwrap_or_default();
                    format!("- {} ({}{loaded})", it.name, it.size)
                })),
                Err(error) => said.push(format!("Its models could not be listed: {error}")),
            }
        }
    }
    said.push(match &found.llama_server {
        Some(version) => format!("llama-server {version} is installed."),
        None => "llama-server is not installed.".into(),
    });
    if let Some(running) = &found.llama_running {
        let start = &running.start;
        said.push(match &running.ended {
            None => format!(
                "llama-server runs {} on http://127.0.0.1:{} with {} tokens of context.",
                start.model, start.port, start.context
            ),
            Some(how) => format!("llama-server ran {} and {how}.", start.model),
        });
    }
    said.join("\n")
}

/// Issues, a line each.
pub fn issues(found: &[crucible_proto::Issue]) -> String {
    if found.is_empty() {
        return "No issues.".into();
    }
    let lines: Vec<String> = found
        .iter()
        .map(|it| {
            let labels =
                if it.labels.is_empty() { String::new() } else { format!(" [{}]", it.labels.join(", ")) };
            let closed = if it.not_planned {
                " (closed, not planned)"
            } else if it.closed {
                " (closed)"
            } else {
                ""
            };
            format!(
                "{} {}{labels}{closed}, by {}, {} comments",
                it.called(),
                it.title,
                it.author,
                it.comments
            )
        })
        .collect();
    lines.join("\n")
}

/// What was said, the oldest first.
fn remarks(said: &mut Vec<String>, remarks: &[crucible_proto::Remark]) {
    for it in remarks {
        let on = it.on.as_ref().map(|(file, line)| format!(" on {file}:{line}")).unwrap_or_default();
        said.push(format!("\n{}{on}:\n{}", it.author, it.body.trim()));
    }
}

pub fn issue(number: u64, found: &crucible_proto::IssueDetail) -> String {
    let title = found.issue.as_ref();
    let title = title.map_or_else(|| format!("#{number}"), |it| format!("{} {}", it.called(), it.title));
    let mut said = vec![title, String::new(), found.body.trim().to_owned()];
    if let Some(parent) = &found.parent {
        said.push(format!("\nPart of {}.", parent.called()));
    }
    remarks(&mut said, &found.remarks);
    said.join("\n")
}

pub fn pulls(found: &[crucible_proto::Pull]) -> String {
    if found.is_empty() {
        return "No pull requests.".into();
    }
    let lines: Vec<String> = found
        .iter()
        .map(|it| {
            let state = match it.state {
                crucible_proto::PullState::Open => "open",
                crucible_proto::PullState::Draft => "draft",
                crucible_proto::PullState::Merged => "merged",
                crucible_proto::PullState::Closed => "closed",
            };
            let checks = &it.checks;
            let conflicts = if it.conflicts { ", has conflicts" } else { "" };
            format!(
                "#{} {} ({state}, {} into {}; checks: {} passed, {} failed, {} pending{conflicts})",
                it.number, it.title, it.branch, it.base, checks.passed, checks.failed, checks.pending
            )
        })
        .collect();
    lines.join("\n")
}

pub fn pull(number: u64, found: &crucible_proto::PullDetail) -> String {
    let mut said = vec![
        format!("Pull request #{number}, {}", pulls::standing(found)),
        String::new(),
        found.body.trim().to_owned(),
    ];
    if !found.checks.is_empty() {
        said.push("\nChecks:".into());
        for it in &found.checks {
            let state = match it.state {
                crucible_proto::CheckState::Failed => "failed",
                crucible_proto::CheckState::Pending => "pending",
                crucible_proto::CheckState::Passed => "passed",
            };
            match &it.url {
                Some(url) => said.push(format!("- {}: {state} ({url})", it.name)),
                None => said.push(format!("- {}: {state}", it.name)),
            }
        }
    }
    remarks(&mut said, &found.remarks);
    said.extend(pulls::discussions(&found.discussions));
    said.join("\n")
}

/// A guide through a pull request whose last commit is `head`, for an agent.
pub fn guide(number: u64, head: &str, now: &GuideNow) -> String {
    let mut said = Vec::new();
    match &now.run {
        Some(GuideRun::Running { .. }) => {
            said.push(format!("A guide through pull request #{number} is being written."));
        }
        Some(GuideRun::Failed { said: why, .. }) => {
            said.push(format!("The last guide through pull request #{number} was not written: {why}"));
        }
        None => {}
    }
    let Some(guide) = &now.guide else {
        said.push(format!("Pull request #{number} has no guide."));
        return said.join("\n");
    };
    said.push(format!("Guide through pull request #{number}, written for commit {}.", guide.head));
    if guide.head != head {
        said.push("The pull request has other commits since then, so lines may have moved.".into());
    }
    for (at, stop) in guide.stops.iter().enumerate() {
        said.push(format!("\n{}. {}", at + 1, stop.title));
        if !stop.summary.is_empty() {
            said.push(stop.summary.clone());
        }
        if let Some(it) = &stop.attention {
            let kind = match it.kind {
                Weighs::Tradeoff => "tradeoff",
                Weighs::Contract => "contract",
                Weighs::Product => "product",
                Weighs::Accessibility => "accessibility",
                Weighs::Risk => "risk",
            };
            said.push(format!("To judge ({kind}): {}", it.note));
        }
        let about = |words: &str| if words.is_empty() { String::new() } else { format!(": {words}") };
        said.extend(stop.excerpts.iter().map(|it| {
            let gone = if it.removed { " before the change" } else { "" };
            format!("- {}:{}-{}{gone}{}", it.path, it.from, it.to, about(&it.caption))
        }));
        said.extend(stop.files.iter().map(|it| format!("- {}{}", it.path, about(&it.note))));
        said.extend(
            stop.notes
                .iter()
                .map(|it| format!("- Note on {}:{}: {}{}", it.path, it.line, it.title, about(&it.body))),
        );
        said.extend(stop.questions.iter().map(|it| format!("- Question: {it}")));
    }
    said.join("\n")
}

/// The virtual machines, for an agent.
pub fn vms(found: &crucible_proto::Vms) -> String {
    let vms = match &found.libvirt {
        None => return "libvirt is not installed.".into(),
        Some(Err(error)) => return format!("libvirt could not list its machines: {error}"),
        Some(Ok(vms)) if vms.is_empty() => return "libvirt knows no virtual machine here.".into(),
        Some(Ok(vms)) => vms,
    };
    vms.iter()
        .map(|it| {
            let state = match it.state {
                crucible_proto::VmState::Running => "running",
                crucible_proto::VmState::Paused => "paused",
                crucible_proto::VmState::Off => "off",
                crucible_proto::VmState::Other => "changing",
            };
            let mut line =
                format!("- {}: {state}, {} processors, {} MiB", it.name, it.cpus, it.memory / (1024 * 1024));
            if !it.addresses.is_empty() {
                line.push_str(&format!(", at {}", it.addresses.join(", ")));
            }
            if !it.snapshots.is_empty() {
                line.push_str(&format!(", snapshots {}", it.snapshots.join(", ")));
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_of_task_calls_for_the_classes_of_the_team() {
        use crucible_proto::ModelClass::{Cheap, Local, Medium};
        use crucible_proto::Team::{Frugal, Thorough};
        assert_eq!(classes_for("hard", None), [Medium, Cheap]);
        assert_eq!(classes_for("search", None), [Cheap]);
        assert_eq!(classes_for("light", Some(Frugal)), [Local, Cheap]);
        assert_eq!(classes_for("hard", Some(Frugal)), [Cheap, Local]);
        assert_eq!(classes_for("search", Some(Thorough)), [Medium]);
        assert!(team_note(Frugal).contains("cheap or local"));
    }

    #[test]
    fn a_guide_is_told_with_its_stops_and_how_it_stands() {
        use crucible_proto::{Attention, Covered, Excerpt, Guide, Note, Stop};
        let nothing = GuideNow::default();
        assert_eq!(guide(7, "a1", &nothing), "Pull request #7 has no guide.");
        let run = |run| GuideNow { run: Some(run), ..GuideNow::default() };
        let running = run(GuideRun::Running { head: "a1".into(), since: 1 });
        assert!(guide(7, "a1", &running).contains("is being written"));
        let failed = run(GuideRun::Failed { head: "a1".into(), at: 1, said: "no quota".into() });
        assert!(guide(7, "a1", &failed).contains("was not written: no quota"));

        let excerpt = Excerpt { path: "a.rs".into(), from: 2, to: 9, ..Excerpt::default() };
        let gone = Excerpt { removed: true, caption: "The old way".into(), ..excerpt.clone() };
        let stop = Stop {
            title: "Logs".into(),
            summary: "They are new.".into(),
            attention: Some(Attention { kind: Weighs::Contract, note: "Others read them.".into() }),
            excerpts: vec![excerpt, gone],
            files: vec![Covered { path: "b.rs".into(), note: String::new() }],
            notes: vec![Note { path: "a.rs".into(), line: 3, title: "Why".into(), body: "So.".into() }],
            questions: vec!["Who reads them?".into()],
        };
        let written = Guide { head: "a1".into(), stops: vec![stop], ..Guide::default() };
        let now = GuideNow { guide: Some(written), run: None };
        assert_eq!(
            guide(7, "a1", &now),
            "Guide through pull request #7, written for commit a1.\n\n1. Logs\nThey are new.\n\
             To judge (contract): Others read them.\n- a.rs:2-9\n- a.rs:2-9 before the change: The old way\n\
             - b.rs\n- Note on a.rs:3: Why: So.\n- Question: Who reads them?"
        );
        assert!(guide(7, "b2", &now).contains("other commits since then"));
    }

    #[test]
    fn issues_are_told_in_a_line_each() {
        let issue = crucible_proto::Issue {
            number: 7,
            title: "Crash on start".into(),
            closed: true,
            not_planned: false,
            author: "ada".into(),
            labels: vec!["bug".into()],
            comments: 2,
            ..Default::default()
        };
        assert_eq!(issues(&[issue]), "#7 Crash on start [bug] (closed), by ada, 2 comments");
        assert_eq!(issues(&[]), "No issues.");
    }

    #[test]
    fn virtual_machines_are_told_in_a_line_each() {
        let vm = crucible_proto::Vm {
            name: "builder".into(),
            state: crucible_proto::VmState::Running,
            cpus: 4,
            memory: 8 * 1024 * 1024 * 1024,
            snapshots: vec!["clean".into()],
            addresses: vec!["192.168.122.5".into()],
        };
        let found = crucible_proto::Vms { libvirt: Some(Ok(vec![vm])) };
        assert_eq!(
            vms(&found),
            "- builder: running, 4 processors, 8192 MiB, at 192.168.122.5, snapshots clean"
        );
        assert_eq!(vms(&crucible_proto::Vms { libvirt: None }), "libvirt is not installed.");
    }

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
    fn an_account_says_what_there_is_to_choose() {
        let mut account = crucible_proto::Account::default();
        account.capabilities.modes = vec![Mode::Full, Mode::ReadOnly];
        account.capabilities.efforts = vec!["low".into()];
        let deep = crucible_proto::Model {
            efforts: vec!["max".into()],
            ..crucible_proto::Model::new("deep", "Deep")
        };
        account.models = vec![crucible_proto::Model::new("quick", "Quick"), deep];
        assert_eq!(
            choices(&account),
            "Modes: read_only, full\nEfforts: low\n- quick: Quick\n- deep: Deep, efforts max"
        );
        assert!(effort_fits(&account, Some("quick"), "low").is_ok());
        assert!(effort_fits(&account, None, "low").is_ok());
        assert!(effort_fits(&account, Some("deep"), "low").is_err());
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
    fn every_tool_is_in_a_group() {
        for tool in tools() {
            assert!(GROUPS.contains(&group(&tool.name)), "{}", tool.name);
        }
        assert_eq!(group(SEND), "agents");
        assert_eq!(group(MODELS), "models");
    }

    #[test]
    fn an_agent_is_told_only_what_is_so() {
        let all = note(&[], true, Some(25_700));
        assert!(all.contains("link_issue") && all.contains("Co-authored-by"));
        assert!(all.contains(" The ports 25700 to 25709 belong to this worktree"));
        // Codex cuts it off after 4000 bytes, and Windows takes no other line in the arguments of a script.
        assert!(all.len() < 1500 && !all.contains('\n'), "{}", all.len());
        let less = note(&["forge".to_owned()], false, None);
        assert!(
            !less.contains("link_issue")
                && !less.contains("Co-authored-by")
                && !less.contains("CRUCIBLE_PORT")
        );
    }

    #[test]
    fn a_project_says_itself_whether_agents_browse() {
        let off = |all: &[&str], own| off_in(all.iter().map(|it| (*it).to_owned()).collect(), own);
        assert_eq!(off(&["vms", BROWSER], None), ["vms", BROWSER]);
        assert_eq!(off(&["vms", BROWSER], Some(true)), ["vms"]);
        assert_eq!(off(&["vms"], Some(false)), ["vms", BROWSER]);
        assert_eq!(off(&[BROWSER], Some(false)), [BROWSER]);
    }

    #[test]
    fn local_models_are_told_in_lines() {
        let found = crucible_proto::Local {
            gpus: vec![crucible_proto::Gpu { name: "RTX".into(), used: 10, total: 20, busy: Some(3) }],
            ollama: Some(crucible_proto::Ollama {
                version: Some("0.13.0".into()),
                models: Ok(vec![crucible_proto::LocalModel {
                    name: "qwen".into(),
                    size: "4.7 GB".into(),
                    loaded: Some("100% GPU".into()),
                }]),
            }),
            ..Default::default()
        };
        let said = local(&found);
        assert!(said.contains("GPU RTX: 10 of 20 MiB in use, 3% busy"), "{said}");
        assert!(said.contains("- qwen (4.7 GB, loaded on 100% GPU)") && said.contains("llama-server is not"));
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

/// The act `vm_control` asks for, `None` for one it does not know or a snapshot without a name.
pub fn vm_act(act: &str, snapshot: Option<&str>) -> Option<crucible_proto::VmAct> {
    use crucible_proto::VmAct;
    let snapshot = snapshot.map(str::trim).filter(|it| !it.is_empty()).map(str::to_owned);
    Some(match act {
        "start" => VmAct::Start,
        "shut_down" => VmAct::ShutDown,
        "reboot" => VmAct::Reboot,
        "power_off" => VmAct::PowerOff,
        "snapshot" => VmAct::Snapshot { name: snapshot? },
        "revert" => VmAct::Revert { snapshot: snapshot? },
        _ => return None,
    })
}

/// What the user has to agree to before `act`, and what they see of it. A start and a snapshot take nothing away.
pub fn vm_question(vm: &str, act: &crucible_proto::VmAct) -> Option<(String, serde_json::Value)> {
    use crucible_proto::VmAct;
    let (what, named) = match act {
        VmAct::ShutDown => ("Shut down", "shut_down"),
        VmAct::Reboot => ("Restart", "reboot"),
        VmAct::PowerOff => ("Force off", "power_off"),
        VmAct::Revert { snapshot } => {
            let title =
                format!("Set the virtual machine {vm} back to {snapshot} and lose what happened since");
            return Some((title, json!({ "act": "revert", "snapshot": snapshot, "vm": vm })));
        }
        _ => return None,
    };
    Some((format!("{what} the virtual machine {vm}"), json!({ "act": named, "vm": vm })))
}

#[cfg(test)]
mod vm_tests {
    use super::*;

    #[test]
    fn only_what_takes_something_away_is_asked_for() {
        let asked = |act, snapshot| vm_question("win11", &vm_act(act, snapshot).unwrap()).map(|it| it.0);
        assert_eq!((asked("start", None), asked("snapshot", Some("clean"))), (None, None));
        assert_eq!(asked("power_off", None).unwrap(), "Force off the virtual machine win11");
        for act in ["shut_down", "reboot"] {
            assert!(asked(act, None).is_some(), "{act}");
        }
        assert!(asked("revert", Some("clean")).unwrap().contains("back to clean"));
    }

    #[test]
    fn an_act_on_a_machine_is_read() {
        assert_eq!(vm_act("start", None), Some(crucible_proto::VmAct::Start));
        assert_eq!(
            vm_act("revert", Some(" clean ")),
            Some(crucible_proto::VmAct::Revert { snapshot: "clean".into() })
        );
        assert_eq!(vm_act("snapshot", Some("")), None);
        assert_eq!(vm_act("delete", None), None);
    }
}

/// Bytes as people read them.
pub fn bytes(bytes: u64) -> String {
    match bytes {
        it if it >= 1_000_000_000 => format!("{:.1} GB", it as f64 / 1e9),
        it if it >= 1_000_000 => format!("{} MB", it / 1_000_000),
        it => format!("{} kB", it / 1_000),
    }
}

/// What `storage_status` tells, with the build folders of `thread` only.
pub fn storage(measured: &crucible_proto::Measured, thread: crucible_proto::ThreadId) -> String {
    let mut said = vec![match measured.free {
        Some(free) => format!("Free where the projects are: {}.", bytes(free)),
        None => "How much is free is not known.".to_owned(),
    }];
    let own: Vec<_> = measured.folders.iter().filter(|it| it.threads.contains(&thread)).collect();
    if own.is_empty() {
        said.push("This thread's folder has no build folder.".into());
    }
    for it in own {
        let shared = if it.threads.len() > 1 { ", shared with other threads, so it stays" } else { "" };
        said.push(format!("- {}: {}{shared}", it.path, bytes(it.bytes)));
    }
    said.join("\n")
}

#[cfg(test)]
mod storage_tests {
    use super::*;

    #[test]
    fn a_thread_sees_its_own_build_folders() {
        let (me, other) = (crucible_proto::ThreadId::new(), crucible_proto::ThreadId::new());
        let folder =
            |path: &str, threads: Vec<crucible_proto::ThreadId>, bytes| crucible_proto::BuildFolder {
                path: path.into(),
                owner: "/srv/work".into(),
                project: None,
                threads,
                bytes,
                used: None,
                changed: false,
                kept: None,
                parts: Vec::new(),
            };
        let measured = crucible_proto::Measured {
            free: Some(42_000_000_000),
            folders: vec![
                folder("/srv/work/target", vec![me], 3_200_000_000),
                folder("/srv/main/target", vec![me, other], 900_000_000),
                folder("/srv/else/target", vec![other], 1),
            ],
            ..crucible_proto::Measured::default()
        };
        let said = storage(&measured, me);
        assert!(said.starts_with("Free where the projects are: 42.0 GB."), "{said}");
        assert!(said.contains("- /srv/work/target: 3.2 GB\n"), "{said}");
        assert!(said.contains("/srv/main/target: 900 MB, shared"), "{said}");
        assert!(!said.contains("/srv/else"), "{said}");
    }
}

/// The tools that every word of `query` fits, by name, group or description, without regard to case.
pub fn find<'a>(tools: &'a [OwnTool], query: &str) -> Vec<&'a OwnTool> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return Vec::new();
    }
    tools
        .iter()
        .filter(|tool| {
            let said = format!("{} {} {}", tool.name, group(&tool.name), tool.description).to_lowercase();
            words.iter().all(|word| said.contains(word.as_str()))
        })
        .collect()
}

#[cfg(test)]
mod find_tests {
    use super::*;

    #[test]
    fn seldom_tools_are_found_by_words() {
        let all = tools();
        let names = |query: &str| find(&all, query).iter().map(|it| it.name.as_str()).collect::<Vec<_>>();
        assert!(names("VM").contains(&VM_CONTROL));
        assert!(names("vm snapshot").contains(&VM_CONTROL));
        assert!(!names("shut down").contains(&VMS));
        assert_eq!(names("build folder"), [FIND, STORAGE, CLEAN_BUILD]);
        assert!(names("").is_empty());
    }
}
