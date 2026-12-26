//! What an agent reads of the other threads of its project.

use crucible_core::State;
use crucible_proto::{
    Conversation, Failure, FailureKind, Item, ItemKind, Mode, OwnTool, ThreadId, ThreadState, ToolState,
    without_quotes,
};
use serde_json::{Value, json};

pub const SIBLINGS: &str = "list_threads";
pub const READ: &str = "agent_read";
pub const WAIT: &str = "agent_wait";

/// How many entries `agent_read` gives unless it is told otherwise, and at most.
const USUAL: usize = 10;
const MOST: usize = 100;
/// How much of one entry it gives among others, and alone.
const SHORT: usize = 2_000;
const WHOLE: usize = 30_000;
/// How many threads one waits for at once, and how many minutes. Some agents give up on a tool after eleven.
const THREADS: usize = 12;
const MINUTES: u64 = 10;

pub fn tools() -> [OwnTool; 3] {
    let tool = |name: &str, description: &str, schema: Value| OwnTool {
        name: name.into(),
        description: description.into(),
        schema,
    };
    [
        tool(
            SIBLINGS,
            "List the other threads of this project with their id, state and branch.",
            json!({
                "type": "object",
                "properties": {
                    "search": { "type": "string", "description": "Only those with these words in the title, the branch or a message" },
                    "archived": { "type": "boolean", "description": "The archived ones too" },
                },
            }),
        ),
        tool(
            READ,
            "Read another thread of this project, the newest messages last. Each has its position: with before you \
             get older ones, with item one of them uncut.",
            json!({
                "type": "object",
                "properties": {
                    "thread": { "type": "string", "description": "The id of the thread, from list_threads" },
                    "activity": { "type": "boolean", "description": "Tools and thoughts too, not only messages" },
                    "before": { "type": "integer", "description": "Only what stands before this position" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": MOST, "description": "10 if left out" },
                    "item": { "type": "integer", "description": "The position of the only one to read" },
                },
                "required": ["thread"],
            }),
        ),
        tool(
            WAIT,
            "Wait until threads of this project are done, or one of them waits for the user, and get their last \
             answers. Only if you cannot go on without them: tasks report by themselves.",
            json!({
                "type": "object",
                "properties": {
                    "threads": { "type": "array", "items": { "type": "string" }, "maxItems": THREADS, "description": "Their ids" },
                    "minutes": { "type": "integer", "minimum": 1, "maximum": MINUTES, "description": "10 if left out" },
                },
                "required": ["threads"],
            }),
        ),
    ]
}

/// What `agent_read` is asked for.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct View {
    activity: bool,
    before: Option<usize>,
    limit: usize,
    item: Option<usize>,
}

impl View {
    pub fn of(arguments: &Value) -> Self {
        let number = |key: &str| arguments[key].as_u64().and_then(|it| usize::try_from(it).ok());
        Self {
            activity: arguments["activity"] == true,
            before: number("before"),
            limit: number("limit").unwrap_or(USUAL).clamp(1, MOST),
            item: number("item"),
        }
    }
}

/// The part of a conversation that `view` asks for, the oldest first.
pub fn page(conversation: &Conversation, view: &View) -> Result<String, Failure> {
    let items = &conversation.items;
    if let Some(at) = view.item {
        let found = items.get(at).and_then(|it| said(it, true));
        let none = || Failure::new(FailureKind::Invalid, "there is nothing at this position");
        return found.map(|(who, text)| format!("{who}: {}", short(&text, WHOLE, None))).ok_or_else(none);
    }
    let all: Vec<(usize, &str, String)> = items
        .iter()
        .enumerate()
        .take(view.before.unwrap_or(usize::MAX))
        .filter_map(|(at, it)| said(it, view.activity).map(|(who, text)| (at, who, text)))
        .collect();
    let older = all.len().saturating_sub(view.limit);
    let shown = &all[older..];
    let Some((first, ..)) = shown.first() else {
        return Ok("No messages yet.".into());
    };
    let mut lines = Vec::new();
    if older > 0 {
        lines.push(format!("{older} older ones: before {first}."));
    }
    lines.extend(
        shown.iter().map(|(at, who, text)| format!("[{at}] {who}: {}", short(text, SHORT, Some(*at)))),
    );
    Ok(lines.join("\n\n"))
}

