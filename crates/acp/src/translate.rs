//! Messages of the Agent Client Protocol as provider events. Does no input or output, so recorded sessions
//! can be replayed.

use std::collections::{HashMap, HashSet};

use crucible_agent::process::{Dialect, Step};
use crucible_agent::{Ended, Prompt, ProviderEvent, SessionSpec};
use crucible_proto::{
    Answer, COMPACT, Context, ItemId, ItemKind, Mode, Model, RequestId, RequestKind, Skill, Tool, ToolClass,
    ToolState, Usage,
};
use serde_json::{Value, json};

use crate::tools::{self, text};

const INITIALIZE: u64 = 0;
const SESSION: u64 = 1;

/// A part of the answer that is still being written.
struct Writing {
    id: ItemId,
    /// The thought so far, or nothing if it is the answer itself.
    thought: Option<String>,
}

struct Ask {
    /// The JSON its answer has to name.
    request: Value,
    options: Value,
}

/// What there is to know about an agent before it says anything.
#[derive(Clone, Copy, Debug)]
pub struct Agent {
    /// For messages.
    pub name: &'static str,
    /// The mode in which it can only look, by its own name for it.
    pub read_only: &'static str,
}

pub struct Translator {
    agent: Agent,
    spec: SessionSpec,
    next: u64,
    native: Option<String>,
    /// Settings the agent has not confirmed yet. Messages wait for them.
    settings: HashSet<u64>,
    ready: bool,
    early: Vec<Prompt>,
    /// It takes no images.
    blind: bool,
    /// The prompt that is being answered.
    prompt: Option<u64>,
    /// Whether the user waits for the end of a turn.
    open: bool,
    working: bool,
    interrupted: bool,
    writing: Option<Writing>,
    calls: HashMap<String, (ItemId, Tool)>,
    plan: Option<ItemId>,
    asks: HashMap<String, Ask>,
    /// What the session has cost, now and before this turn.
    cost: (f64, f64),
    context: Option<Context>,
}

fn line(message: &Value) -> String {
    let mut message = message.clone();
    message["jsonrpc"] = "2.0".into();
    format!("{message}\n")
}

impl Translator {
    pub fn new(agent: Agent, spec: SessionSpec) -> Self {
        Self {
            agent,
            spec,
            next: SESSION,
            native: None,
            settings: HashSet::new(),
            ready: false,
            early: Vec::new(),
            blind: false,
            prompt: None,
            open: false,
            working: false,
            interrupted: false,
            writing: None,
            calls: HashMap::new(),
            plan: None,
            asks: HashMap::new(),
            cost: (0.0, 0.0),
            context: None,
        }
    }

    fn request(&mut self, method: &str, params: &Value) -> (u64, String) {
        self.next += 1;
        (self.next, line(&json!({ "id": self.next, "method": method, "params": params })))
    }

    fn prompt(&mut self, message: &Prompt) -> String {
        let words = (!message.text.is_empty()).then(|| json!({ "type": "text", "text": message.text }));
        let images = message.images.iter();
        let images = images.map(|it| json!({ "type": "image", "mimeType": it.media, "data": it.data }));
        let content: Value = words.into_iter().chain(images).collect();
        let params = json!({ "sessionId": self.native, "prompt": content });
        let (id, line) = self.request("session/prompt", &params);
        self.prompt = Some(id);
        line
    }

    /// Opens or continues the session, in the way this version offers.
    fn session(&self, abilities: &Value) -> Result<String, String> {
        let http = abilities["mcpCapabilities"]["http"] == true;
        let mut params = json!({ "cwd": self.spec.workdir, "mcpServers": servers(&self.spec, http) });
        let method = match &self.spec.native {
            None => "session/new",
            Some(native) => {
                params["sessionId"] = native.as_str().into();
                if !abilities["sessionCapabilities"]["resume"].is_null() {
                    "session/resume"
                } else if abilities["loadSession"] == true {
                    // Repeats the conversation first, which nobody needs.
                    "session/load"
                } else {
                    return Err(format!("This version of {} cannot continue a session", self.agent.name));
                }
            }
        };
        Ok(line(&json!({ "id": SESSION, "method": method, "params": params })))
    }

