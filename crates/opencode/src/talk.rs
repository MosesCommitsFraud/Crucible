//! What the server of OpenCode 2 is asked and tells, as provider events. Does no input or output, so recorded
//! sessions can be replayed.

mod script;
mod session;

use std::collections::{HashMap, HashSet};

use crucible_acp::checklist;
use crucible_acp::tools::text;
use crucible_agent::process::Step;
use crucible_agent::{Ended, Prompt, ProviderEvent, SessionSpec, now};
use crucible_proto::{
    Answer, Background, COMPACT, COMPACTED, Context, ItemId, ItemKind, Model, RequestId, RequestKind, Tool,
    ToolClass, ToolState, TurnId, Usage,
};
use serde_json::{Value, json};

use crate::http::{Ask, escape};
use crate::parts::{self, Field};

use script::{EXECUTE, Key, Script};

/// The most that is kept of sessions nobody knows yet.
const STRANGERS: usize = 1024;

/// What an answer is about.
#[derive(Debug)]
enum About {
    /// The session is made, found or branched off.
    Session,
    /// The latest messages of the session to branch off from. The value is the user's message after them.
    Before(Option<String>),
    /// The session cannot go on without it.
    Setting,
    /// It can go on, if worse.
    Extra,
    Commands,
    Skills,
    Models,
    /// Which of these models the server takes by itself.
    Default(Vec<Model>),
    Servers,
    Prompt,
    /// Runs until the turn it starts is over.
    Command,
    Interrupt,
    /// A form took this answer, or not.
    Form {
        path: String,
    },
    /// What this command of a script said.
    Said(String),
    Nothing,
}

/// The turn the user waits for.
struct Turn {
    /// The name its message goes by. A command has none.
    message: Option<String>,
    /// The agent has the message.
    taken: bool,
}

struct Asked {
    id: RequestId,
    session: String,
    /// Where the answer goes.
    path: String,
    /// The questions, unless it is about a permission.
    fields: Option<Vec<Field>>,
    /// The call it is about.
    call: Option<String>,
    /// What it wants to do, with what, and how that is shown.
    action: String,
    resources: Vec<String>,
    title: String,
    /// It was told again with a better title.
    again: bool,
}

pub struct Talk {
    spec: SessionSpec,
    next: u64,
    asked: HashMap<u64, About>,
    native: Option<String>,
    /// What has to be answered before the first message.
    settings: HashSet<u64>,
    ready: bool,
    early: Vec<Prompt>,
    turn: Option<Turn>,
    /// The turn the agent began by itself.
    own: Option<TurnId>,
    /// The agent is at work.
    running: bool,
    interrupted: bool,
    writing: HashMap<String, (ItemId, String)>,
    /// By session and call.
    calls: HashMap<Key, (ItemId, Tool)>,
    scripts: HashMap<Key, Script>,
    /// Scripts that go on without the turn.
    jobs: HashMap<String, Tool>,
    /// What came of them, by the message that tells the agent.
    results: HashMap<String, Tool>,
    /// The sessions of subagents, by the call that began them.
    children: HashMap<String, String>,
    /// Those that are at work.
    at_work: HashSet<String>,
    /// Those that went on in the background once. They do so again when something wakes them.
    apart: HashMap<String, Background>,
    /// What came from sessions nobody knows yet.
    strangers: Vec<Value>,
    /// The sessions whose commands got their own environment.
    surrounded: HashSet<String>,
    plan: Option<ItemId>,
    trouble: Option<ItemId>,
    requests: HashMap<String, Asked>,
    /// Those that were told again may still be on the way while the user answers, so they are closed once more.
    answered: HashMap<String, RequestId>,
    declined: HashSet<String>,
    background: Vec<Background>,
    usage: Usage,
    context: Option<Context>,
    /// How much each model can hold.
    windows: HashMap<String, u64>,
    model: String,
    /// The last message of the agent.
    said: Option<String>,
    commands: Vec<crucible_proto::Skill>,
    /// With the id each goes by.
    skills: Vec<(String, crucible_proto::Skill)>,
}

