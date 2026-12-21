//! What sets one agent apart from the others that speak the protocol.

use crucible_agent::SessionSpec;
use crucible_proto::{Mode, Model, Tool, ToolClass};
use serde_json::Value;

/// A setting of the session. They are made one after another, because one may change what the next offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Wish {
    /// The agent's id of it or, where that differs between versions, its category.
    pub option: &'static str,
    /// The first one that is offered counts.
    pub values: Vec<String>,
    pub lacking: Lacking,
    /// Set even if the agent says it is so already.
    pub always: bool,
    /// Only offered once the agent took the model, and never worth failing for.
    pub late: bool,
}

/// What happens where the agent does not offer the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lacking {
    Skip,
    /// The agent decides. Some take more than they list.
    Try,
    /// The same, but only if it has such a setting at all.
    TryKnown,
    /// Going on would give it more rights than the user chose.
    Fail,
}

impl Wish {
    pub fn new(option: &'static str, value: impl Into<String>) -> Self {
        Self::any(option, vec![value.into()])
    }

    pub fn any(option: &'static str, values: Vec<String>) -> Self {
        Self { option, values, lacking: Lacking::Skip, always: false, late: false }
    }

    pub fn or(self, lacking: Lacking) -> Self {
        Self { lacking, ..self }
    }
}

/// How a message reaches a running turn.
#[derive(Clone, Debug, PartialEq)]
pub enum Steering {
    /// As another prompt with this `_meta`, which is answered together with the first.
    Prompt(Value),
    /// By a request of the agent's own that takes text alone. The agent says when it was read.
    Request(&'static str),
}

/// Whose an update is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Whose {
    Own,
    /// The call that starts this subagent.
    Starts(String),
    /// Of that subagent.
    Child(String),
    /// Nothing the user needs to know.
    Nobody,
}

/// What an update says besides the protocol.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    /// The agent works on the prompt.
    Started,
    /// By this name the session can be branched off after the turn.
    Prompt(String),
    /// The message that was added to the turn under this name has been read.
    Read(String),
}

pub trait Agent: Send + 'static {
    /// For messages.
    fn name(&self) -> &'static str;

    /// What it wants to know of Crucible, as `_meta` of the client's capabilities.
    fn client(&self) -> Value {
        Value::Null
    }

    /// How it signs in once it started, for one that does not do so by itself.
    fn login(&self, _hello: &Value) -> Option<String> {
        None
    }

    /// `_meta` of every session.
    fn session(&self, _hello: &Value) -> Value {
        Value::Null
    }

    /// The name of the session that was opened.
    fn opened(&mut self, _native: &str) {}

    /// Whether it reaches MCP servers over HTTP without saying so.
    fn http(&self) -> bool {
        false
    }

    fn wishes(&self, spec: &SessionSpec) -> Vec<Wish>;

    /// Whether the models a session offers are all there are, by the names Crucible knows them.
    fn lists_models(&self) -> bool {
        true
    }

    /// The model that stands for its own choice, where it does not list one.
    fn usual(&self) -> Option<Model> {
        None
    }

    /// The setting that says how long the current model thinks.
    fn thinking(&self) -> Option<&'static str> {
        None
    }

    fn steering(&self, _hello: &Value) -> Option<Steering> {
        None
    }

    /// `_meta` for branching off after the turn it calls `at`, if this version can.
    fn fork(&self, _hello: &Value, _at: &str) -> Option<Value> {
        None
    }

    /// The request that compacts the session, if a message that says so would not.
    fn compacts(&self, _hello: &Value) -> Option<&'static str> {
        None
    }

    /// Whether a stop is lost on it before it began to work.
    fn stops_late(&self) -> bool {
        false
    }

    /// Whether prompts may overtake each other until it began to work on the first.
    fn mixes_prompts(&self) -> bool {
        false
    }

    /// Whether it goes on without a prompt, and ends that with a `usage_update`.
    fn wakes(&self) -> bool {
        false
    }

    /// Whether a call that still runs at the end of a turn goes on in the background.
    fn outlives(&self, _tool: &Tool) -> bool {
        false
    }

    /// Why the turn failed, for a reason of its own to stop.
    fn stopped(&self, _reason: &str) -> Option<&'static str> {
        None
    }

    /// The mode by which Crucible answers what the agent asks. One that reviews by itself only asks what the user
    /// has to decide.
    fn asks_in(&self, mode: Mode) -> Mode {
        mode
    }

    /// Looks at an update before it is read, and may change it.
    fn see(&mut self, _update: &mut Value) -> (Whose, Option<News>) {
        (Whose::Own, None)
    }

    /// Words a call as the protocol does, where it has names of its own.
    fn tidy(&self, update: &Value) -> Value {
        update.clone()
    }

    /// Whose the call is that a request is about.
    fn asker(&self, _call: &Value) -> Whose {
        Whose::Own
    }

    /// Whether a request for permission is a question to the user, with the options as its answers.
    fn questions(&self, _params: &Value) -> bool {
        false
    }

    /// Corrects how a call is shown.
    fn call(&self, _tool: &mut Tool, _update: &Value) {}

    /// What a request is about that belongs to no call.
    fn request(&self, _params: &Value) -> Option<(ToolClass, String)> {
        None
    }

    /// Why it cannot go on, if this line that is no message says so.
    fn refused(&self, _line: &str) -> Option<String> {
        None
    }
}