    fn response(&mut self, id: u64, message: &Value, step: &mut Step) {
        let error = message.get("error").map(|it| failure(it, self.agent.name));
        let result = &message["result"];
        match id {
            INITIALIZE => {
                let abilities = &result["agentCapabilities"];
                self.blind = abilities["promptCapabilities"]["image"] != true;
                match error.map_or_else(|| self.session(abilities), Err) {
                    Ok(line) => step.replies.push(line),
                    Err(error) => step.fatal = Some(error),
                }
            }
            SESSION => {
                if error.is_some() {
                    step.fatal = error;
                    return;
                }
                self.native = result["sessionId"].as_str().map(str::to_owned).or(self.spec.native.take());
                step.models = models(result);
                for model in step.models.iter_mut().flatten() {
                    model.blind = self.blind;
                }
                self.configure(result, step);
                self.begin(step);
            }
            _ if self.settings.remove(&id) => {
                step.fatal = error;
                self.begin(step);
            }
            _ if self.prompt == Some(id) => {
                self.prompt = None;
                let how = match (error, text(&result["stopReason"])) {
                    (_, "cancelled") => Ended::Stopped,
                    (Some(_), _) if self.interrupted => Ended::Stopped,
                    (Some(error), _) => Ended::Failed(error),
                    (None, "max_tokens") => Ended::Failed("The answer reached the model's limit".into()),
                    (None, "max_turn_requests") => Ended::Failed("The turn took too many steps".into()),
                    (None, "refusal") => Ended::Failed("The model refused to go on".into()),
                    (None, _) => Ended::Finished,
                };
                self.finish(how, &result["usage"], step);
            }
            _ => {}
        }
    }

    fn configure(&mut self, session: &Value, step: &mut Step) {
        let agent = (self.spec.mode == Mode::ReadOnly).then(|| self.agent.read_only.to_owned());
        let wanted = [
            ("model", self.spec.model.clone()),
            ("mode", agent),
            ("thought_level", self.spec.effort.clone()),
        ];
        for (category, wanted) in wanted {
            let Some(wanted) = wanted else { continue };
            let option = options(session).find(|it| it["category"] == category);
            match option {
                Some(option) if option["currentValue"] == wanted => {}
                Some(option) => {
                    let params =
                        json!({ "sessionId": self.native, "configId": option["id"], "value": wanted });
                    let (id, line) = self.request("session/set_config_option", &params);
                    self.settings.insert(id);
                    step.replies.push(line);
                }
                // Going on would give it more rights than the user chose.
                None if category == "mode" => {
                    let name = self.agent.name;
                    step.fatal = Some(format!("This version of {name} cannot be kept from changing things"));
                }
                None => {}
            }
        }
    }

    /// Goes to work once all settings are confirmed.
    fn begin(&mut self, step: &mut Step) {
        let Some(native) = self.native.clone().filter(|_| self.settings.is_empty() && step.fatal.is_none())
        else {
            return;
        };
        if std::mem::replace(&mut self.ready, true) {
            return;
        }
        step.events.push(ProviderEvent::Session { native });
        let early = std::mem::take(&mut self.early);
        if self.interrupted && self.open {
            self.finish(Ended::Stopped, &Value::Null, step);
        } else if !early.is_empty() {
            step.replies.push(self.prompt(&Prompt::join(early)));
        }
    }

    fn finish(&mut self, how: Ended, usage: &Value, step: &mut Step) {
        self.close(step);
        self.open = false;
        self.working = false;
        self.calls.clear();
        self.plan = None;
        self.asks.clear();
        let used = |key: &str| usage[key].as_u64().unwrap_or(0);
        let cost = (self.cost.0 - self.cost.1).max(0.0);
        self.cost.1 = self.cost.0;
        let usage = Usage {
            input: used("inputTokens"),
            output: used("outputTokens") + used("thoughtTokens"),
            cache_read: used("cachedReadTokens"),
            cache_write: used("cachedWriteTokens"),
            cost: (cost > 0.0).then_some(cost),
            context: self.context,
            limits: Vec::new(),
            setup: Vec::new(),
        };
        step.events.push(ProviderEvent::TurnEnded { how, usage: Some(usage) });
    }