impl Talk {
    pub fn new(spec: SessionSpec) -> Self {
        Self {
            spec,
            next: 0,
            asked: HashMap::new(),
            native: None,
            settings: HashSet::new(),
            ready: false,
            early: Vec::new(),
            turn: None,
            own: None,
            running: false,
            interrupted: false,
            writing: HashMap::new(),
            calls: HashMap::new(),
            scripts: HashMap::new(),
            jobs: HashMap::new(),
            results: HashMap::new(),
            children: HashMap::new(),
            at_work: HashSet::new(),
            apart: HashMap::new(),
            strangers: Vec::new(),
            surrounded: HashSet::new(),
            plan: None,
            trouble: None,
            requests: HashMap::new(),
            answered: HashMap::new(),
            declined: HashSet::new(),
            background: Vec::new(),
            usage: Usage::default(),
            context: None,
            windows: HashMap::new(),
            model: String::new(),
            said: None,
            commands: Vec::new(),
            skills: Vec::new(),
        }
    }

    fn ask(
        &mut self,
        about: About,
        method: &'static str,
        path: impl Into<String>,
        body: Option<Value>,
    ) -> Ask {
        self.next += 1;
        let apart = matches!(about, About::Command);
        self.asked.insert(self.next, about);
        Ask { id: self.next, method, path: path.into(), body, apart }
    }

    /// The path of something in this session.
    fn here(&self, rest: &str) -> String {
        format!("/api/session/{}{rest}", self.native.as_deref().unwrap_or_default())
    }

    /// Whether something goes on without a turn. It would end with the process.
    pub fn busy(&self) -> bool {
        self.own.is_some() || !self.background.is_empty()
    }

    pub fn send(&mut self, message: Prompt) -> Vec<Ask> {
        self.interrupted = false;
        self.turn = Some(Turn { message: None, taken: false });
        if !self.ready {
            self.early.push(message);
            return Vec::new();
        }
        vec![self.prompt(&message)]
    }

    fn prompt(&mut self, message: &Prompt) -> Ask {
        if message.text.trim() == COMPACT && message.images.is_empty() {
            return self.ask(About::Prompt, "POST", self.here("/compact"), Some(json!({})));
        }
        let (name, rest) = command(&message.text).unwrap_or_default();
        if self.commands.iter().any(|it| it.name == name) {
            let mut body = self.words(rest, &message.images);
            body["name"] = name.into();
            return self.ask(About::Command, "POST", self.here("/command"), Some(body));
        }
        let skill = self.skills.iter().find(|(_, it)| it.name == name).map(|(id, _)| id.clone());
        let mut body = self.words(if skill.is_some() { rest } else { &message.text }, &message.images);
        if let Some(skill) = skill {
            body["skills"] = json!([{ "id": skill }]);
        }
        let id = format!("msg_crucible_{}", uuid::Uuid::now_v7().simple());
        body["id"] = id.as_str().into();
        body["delivery"] = "queue".into();
        if let Some(turn) = &mut self.turn {
            turn.message = Some(id);
        }
        self.ask(About::Prompt, "POST", self.here("/prompt"), Some(body))
    }

    fn words(&self, text: &str, images: &[crucible_agent::prompt::Image]) -> Value {
        let mut body = json!({ "text": text });
        if !images.is_empty() {
            let files = images.iter().map(|it| json!({ "uri": address(&it.path) }));
            body["files"] = files.collect();
        }
        body
    }

    pub fn steer(&mut self, message: Prompt) -> Vec<Ask> {
        if !self.ready {
            self.early.push(message);
            return Vec::new();
        }
        let mut body = self.words(&message.text, &message.images);
        body["delivery"] = "steer".into();
        vec![self.ask(About::Nothing, "POST", self.here("/prompt"), Some(body))]
    }

