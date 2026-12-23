//! What an agent changes about threads: its own one, those it gave tasks to, and with the user's leave the others of
//! its project.

use crucible_core::State;
use crucible_proto::{Failure, FailureKind, OwnTool, ThreadId, TurnId};
use serde_json::{Value, json};

pub const START: &str = "thread_start";
pub const CHANGE: &str = "thread_change";
pub const QUEUE: &str = "thread_queue";
pub const ALL: [&str; 3] = [START, CHANGE, QUEUE];

const HOUR: f64 = 60.0 * 60.0 * 1000.0;
/// A year. Nobody means more.
const LONGEST: f64 = 24.0 * 365.0;

/// What `thread_change` does with a thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Rename,
    Pin(bool),
    Snooze,
    Wake,
    Settle,
    Reopen,
    Archive,
    Unread,
    Stop,
    Configure,
    Fork,
    MergeBack,
}

const CHANGES: [(&str, Change, &str); 13] = [
    ("rename", Change::Rename, "Rename"),
    ("pin", Change::Pin(true), "Pin"),
    ("unpin", Change::Pin(false), "Unpin"),
    ("snooze", Change::Snooze, "Snooze"),
    ("wake", Change::Wake, "Wake"),
    ("settle", Change::Settle, "Settle"),
    ("reopen", Change::Reopen, "Reopen"),
    ("archive", Change::Archive, "Archive"),
    ("unread", Change::Unread, "Mark as unread"),
    ("stop", Change::Stop, "Stop"),
    ("configure", Change::Configure, "Change the model of"),
    ("fork", Change::Fork, "Fork"),
    ("merge_back", Change::MergeBack, "Merge back"),
];

impl Change {
    pub fn of(arguments: &Value) -> Result<Self, Failure> {
        let act = arguments["act"].as_str().unwrap_or_default();
        CHANGES.iter().find(|it| it.0 == act).map(|it| it.1).ok_or_else(|| {
            let all: Vec<&str> = CHANGES.iter().map(|it| it.0).collect();
            Failure::new(FailureKind::Invalid, format!("act is one of {}", all.join(", ")))
        })
    }

    /// What the user is asked, with the title of the thread.
    pub fn question(self, title: &str) -> String {
        let verb = CHANGES.iter().find(|it| it.1 == self).map_or("Change", |it| it.2);
        format!("{verb} the thread \"{title}\"")
    }

    /// Whether the user has to agree although it is the agent's own thread: it may cost more, or tells another thread
    /// something.
    pub fn always_asks(self) -> bool {
        matches!(self, Self::Configure | Self::MergeBack)
    }

    /// Whether that is only possible at rest, so that it waits for the end of the agent's own turn.
    pub fn needs_rest(self) -> bool {
        matches!(self, Self::Settle | Self::Archive | Self::MergeBack)
    }
}

/// What `thread_queue` does with the messages that wait.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Waiting {
    List,
    Change { message: TurnId, text: String },
    Remove { message: TurnId },
    Move { message: TurnId, before: Option<TurnId> },
    SendNow { message: TurnId },
}

impl Waiting {
    pub fn of(arguments: &Value) -> Result<Self, Failure> {
        let wrong = |said: &str| Failure::new(FailureKind::Invalid, said);
        let id = |key: &str| arguments[key].as_str().and_then(|it| it.trim().parse::<TurnId>().ok());
        let message = || id("message").ok_or_else(|| wrong("name the message by its id, from list"));
        Ok(match arguments["act"].as_str().unwrap_or_default() {
            "list" => Self::List,
            "change" => {
                let text = arguments["text"].as_str().map(str::trim).filter(|it| !it.is_empty());
                Self::Change { message: message()?, text: text.ok_or_else(|| wrong("give the text"))?.into() }
            }
            "remove" => Self::Remove { message: message()? },
            "move" => Self::Move { message: message()?, before: id("before") },
            "send_now" => Self::SendNow { message: message()? },
            _ => return Err(wrong("act is one of list, change, remove, move and send_now")),
        })
    }

    pub fn question(&self, title: &str) -> String {
        let what = match self {
            Self::List => "Read",
            Self::Change { .. } => "Change",
            Self::Remove { .. } => "Remove",
            Self::Move { .. } => "Move",
            Self::SendNow { .. } => "Send at once",
        };
        format!("{what} a message that waits in the thread \"{title}\"")
    }
}