    /// Ends the part that is being written.
    fn close(&mut self, step: &mut Step) {
        if let Some(Writing { id, thought: Some(text) }) = self.writing.take() {
            step.events.push(ProviderEvent::Item { id, kind: ItemKind::Thinking { text, done: true } });
        }
    }

    fn write(&mut self, more: &str, thinking: bool, step: &mut Step) {
        if more.is_empty() {
            return;
        }
        if let Some(writing) = self.writing.as_mut().filter(|it| it.thought.is_some() == thinking) {
            if let Some(thought) = &mut writing.thought {
                thought.push_str(more);
            }
            step.events.push(ProviderEvent::Append { id: writing.id, text: more.into() });
            return;
        }
        self.close(step);
        let id = ItemId::new();
        let kind = if thinking {
            ItemKind::Thinking { text: more.into(), done: false }
        } else {
            ItemKind::Text { text: more.into() }
        };
        self.writing = Some(Writing { id, thought: thinking.then(|| more.to_owned()) });
        step.events.push(ProviderEvent::Item { id, kind });
    }

    fn update(&mut self, update: &Value, step: &mut Step) {
        if update["sessionUpdate"] == "usage_update" {
            if let Some(used) = update["used"].as_u64() {
                let context = Context { used, size: update["size"].as_u64().filter(|it| *it > 0) };
                self.context = Some(context);
                step.events.push(ProviderEvent::Context(context));
            }
            if let Some(cost) =
                update["cost"]["amount"].as_f64().filter(|_| update["cost"]["currency"] == "USD")
            {
                // What an earlier process spent on this session is not this turn's.
                if !self.open {
                    self.cost.1 = cost;
                }
                self.cost.0 = cost;
            }
            return;
        }
        if update["sessionUpdate"] == "available_commands_update" {
            step.events.push(ProviderEvent::Skills(skills(update)));
            return;
        }
        // Also what `session/load` repeats.
        if self.prompt.is_none() {
            return;
        }
        match text(&update["sessionUpdate"]) {
            "agent_message_chunk" => {
                self.work(step);
                self.write(text(&update["content"]["text"]), false, step);
            }
            "agent_thought_chunk" => {
                self.work(step);
                self.write(text(&update["content"]["text"]), true, step);
            }
            "tool_call" | "tool_call_update" => {
                self.work(step);
                self.call(update, step);
            }
            "plan" => {
                self.close(step);
                let id = *self.plan.get_or_insert_with(ItemId::new);
                step.events.push(ProviderEvent::Item { id, kind: checklist(&update["entries"]) });
            }
            _ => {}
        }
    }

    /// There is no word that the message arrived, so the first sign of work has to do.
    fn work(&mut self, step: &mut Step) {
        if !std::mem::replace(&mut self.working, true) {
            step.events.push(ProviderEvent::Working);
        }
    }

    fn call(&mut self, update: &Value, step: &mut Step) {
        // The plan says the same.
        if update["rawInput"]["todos"].is_array() {
            if let Some((id, mut tool)) = self.calls.remove(text(&update["toolCallId"])) {
                tool.class = ToolClass::Todo;
                tool.state = ToolState::Done;
                step.events.push(ProviderEvent::Item { id, kind: ItemKind::Tool(tool) });
            }
            return;
        }
        // What follows belongs below the call.
        self.close(step);
        let call = text(&update["toolCallId"]);
        let (id, tool) = self.calls.entry(call.into()).or_insert_with(|| {
            let tool = Tool {
                call: call.into(),
                name: String::new(),
                class: ToolClass::Other,
                title: String::new(),
                input: Value::Null,
                output: String::new(),
                diff: None,
                state: ToolState::Running,
                parent: None,
            };
            (ItemId::new(), tool)
        });
        let before = tool.clone();
        tools::update(tool, update, &self.spec.workdir);
        if *tool != before {
            step.events.push(ProviderEvent::Item { id: *id, kind: ItemKind::Tool(tool.clone()) });
        }
    }