    pub fn answer(&mut self, native: &str, answer: &Answer) -> Vec<Ask> {
        let Some(asked) = self.requests.remove(native) else { return Vec::new() };
        if asked.again {
            self.answered.insert(native.into(), asked.id);
        }
        let Some(fields) = asked.fields else {
            let path = asked.path + "/reply";
            let Answer::Deny { reason } = answer else {
                return vec![self.ask(About::Nothing, "POST", path, Some(json!({ "decision": "once" })))];
            };
            if let Some(call) = asked.call {
                if let Some(script) = self.scripts.get_mut(&(asked.session.clone(), call.clone())) {
                    script.refused.push(asked.action);
                }
                self.declined.insert(call);
            }
            let reason = match reason.trim() {
                "" => "The user declined this. Do not try it again; go on without it or ask how to proceed.",
                reason => reason,
            };
            // The call only fails, so the reason has to come on its own. Without one here, the whole turn
            // would stop.
            let word = json!({ "text": reason, "delivery": "steer" });
            let decision = json!({ "decision": "reject", "message": reason });
            let session = format!("/api/session/{}/synthetic", asked.session);
            return vec![
                self.ask(About::Extra, "POST", session, Some(word)),
                self.ask(About::Nothing, "POST", path, Some(decision)),
            ];
        };
        if let Answer::Choices { choices } = answer {
            let about = About::Form { path: asked.path.clone() };
            let reply = parts::reply(&fields, choices);
            return vec![self.ask(about, "POST", asked.path + "/reply", Some(reply))];
        }
        let reason = match answer {
            Answer::Deny { reason } if !reason.trim().is_empty() => reason.trim(),
            _ => "The user gave no answer. Continue without it.",
        };
        vec![self.withdraw(&asked.path, reason)]
    }

    /// Tells a form that it gets no answer, and why.
    fn withdraw(&mut self, form: &str, reason: &str) -> Ask {
        self.ask(About::Nothing, "DELETE", format!("{form}?message={}", escape(reason, "")), None)
    }

    pub fn interrupt(&mut self) -> Vec<Ask> {
        self.interrupted = true;
        if !self.ready {
            return Vec::new();
        }
        vec![self.ask(About::Interrupt, "POST", self.here("/interrupt"), None)]
    }

    pub fn stop_background(&mut self, id: &str) -> Vec<Ask> {
        if self.children.contains_key(id) {
            return vec![self.ask(About::Nothing, "POST", format!("/api/session/{id}/interrupt"), None)];
        }
        if self.jobs.contains_key(id) {
            let path = format!("/api/experimental/job/{}/cancel", escape(id, ""));
            return vec![self.ask(About::Nothing, "POST", path, None)];
        }
        vec![self.ask(About::Nothing, "DELETE", format!("/api/shell/{}", escape(id, "")), None)]
    }

    pub fn event(&mut self, event: &Value) -> Step<Ask> {
        let mut step = Step::default();
        let (kind, data) = (text(&event["type"]), &event["data"]);
        // A subagent works in a session of its own, which has nothing of what was set for this one. It is heard of
        // as soon as it exists, before its model can ask for a command.
        if let Some(session) = data["sessionID"].as_str()
            && self.native.as_deref().is_some_and(|it| it != session)
            && !self.surrounded.contains(session)
        {
            step.replies.push(self.surround(session));
        }
        match kind {
            "mcp.status.changed" => step.replies.push(self.ask(About::Servers, "GET", "/api/mcp", None)),
            "command.updated" => step.replies.push(self.ask(About::Commands, "GET", "/api/command", None)),
            "skill.updated" => step.replies.push(self.ask(About::Skills, "GET", "/api/skill", None)),
            "model.updated" => step.replies.push(self.ask(About::Models, "GET", "/api/model", None)),
            "shell.created" => self.command_begins(&data["info"]),
            "shell.exited" => {
                self.command_ends(data, &mut step);
                self.over(text(&data["id"]), &mut step);
            }
            "shell.deleted" => self.over(text(&data["id"]), &mut step),
            "session.created" => self.session_begins(data, &mut step),
            "experimental.job.updated" => self.job_changes(&data["info"], &mut step),
            "permission.asked" => self.permission(data, &mut step),
            "permission.replied" => self.settled(text(&data["requestID"]), &mut step),
            "form.created" => self.form(&data["form"], &mut step),
            "form.replied" | "form.cancelled" => self.settled(text(&data["id"]), &mut step),
            _ => match data["sessionID"].as_str() {
                Some(session) if self.native.as_deref() == Some(session) => self.ours(kind, data, &mut step),
                Some(session) if self.children.contains_key(session) => {
                    self.childs(kind, session, data, &mut step);
                }
                // It may turn out to be a subagent's.
                Some(_) if self.strangers.len() < STRANGERS && lasting(kind) => {
                    self.strangers.push(event.clone());
                }
                _ => {}
            },
        }
        step
    }