/// Who said it, or what it is, and its words. Without `activity` only what the user and the agent said.
fn said(item: &Item, activity: bool) -> Option<(&'static str, String)> {
    let told = match &item.kind {
        ItemKind::User { text, attachments } => {
            let files: Vec<&str> = attachments.iter().map(|it| it.path.as_str()).collect();
            let files =
                if files.is_empty() { String::new() } else { format!("\nFiles: {}", files.join(", ")) };
            return Some(("User", without_quotes(text) + &files));
        }
        ItemKind::Text { text } => return Some(("Agent", text.clone())),
        _ if !activity => return None,
        ItemKind::Thinking { text, .. } => ("Thought", text.clone()),
        ItemKind::Said { text, .. } => ("Its subagent", text.clone()),
        ItemKind::Notice { text } => ("Notice", text.clone()),
        ItemKind::Page(page) => ("Page", page.title.clone()),
        ItemKind::Retry(retry) => ("Tried again", retry.why.clone()),
        ItemKind::Tool(tool) => {
            let result = tool.diff.as_deref().unwrap_or(&tool.output);
            ("Tool", format!("{} {} ({})\n{result}", tool.name, tool.title, stands(tool.state)))
        }
        ItemKind::Flow(flow) => {
            let agents = flow.agents.iter().map(|it| {
                let state = it.state.map_or("waiting", stands);
                format!("\n- {} ({state}): {}", it.name, it.result.trim())
            });
            let head = format!("{} {} ({})", flow.name, flow.about, stands(flow.state));
            ("Workflow", head + &agents.collect::<String>())
        }
        ItemKind::Unknown => return None,
    };
    (!told.1.trim().is_empty()).then_some(told)
}

fn stands(state: ToolState) -> &'static str {
    match state {
        ToolState::Running => "running",
        ToolState::Done => "done",
        ToolState::Failed => "failed",
        ToolState::Cancelled => "cancelled",
    }
}

/// The beginning of a text, and how to get all of it.
fn short(text: &str, most: usize, at: Option<usize>) -> String {
    let text = text.trim();
    let Some((cut, _)) = text.char_indices().nth(most) else { return text.to_owned() };
    let all = text.chars().count();
    let more = at.map(|it| format!(", all of it with item {it}")).unwrap_or_default();
    format!("{} … ({most} of {all} characters{more})", &text[..cut])
}