    fn ask(&mut self, request: &Value, params: &Value, step: &mut Step) {
        self.work(step);
        self.call(&params["toolCall"], step);
        let known = self.calls.get(text(&params["toolCall"]["toolCallId"])).map(|(_, tool)| tool.clone());
        let Some(tool) = known else {
            step.replies.push(line(&json!({ "id": request, "result": outcome(&params["options"], false) })));
            return;
        };
        let id = RequestId::new();
        let native = request.to_string();
        let kind = RequestKind::Permission {
            tool: tool.name,
            class: tool.class,
            title: tool.title,
            input: tool.input,
        };
        let options = params["options"].clone();
        self.asks.insert(native.clone(), Ask { request: request.clone(), options });
        step.events.push(ProviderEvent::RequestOpened { id, native, kind });
    }
}

impl Dialect for Translator {
    fn start(&mut self) -> Vec<String> {
        let params = json!({
            "protocolVersion": 1,
            "clientCapabilities": { "fs": { "readTextFile": false, "writeTextFile": false }, "terminal": false },
            "clientInfo": { "name": "crucible", "title": "Crucible", "version": env!("CARGO_PKG_VERSION") },
        });
        vec![line(&json!({ "id": INITIALIZE, "method": "initialize", "params": params }))]
    }

    fn send(&mut self, message: Prompt) -> Vec<String> {
        self.open = true;
        self.interrupted = false;
        if !self.ready {
            self.early.push(message);
            return Vec::new();
        }
        vec![self.prompt(&message)]
    }

    /// The account says that it cannot, so nobody asks.
    fn steer(&mut self, _: Prompt) -> Vec<String> {
        Vec::new()
    }

    fn answer(&mut self, native: &str, answer: &Answer) -> Vec<String> {
        let Some(ask) = self.asks.remove(native) else { return Vec::new() };
        // There is no place for a reason in the answer.
        let result = outcome(&ask.options, *answer == Answer::Allow);
        vec![line(&json!({ "id": ask.request, "result": result }))]
    }

    fn interrupt(&mut self) -> Vec<String> {
        self.interrupted = true;
        if self.prompt.is_none() {
            return Vec::new();
        }
        let params = json!({ "sessionId": self.native });
        let mut lines = vec![line(&json!({ "method": "session/cancel", "params": params }))];
        let cancelled = json!({ "outcome": { "outcome": "cancelled" } });
        let open = self.asks.drain().map(|(_, ask)| line(&json!({ "id": ask.request, "result": cancelled })));
        lines.extend(open);
        lines
    }

    fn read(&mut self, message: &str) -> Step {
        let mut step = Step::default();
        let Ok(message @ Value::Object(_)) = serde_json::from_str::<Value>(message) else { return step };
        let params = &message["params"];
        // Agents that this one starts have sessions of their own.
        let ours = || params["sessionId"].as_str() == self.native.as_deref();
        match (message["method"].as_str(), message.get("id")) {
            (Some("session/request_permission"), Some(id)) => self.ask(id, params, &mut step),
            (Some(method), Some(id)) => {
                let text = format!("Crucible does not handle {method}");
                let error = json!({ "code": -32601, "message": text });
                step.replies.push(line(&json!({ "id": id, "error": error })));
            }
            (Some("session/update"), None) if ours() => self.update(&params["update"], &mut step),
            (None, Some(id)) => {
                if let Some(id) = id.as_u64() {
                    self.response(id, &message, &mut step);
                }
            }
            _ => {}
        }
        step
    }
}