    fn ours(&mut self, kind: &str, data: &Value, step: &mut Step<Ask>) {
        match kind {
            "session.inbox.enqueued" => self.job_ends(data, step),
            "session.inbox.delivered" => self.delivered(text(&data["inboxID"]), step),
            "session.execution.started" => self.running = true,
            "session.execution.succeeded" => self.ended(Ended::Finished, step),
            "session.execution.interrupted" => self.ended(Ended::Stopped, step),
            "session.execution.failed" => {
                let said = text(&data["error"]["message"]);
                let said = if said.is_empty() { "OpenCode stopped for an unknown reason" } else { said };
                self.ended(Ended::Failed(said.into()), step);
            }
            "session.step.started" => {
                self.work(step);
                self.said = data["assistantMessageID"].as_str().map(str::to_owned);
                let model = &data["model"];
                self.model = format!("{}/{}", text(&model["providerID"]), text(&model["id"]));
                if !self.windows.contains_key(&self.model) {
                    step.replies.push(self.ask(About::Models, "GET", "/api/model", None));
                }
            }
            "session.step.ended" | "session.step.failed" => {
                let used = self.spend(data);
                if used > 0 {
                    let size = self.windows.get(&self.model).copied();
                    let context = Context { used, size, compacts: None };
                    self.context = Some(context);
                    step.events.push(ProviderEvent::Context(context));
                }
            }
            "session.usage.recorded" => {
                self.spend(data);
            }
            "session.text.delta" | "session.reasoning.delta" => {
                self.write(kind, data, text(&data["delta"]), step);
            }
            "session.text.ended" | "session.reasoning.ended" => self.written(kind, data, step),
            "session.compaction.started" => self.work(step),
            "session.compaction.ended" => {
                self.work(step);
                let kind = ItemKind::Notice { text: COMPACTED.into() };
                step.events.push(ProviderEvent::Item { id: ItemId::new(), kind });
            }
            "session.retry.scheduled" => {
                self.work(step);
                let id = *self.trouble.get_or_insert_with(ItemId::new);
                let said = text(&data["error"]["message"]);
                let text = format!("Trying again, attempt {}: {said}", data["attempt"]);
                step.events.push(ProviderEvent::Item { id, kind: ItemKind::Notice { text } });
            }
            _ if kind.starts_with("session.tool.") => self.tool(kind, data, None, step),
            _ => {}
        }
    }

    /// What a subagent does and says, which is shown below the call that began it.
    fn childs(&mut self, kind: &str, session: &str, data: &Value, step: &mut Step<Ask>) {
        match kind {
            "session.execution.started" => {
                self.at_work.insert(session.into());
                if let Some(it) = self.apart.get(session).cloned() {
                    self.goes_on(it, step);
                }
            }
            "session.execution.succeeded" | "session.execution.interrupted" | "session.execution.failed" => {
                self.at_work.remove(session);
                self.over(session, step);
            }
            "session.step.ended" | "session.step.failed" | "session.usage.recorded" => {
                self.spend(data);
            }
            "session.text.ended" => {
                let said = text(&data["text"]).to_owned();
                if let Some(parent) = self.children.get(session).filter(|_| !said.trim().is_empty()) {
                    let kind = ItemKind::Said { text: said, parent: parent.clone() };
                    step.events.push(ProviderEvent::Item { id: ItemId::new(), kind });
                }
            }
            _ if kind.starts_with("session.tool.") => {
                let parent = self.children.get(session).cloned();
                self.tool(kind, data, parent, step);
            }
            _ => {}
        }
    }