/// The messages that wait, a line each, in the order they are sent.
pub fn waiting(state: &State, thread: ThreadId) -> Result<String, Failure> {
    let found = state.threads.get(&thread).ok_or(Failure::from(crucible_proto::Reason::NoThread))?;
    let lines: Vec<String> = found.queue.iter().map(|it| format!("- id {}: {}", it.turn, it.text)).collect();
    Ok(if lines.is_empty() { "No message waits.".into() } else { lines.join("\n") })
}

/// How many milliseconds to snooze for.
pub fn pause(arguments: &Value) -> Result<u64, Failure> {
    let hours = arguments["hours"].as_f64().filter(|it| *it > 0.0 && *it <= LONGEST);
    let hours = hours.ok_or_else(|| Failure::new(FailureKind::Invalid, "say for how many hours"))?;
    Ok((hours * HOUR) as u64)
}

pub fn tools() -> [OwnTool; 3] {
    let tool = |name: &str, description: &str, schema: Value| OwnTool {
        name: name.into(),
        description: description.into(),
        schema,
    };
    let text = |said: &str| json!({ "type": "string", "description": said });
    [
        tool(
            START,
            "Start a new top-level thread of this project, for work the user goes on with apart from this one. Asks \
             the user. For a part of your own work use task_start.",
            json!({
                "type": "object",
                "properties": {
                    "title": text("A few words that name it"),
                    "task": text("Its first message, with all it needs to know"),
                    "worktree": { "type": "boolean", "description": "A folder and a new branch of its own that starts at yours" },
                    "account": text("The id of an account, from list_accounts. Yours if left out"),
                    "model": text("The id of a model of that account"),
                    "effort": text("One that list_accounts names for the model"),
                    "mode": { "type": "string", "enum": super::reading::MODES.map(|it| it.0), "description": "What it may do without asking. As you if left out" },
                },
                "required": ["title", "task"],
            }),
        ),
        tool(
            CHANGE,
            "Change a thread of this project: rename, pin, unpin, snooze, wake, settle, reopen, archive, mark unread, \
             stop its turn, configure its model, fork it, or merge_back what was said in a fork into the thread it \
             came from. Asks the user before it touches a thread that is neither this one nor a task of yours. \
             Settling or archiving this one and merging back happen when your turn ends.",
            json!({
                "type": "object",
                "properties": {
                    "act": { "type": "string", "enum": CHANGES.map(|it| it.0) },
                    "thread": text("Its id, from list_threads. This one if left out"),
                    "title": text("For rename"),
                    "hours": { "type": "number", "description": "For snooze" },
                    "model": text("For configure"),
                    "effort": text("For configure"),
                },
                "required": ["act"],
            }),
        ),
        tool(
            QUEUE,
            "List the messages that wait in a thread of this project for its turn to end, or change, remove, move or \
             send_now one of them. Asks the user before any change.",
            json!({
                "type": "object",
                "properties": {
                    "act": { "type": "string", "enum": ["list", "change", "remove", "move", "send_now"] },
                    "thread": text("This one if left out"),
                    "message": text("The id of the message, from list"),
                    "text": text("For change"),
                    "before": text("For move: the id of the message it goes before. Last if left out"),
                },
                "required": ["act"],
            }),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_read_and_says_what_it_asks() {
        let of = |act: &str| Change::of(&json!({ "act": act }));
        assert_eq!(of("unpin").unwrap(), Change::Pin(false));
        assert_eq!(of("archive").unwrap().question("Old"), "Archive the thread \"Old\"");
        assert!(of("delete").is_err());
        assert!(of("configure").unwrap().always_asks() && !of("pin").unwrap().always_asks());
    }

    #[test]
    fn a_waiting_message_is_named_by_its_id() {
        let id = TurnId::new();
        let of = |it: Value| Waiting::of(&it);
        assert_eq!(of(json!({ "act": "list" })).unwrap(), Waiting::List);
        let moved = of(json!({ "act": "move", "message": id.to_string() })).unwrap();
        assert_eq!(moved, Waiting::Move { message: id, before: None });
        assert!(of(json!({ "act": "remove" })).is_err());
        assert!(of(json!({ "act": "change", "message": id.to_string(), "text": " " })).is_err());
    }

    #[test]
    fn one_snoozes_for_some_hours() {
        assert_eq!(pause(&json!({ "hours": 0.5 })).unwrap(), 30 * 60 * 1000);
        assert!(pause(&json!({ "hours": 0 })).is_err() && pause(&json!({})).is_err());
    }
}