fn skills(update: &Value) -> Vec<Skill> {
    let commands = update["availableCommands"].as_array().into_iter().flatten();
    let commands = commands.filter_map(|it| {
        let (name, detail) = (it["name"].as_str()?, text(&it["description"]));
        Some(Skill {
            name: name.into(),
            detail: detail.into(),
            text: format!("/{name}"),
            switched_off: false,
        })
    });
    // The user finds that one under its own name.
    commands.filter(|it| it.text != COMPACT).collect()
}

/// The option that counts for this one call.
fn outcome(options: &Value, allow: bool) -> Value {
    let kind = if allow { "allow_once" } else { "reject_once" };
    let option = options.as_array().into_iter().flatten().find(|it| it["kind"] == kind);
    match option {
        Some(option) => json!({ "outcome": { "outcome": "selected", "optionId": option["optionId"] } }),
        None => json!({ "outcome": { "outcome": "cancelled" } }),
    }
}

fn options(session: &Value) -> impl Iterator<Item = &Value> {
    session["configOptions"].as_array().into_iter().flatten()
}

fn models(session: &Value) -> Option<Vec<Model>> {
    let offered = options(session).find(|it| it["category"] == "model")?["options"].as_array()?;
    let model = |it: &Value| {
        let id = it["value"].as_str()?;
        Some(Model::new(id, it["name"].as_str().unwrap_or(id)))
    };
    // Options may come in groups.
    let flat = offered
        .iter()
        .flat_map(|it| it["options"].as_array().map_or(std::slice::from_ref(it), Vec::as_slice));
    let models: Vec<Model> = flat.filter_map(model).collect();
    (!models.is_empty()).then_some(models)
}

/// The steps the agent plans to take, as one entry that changes.
pub fn checklist(entries: &Value) -> ItemKind {
    let entries = || entries.as_array().into_iter().flatten();
    let lines = entries().map(|entry| {
        let mark = match text(&entry["status"]) {
            "completed" => "x",
            "in_progress" => "~",
            _ => " ",
        };
        format!("- [{mark}] {}", text(&entry["content"]))
    });
    let current = entries().find(|it| it["status"] == "in_progress");
    ItemKind::Tool(Tool {
        call: "plan".into(),
        name: "Plan".into(),
        class: ToolClass::Todo,
        title: current.map(|it| text(&it["content"]).to_owned()).unwrap_or_default(),
        input: Value::Null,
        output: lines.collect::<Vec<_>>().join("\n"),
        diff: None,
        state: ToolState::Done,
        parent: None,
    })
}

/// The details often say more than the message, which may just be "Internal error".
fn failure(error: &Value, name: &str) -> String {
    let details = [&error["data"]["message"], &error["data"]["details"], &error["data"], &error["message"]];
    let said = details.map(text).into_iter().find(|it| !it.is_empty());
    said.map_or_else(|| format!("{name} stopped for an unknown reason"), str::to_owned)
}

#[cfg(test)]
mod tests;

/// Crucible's own server and those set up in Crucible, in the form ACP gives them. One over HTTP only goes
/// where the agent said it can reach it.
fn servers(spec: &SessionSpec, http: bool) -> Value {
    let program = |name: &str, command: Value, args: Value, env: &[(String, String)]| {
        let env: Vec<Value> =
            env.iter().map(|(name, value)| json!({ "name": name, "value": value })).collect();
        json!({ "name": name, "command": command, "args": args, "env": env })
    };
    let set_up = spec.servers.iter().filter_map(|it| match &it.url {
        Some(url) => http.then(|| {
            let headers: Vec<Value> = it
                .token
                .iter()
                .map(|it| json!({ "name": "Authorization", "value": format!("Bearer {it}") }))
                .collect();
            json!({ "type": "http", "name": it.name, "url": url, "headers": headers })
        }),
        None => Some(program(&it.name, it.command.as_str().into(), json!(it.args), &it.env)),
    });
    let own = spec.crucible.as_ref().map(|crucible| {
        let env: Vec<(String, String)> = crucible.environment();
        program(crucible_agent::Crucible::NAME, json!(crucible.program), json!(crucible.arguments()), &env)
    });
    set_up.chain(own).collect()
}