    /// The user's message has arrived.
    fn delivered(&mut self, message: &str, step: &mut Step<Ask>) {
        if let Some(tool) = self.results.remove(message) {
            self.work(step);
            step.events.push(ProviderEvent::Item { id: ItemId::new(), kind: ItemKind::Tool(tool) });
            return;
        }
        let ours = |it: &Turn| !it.taken && it.message.as_deref() == Some(message);
        if !self.turn.as_ref().is_some_and(ours) {
            return;
        }
        if let Some(turn) = self.own.take() {
            self.close(step);
            let usage = Some(self.usage());
            step.events.push(ProviderEvent::OwnTurnEnded { turn, how: Ended::Finished, usage });
        }
        self.take(step);
    }

    fn take(&mut self, step: &mut Step<Ask>) {
        if let Some(turn) = self.turn.as_mut().filter(|it| !it.taken) {
            turn.taken = true;
            step.events.push(ProviderEvent::Working);
        }
    }

    /// Whatever comes next belongs to a turn: the user's if it is about their message, else one of its own.
    fn work(&mut self, step: &mut Step<Ask>) {
        match &self.turn {
            Some(turn) if turn.taken => {}
            _ if self.own.is_some() => {}
            Some(turn) if turn.message.is_none() => self.take(step),
            _ => {
                let turn = TurnId::new();
                self.own = Some(turn);
                step.events.push(ProviderEvent::OwnTurn { turn });
            }
        }
    }

    fn ended(&mut self, how: Ended, step: &mut Step<Ask>) {
        self.running = false;
        let waits = self.turn.as_ref().is_some_and(|it| !it.taken && it.message.is_some());
        let stopped = how == Ended::Stopped;
        if let Some(turn) = self.own.take() {
            self.close(step);
            let usage = Some(self.usage());
            step.events.push(ProviderEvent::OwnTurnEnded { turn, how, usage });
        } else if !waits || !(stopped || how == Ended::Finished) {
            // Otherwise the message is still to come.
            self.finish(how, step);
        }
        if waits && stopped {
            self.never_mind(step);
        }
    }

    /// Takes back the message that the agent has not seen yet, and ends its turn.
    fn never_mind(&mut self, step: &mut Step<Ask>) {
        if let Some(message) = self.turn.as_ref().and_then(|it| it.message.clone()) {
            let path = self.here(&format!("/inbox/{message}"));
            step.replies.push(self.ask(About::Nothing, "DELETE", path, None));
        }
        self.finish(Ended::Stopped, step);
    }

    /// Ends the user's turn.
    fn finish(&mut self, how: Ended, step: &mut Step<Ask>) {
        self.close(step);
        if self.turn.take().is_some() {
            let usage = Some(self.usage());
            step.events.push(ProviderEvent::TurnEnded { how, usage });
        }
    }

    /// Ends what is open in a turn.
    fn close(&mut self, step: &mut Step<Ask>) {
        for (key, (id, text)) in self.writing.drain() {
            if key.starts_with("reasoning") {
                step.events.push(ProviderEvent::Item { id, kind: ItemKind::Thinking { text, done: true } });
            }
        }
        let session = self.native.as_deref().unwrap_or_default();
        self.calls.retain(|(it, _), _| it != session);
        self.scripts.retain(|(it, _), _| it != session);
        self.plan = None;
        self.trouble = None;
        self.declined.retain(|it| self.calls.keys().any(|(_, call)| call == it));
        step.events.extend(self.said.take().map(|at| ProviderEvent::Reached { at }));
    }