/// What the agent said after the last message to it.
pub fn answer(conversation: &Conversation) -> Option<String> {
    let asked = conversation.items.iter().rposition(|it| matches!(it.kind, ItemKind::User { .. }));
    let after = asked.map_or(&conversation.items[..], |at| &conversation.items[at + 1..]);
    let said: Vec<&str> = after
        .iter()
        .filter_map(|it| match &it.kind {
            ItemKind::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    (!said.is_empty()).then(|| said.join("\n\n"))
}

/// The other threads of the project, a line each. `found` are those where somebody said what is searched for.
pub fn siblings(state: &State, id: ThreadId, arguments: &Value, found: &[ThreadId]) -> String {
    let Some(project) = state.threads.get(&id).map(|it| it.project) else {
        return "No other threads.".into();
    };
    let words: Vec<String> = words(arguments);
    let lines: Vec<String> = state
        .threads
        .values()
        .filter(|it| it.id != id && it.project == project)
        .filter(|it| arguments["archived"] == true || it.state != ThreadState::Archived)
        .filter(|it| {
            let named = format!("{} {}", it.title, it.branch.as_deref().unwrap_or_default()).to_lowercase();
            words.iter().all(|word| named.contains(word.as_str())) || found.contains(&it.id)
        })
        .map(|it| {
            let title = if it.title.is_empty() { "(no title)" } else { &it.title };
            let branch = it.branch.as_ref().map(|it| format!(", branch {it}")).unwrap_or_default();
            format!("- {title} ({}{branch}), id {}", doing(state, it.id), it.id)
        })
        .collect();
    if lines.is_empty() { "No other threads.".into() } else { lines.join("\n") }
}

/// The words `list_threads` looks for.
pub fn words(arguments: &Value) -> Vec<String> {
    let search = arguments["search"].as_str().unwrap_or_default();
    search.split_whitespace().map(str::to_lowercase).collect()
}

/// What a thread does right now.
pub fn doing(state: &State, id: ThreadId) -> &'static str {
    if state.requests_of(id).next().is_some() {
        "waits for the user"
    } else if state.active_turn(id).is_some() {
        "working"
    } else {
        state.threads.get(&id).map_or("gone", |it| super::name(it.state))
    }
}

/// What `agent_wait` waits for, and how many minutes.
pub fn awaited(arguments: &Value) -> Result<(Vec<ThreadId>, u64), Failure> {
    let wrong = || Failure::new(FailureKind::Invalid, format!("name 1 to {THREADS} threads by their ids"));
    let named = arguments["threads"].as_array().ok_or_else(wrong)?;
    let threads: Option<Vec<ThreadId>> =
        named.iter().map(|it| it.as_str().and_then(|it| it.trim().parse().ok())).collect();
    let threads = threads.filter(|it| (1..=THREADS).contains(&it.len())).ok_or_else(wrong)?;
    Ok((threads, arguments["minutes"].as_u64().unwrap_or(MINUTES).clamp(1, MINUTES)))
}

/// Whether there is nothing to wait for any more: all are done, or one needs the user.
pub fn over(state: &State, threads: &[ThreadId]) -> bool {
    let asks = |it: &ThreadId| state.requests_of(*it).next().is_some();
    threads.iter().any(asks) || !threads.iter().any(|it| state.active_turn(*it).is_some())
}

/// How the threads stand, with the last answers of those that are done.
pub fn standing(state: &State, threads: &[ThreadId], last: impl Fn(ThreadId) -> Option<String>) -> String {
    let works = |it: ThreadId| state.active_turn(it).is_some();
    let asks = |it: ThreadId| state.requests_of(it).next().is_some();
    let lines = threads.iter().map(|it| {
        let title = state.threads.get(it).map(|it| it.title.as_str()).filter(|it| !it.is_empty());
        let head = format!("{} (id {it}): ", title.unwrap_or("(no title)"));
        head + &if asks(*it) {
            "waits for the user, who has to answer there.".to_owned()
        } else if works(*it) {
            "still works.".to_owned()
        } else {
            let last = last(*it).unwrap_or_else(|| "it said nothing.".into());
            format!("done. Its last answer:\n{}", short(&last, WHOLE / threads.len().max(1), None))
        }
    });
    lines.collect::<Vec<_>>().join("\n\n")
}

/// The names of the modes, as tools take them, from the one that may do the least.
pub const MODES: [(&str, Mode); 5] = [
    ("read_only", Mode::ReadOnly),
    ("supervised", Mode::Supervised),
    ("accept_edits", Mode::AcceptEdits),
    ("automatic", Mode::Automatic),
    ("full", Mode::Full),
];

/// Whether `one` may do more without asking than `other`.
pub fn wider(one: Mode, other: Mode) -> bool {
    let at = |mode: Mode| MODES.iter().position(|it| it.1 == mode);
    at(one) > at(other)
}

#[cfg(test)]
mod tests {
    use crucible_proto::{ItemId, Tool, ToolClass, TurnId};

    use super::*;

    fn talk(kinds: Vec<ItemKind>) -> Conversation {
        let (thread, turn) = (ThreadId::new(), TurnId::new());
        let item = |kind| Item { id: ItemId::new(), thread, turn, started: None, ended: None, kind };
        Conversation {
            seq: 0,
            turns: Vec::new(),
            items: kinds.into_iter().map(item).collect(),
            ..Conversation::default()
        }
    }

    fn text(text: &str) -> ItemKind {
        ItemKind::Text { text: text.into() }
    }

    fn user(text: &str) -> ItemKind {
        ItemKind::User { text: text.into(), attachments: Vec::new() }
    }

    fn read(talk: &Conversation, arguments: Value) -> String {
        page(talk, &View::of(&arguments)).unwrap()
    }

    #[test]
    fn a_conversation_is_read_page_by_page() {
        let tool = Tool {
            call: "c".into(),
            name: "Bash".into(),
            class: ToolClass::Command,
            title: "cargo test".into(),
            input: Value::Null,
            output: "ok".into(),
            diff: None,
            state: ToolState::Done,
            parent: None,
            images: Vec::new(),
        };
        let talk = talk(vec![user("one"), ItemKind::Tool(tool), text("two"), user("three"), text("four")]);
        assert_eq!(
            read(&talk, json!({ "limit": 2 })),
            "2 older ones: before 3.\n\n[3] User: three\n\n[4] Agent: four"
        );
        assert_eq!(read(&talk, json!({ "before": 3 })), "[0] User: one\n\n[2] Agent: two");
        assert_eq!(
            read(&talk, json!({ "before": 2, "activity": true })),
            "[0] User: one\n\n[1] Tool: Bash cargo test (done)\nok"
        );
        assert_eq!(read(&talk, json!({ "before": 0 })), "No messages yet.");
        assert_eq!(answer(&talk).as_deref(), Some("four"));
    }

    #[test]
    fn a_long_message_is_cut_unless_it_is_read_alone() {
        let long = "ä".repeat(SHORT + 5);
        let talk = talk(vec![text(&long)]);
        let cut = read(&talk, json!({}));
        assert!(cut.ends_with("… (2000 of 2005 characters, all of it with item 0)"), "{cut}");
        assert_eq!(read(&talk, json!({ "item": 0 })), format!("Agent: {long}"));
        assert!(page(&talk, &View::of(&json!({ "item": 1 }))).is_err());
    }

    #[test]
    fn one_waits_only_for_threads_that_are_named() {
        let id = ThreadId::new();
        let named = awaited(&json!({ "threads": [id.to_string()], "minutes": 90 })).unwrap();
        assert_eq!(named, (vec![id], MINUTES));
        assert!(awaited(&json!({ "threads": [] })).is_err());
        assert!(awaited(&json!({ "threads": ["me"] })).is_err());
    }

    #[test]
    fn a_wider_mode_asks_less() {
        assert!(wider(Mode::Full, Mode::Automatic) && wider(Mode::Supervised, Mode::ReadOnly));
        assert!(!wider(Mode::Supervised, Mode::Supervised) && !wider(Mode::ReadOnly, Mode::Full));
    }
}