    /// Counts what a step used and returns how much the model had in view.
    fn spend(&mut self, data: &Value) -> u64 {
        let tokens = &data["tokens"];
        let count = |it: &Value| it.as_f64().unwrap_or(0.0) as u64;
        let thinking = count(&tokens["reasoning"]);
        let (input, output) = (count(&tokens["input"]), count(&tokens["output"]) + thinking);
        let (read, write) = (count(&tokens["cache"]["read"]), count(&tokens["cache"]["write"]));
        self.usage.input += input;
        self.usage.output += output;
        self.usage.thinking += thinking;
        self.usage.cache_read += read;
        self.usage.cache_write += write;
        if let Some(cost) = data["cost"].as_f64().filter(|it| *it > 0.0) {
            *self.usage.cost.get_or_insert(0.0) += cost;
        }
        input + output + read + write
    }

    fn usage(&mut self) -> Usage {
        Usage { context: self.context, ..std::mem::take(&mut self.usage) }
    }

    fn write(&mut self, kind: &str, data: &Value, more: &str, step: &mut Step<Ask>) {
        if more.is_empty() {
            return;
        }
        self.work(step);
        if let Some((id, text)) = self.writing.get_mut(&part(kind, data)) {
            text.push_str(more);
            step.events.push(ProviderEvent::Append { id: *id, text: more.into() });
            return;
        }
        let (id, text) = (ItemId::new(), more.to_owned());
        self.writing.insert(part(kind, data), (id, text.clone()));
        let kind = if kind.starts_with("session.reasoning") {
            ItemKind::Thinking { text, done: false }
        } else {
            ItemKind::Text { text }
        };
        step.events.push(ProviderEvent::Item { id, kind });
    }

    /// The whole text counts, whatever came of it before.
    fn written(&mut self, kind: &str, data: &Value, step: &mut Step<Ask>) {
        let whole = text(&data["text"]).to_owned();
        let begun = self.writing.remove(&part(kind, data));
        if whole.is_empty() && begun.is_none() {
            return;
        }
        self.work(step);
        let same = begun.as_ref().is_some_and(|(_, text)| *text == whole);
        let id = begun.map_or_else(ItemId::new, |(id, _)| id);
        if kind.starts_with("session.reasoning") {
            let kind = ItemKind::Thinking { text: whole, done: true };
            step.events.push(ProviderEvent::Item { id, kind });
        } else if !same {
            step.events.push(ProviderEvent::Item { id, kind: ItemKind::Text { text: whole } });
        }
    }

    fn tool(&mut self, kind: &str, data: &Value, parent: Option<String>, step: &mut Step<Ask>) {
        let (session, call) = (text(&data["sessionID"]), text(&data["id"]));
        let key = (session.to_owned(), call.to_owned());
        if parent.is_none() {
            self.work(step);
        }
        if kind == "session.tool.input.started" {
            let name = text(&data["name"]);
            // Its form says the same.
            if name == "question" {
                return;
            }
            if name == EXECUTE {
                self.scripts.insert(key.clone(), Script::new(parent.clone()));
            }
            let tool = Tool {
                call: call.into(),
                name: name.into(),
                class: parts::class(name),
                title: String::new(),
                input: Value::Null,
                output: String::new(),
                diff: None,
                state: ToolState::Running,
                parent,
                images: Vec::new(),
            };
            let id = ItemId::new();
            step.events.push(ProviderEvent::Item { id, kind: ItemKind::Tool(tool.clone()) });
            self.calls.insert(key, (id, tool));
            return;
        }
        let Some((id, tool)) = self.calls.get_mut(&key) else { return };
        let before = tool.clone();
        let metadata = &data["metadata"];
        parts::details(tool, metadata, &self.spec.workdir);
        match kind {
            "session.tool.called" => {
                parts::call(tool, &data["input"], &self.spec.workdir);
                if tool.name == EXECUTE {
                    tool.title = script::title(text(&data["input"]["code"]));
                }
            }
            "session.tool.success" => {
                let declined = self.declined.remove(call);
                tool.state = match metadata["error"] == true && tool.name == EXECUTE {
                    // Only this says that a script failed.
                    true if declined => ToolState::Cancelled,
                    true => ToolState::Failed,
                    false => ToolState::Done,
                };
                // It only says that the edit worked.
                if tool.diff.is_none() {
                    tool.output = parts::output(&data["content"]);
                }
            }
            "session.tool.failed" => {
                let stopped = data["error"]["type"] == "aborted" || self.declined.remove(call);
                tool.state = if stopped { ToolState::Cancelled } else { ToolState::Failed };
                tool.output = crucible_agent::clip(text(&data["error"]["message"]));
            }
            _ => {}
        }
        let (id, mut tool) = (*id, tool.clone());
        let over = matches!(kind, "session.tool.success" | "session.tool.failed");
        if over {
            self.calls.remove(&key);
        }
        if self.scripts.contains_key(&key) {
            if kind == "session.tool.durable" {
                self.script_runs(&key, text(&data["data"]["runID"]));
            }
            self.script(&key, metadata, step);
            if over {
                self.script_ends(&key, &mut tool, metadata["jobID"].as_str(), step);
            }
        }
        if tool != before {
            step.events.push(ProviderEvent::Item { id, kind: ItemKind::Tool(tool.clone()) });
        }
        self.follow(&tool, metadata, kind == "session.tool.success", step);
    }

    /// Shows the list of things to do, and knows the subagent or the command that a call began.
    fn follow(&mut self, tool: &Tool, metadata: &Value, done: bool, step: &mut Step<Ask>) {
        let call = &*tool.call;
        if tool.class == ToolClass::Todo && metadata["todos"].is_array() {
            let id = *self.plan.get_or_insert_with(ItemId::new);
            step.events.push(ProviderEvent::Item { id, kind: checklist(&metadata["todos"]) });
        }
        if let Some(child) = metadata["sessionID"].as_str().filter(|_| tool.class == ToolClass::Task) {
            if done && metadata["status"] == "running" {
                self.helper_goes_on(child, call, &tool.title, step);
            }
            self.adopt(child, call, step);
        }
        if let Some(shell) = metadata["shellID"].as_str().filter(|_| done) {
            let over =
                ["exit", "signal"].iter().any(|it| !metadata[*it].is_null()) || metadata["timeout"] == true;
            if !over {
                self.goes_on(task(shell, call, &tool.title, ToolClass::Command), step);
            }
        }
    }

    /// From now on this session is known as the subagent of `call`.
    fn adopt(&mut self, child: &str, call: &str, step: &mut Step<Ask>) {
        self.children.insert(child.into(), call.into());
        // Another call may wait for it now.
        if self.apart.get(child).is_some_and(|it| it.call.as_deref() != Some(call)) {
            self.apart.remove(child);
        }
        let (known, strangers) =
            std::mem::take(&mut self.strangers).into_iter().partition(|it| it["data"]["sessionID"] == child);
        self.strangers = strangers;
        let known: Vec<Value> = known;
        for event in known {
            self.childs(text(&event["type"]), child, &event["data"], step);
        }
    }

    fn helper_goes_on(&mut self, child: &str, call: &str, title: &str, step: &mut Step<Ask>) {
        let it = task(child, call, title, ToolClass::Task);
        self.apart.insert(child.into(), it.clone());
        self.goes_on(it, step);
    }

    fn goes_on(&mut self, it: Background, step: &mut Step<Ask>) {
        if self.background.iter().any(|known| known.id == it.id) {
            return;
        }
        self.background.push(Background { since: now(), ..it });
        step.events.push(ProviderEvent::Background(self.background.clone()));
    }

    /// Something in the background has ended.
    fn over(&mut self, id: &str, step: &mut Step<Ask>) {
        let before = self.background.len();
        self.background.retain(|it| it.id != id);
        if self.background.len() != before {
            step.events.push(ProviderEvent::Background(self.background.clone()));
        }
    }

    fn permission(&mut self, data: &Value, step: &mut Step<Ask>) {
        let (native, session) = (text(&data["id"]).to_owned(), text(&data["sessionID"]));
        let call = text(&data["source"]["id"]);
        let action = text(&data["action"]);
        let resources = data["resources"].as_array().into_iter().flatten().filter_map(Value::as_str);
        let resources: Vec<String> = resources.map(str::to_owned).collect();
        let key = (session.to_owned(), call.to_owned());
        let known = self.calls.get(&key).map(|(_, tool)| tool);
        // A call may need more than one permission, and only the resources tell them apart.
        let same = known.filter(|it| it.name == action || parts::class(action) == it.class);
        let title = same.map(|it| it.title.clone()).filter(|it| !it.is_empty());
        let class = same.map_or_else(|| parts::class(action), |it| it.class);
        // A script goes on without the turn, but what it asks still names its call.
        let by_script = known.map_or(!call.is_empty(), |it| it.name == EXECUTE && action != EXECUTE);
        let (title, input) = if by_script {
            self.asked_by_script(&key, action, &resources, &data["metadata"]["input"])
        } else {
            let input = known.map(|it| it.input.clone()).unwrap_or_default();
            (title.unwrap_or_else(|| resources.join(", ")), input)
        };
        let kind = permission(action, class, title.clone(), input);
        let asked = Asked {
            id: RequestId::new(),
            session: session.into(),
            path: format!("/api/session/{session}/permission/{native}"),
            fields: None,
            call: (!call.is_empty()).then(|| call.to_owned()),
            action: action.into(),
            resources,
            title,
            again: false,
        };
        self.open(native, asked, kind, step);
    }

    fn form(&mut self, form: &Value, step: &mut Step<Ask>) {
        let native = text(&form["id"]).to_owned();
        let session = text(&form["sessionID"]);
        let path = format!("/api/session/{session}/form/{native}");
        let Some((questions, fields)) = parts::questions(form) else {
            step.replies
                .push(self.withdraw(&path, "Crucible cannot show this form. Ask in the chat instead."));
            return;
        };
        let asked = Asked {
            id: RequestId::new(),
            session: session.into(),
            path,
            fields: Some(fields),
            call: None,
            action: String::new(),
            resources: Vec::new(),
            title: String::new(),
            again: false,
        };
        self.open(native, asked, RequestKind::Question { questions }, step);
    }

    fn open(&mut self, native: String, asked: Asked, kind: RequestKind, step: &mut Step<Ask>) {
        self.work(step);
        step.events.push(ProviderEvent::RequestOpened { id: asked.id, native: native.clone(), kind });
        self.requests.insert(native, asked);
    }

    /// The request needs no answer any more.
    fn settled(&mut self, native: &str, step: &mut Step<Ask>) {
        let open = self.requests.remove(native).map(|it| it.id);
        let id = open.or_else(|| self.answered.remove(native));
        step.events.extend(id.map(|id| ProviderEvent::RequestClosed { id }));
    }
}

fn task(id: &str, call: &str, title: &str, class: ToolClass) -> Background {
    Background { id: id.into(), call: Some(call.into()), file: None, title: title.into(), class, since: 0 }
}

fn permission(tool: &str, class: ToolClass, title: String, input: Value) -> RequestKind {
    // What it calls always outlives the session, so nothing lasts.
    RequestKind::Permission { tool: tool.into(), class, title, input, lasting: false, always: None }
}

/// Whether an event about a subagent matters, even when it is only known later.
fn lasting(kind: &str) -> bool {
    ["session.tool.", "session.step.", "session.execution.", "session.usage.recorded"]
        .iter()
        .any(|it| kind.starts_with(it))
}

/// The name a part of a message goes by.
fn part(kind: &str, data: &Value) -> String {
    let kind = if kind.starts_with("session.reasoning") { "reasoning" } else { "text" };
    format!("{kind} {} {}", text(&data["assistantMessageID"]), data["ordinal"])
}

/// The command a message begins with, and what follows.
fn command(message: &str) -> Option<(&str, &str)> {
    let line = message.trim().strip_prefix('/')?;
    let (name, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    Some((name, rest.trim()))
}

/// A file as an address.
pub fn address(path: &str) -> String {
    let path = path.replace('\\', "/");
    let start = if path.starts_with('/') { "" } else { "/" };
    format!("file://{start}{}", escape(&path, "/:"))
}

#[cfg(test)]
mod tests;
