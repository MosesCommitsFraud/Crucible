//! Messages of the Agent Client Protocol as provider events. Does no input or output, so recorded sessions
//! can be replayed.

pub mod asking;
mod asks;
mod session;

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use crucible_agent::process::{self, Dialect, Step};
use crucible_agent::{Ended, Prompt, ProviderEvent, SessionSpec, pictures};
use crucible_proto::{
    Answer, Background, COMPACT, COMPACTED, Context, ItemId, ItemKind, Model, Skill, Tool, ToolClass,
    ToolState, TurnId, Usage,
};
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;
use tokio::process::{Child, ChildStdin};
use tokio::sync::mpsc;

use crate::agent::{Agent, Done, News, Steering, Told, Whose, Wish};
use crate::options::Options;
use crate::rights::Touched;
use crate::tools::{self, text};

/// What an agent answers to a message for a turn that is over.
const TOO_LATE: i64 = -32600;

/// How long the agent gets for what it does not have to do.
const PATIENCE: Duration = Duration::from_secs(2);
/// How long one that is only looked at gets to name its models once it opened a session.
const SOON: Duration = Duration::from_secs(5);

/// Stands for the prompt of a turn that the agent began without one. No prompt has the id of the greeting.
const WOKEN: u64 = session::INITIALIZE;

/// What Crucible calls its prompts, before their ids.
const PROMPT: &str = "crucible-";

/// A part of the answer that is still being written.
struct Writing {
    id: ItemId,
    /// The agent's name for the message it belongs to.
    message: Option<String>,
    /// The thought so far, or nothing if it is the answer itself.
    thought: Option<String>,
}

struct Call {
    id: ItemId,
    tool: Tool,
    touched: Touched,
}

/// A message that was added to the running turn and may not have been read yet.
struct Unread {
    message: Prompt,
    /// The request it went out with, until that is answered.
    request: Option<u64>,
    /// The agent's name for it.
    name: Option<String>,
}

pub struct Translator {
    agent: Box<dyn Agent>,
    spec: SessionSpec,
    next: u64,
    native: Option<String>,
    /// What the agent said about itself.
    hello: Value,
    steering: Option<Steering>,
    options: Options,
    /// The settings that are still to be made. Messages wait for them.
    wishes: VecDeque<Wish>,
    /// The one the agent has not confirmed yet, with its value.
    setting: Option<(u64, Wish, String)>,
    /// The model it was told to take.
    model: Option<String>,
    /// How long a late setting is waited for.
    patience: Option<Instant>,
    /// It was told how to sign in because it wanted that.
    unlocking: bool,
    /// When an old conversation counts as loaded, once the agent repeats it.
    loading: Option<Instant>,
    ready: bool,
    early: Vec<Prompt>,
    /// It takes no images.
    blind: bool,
    /// The prompts that are being answered. More than one if messages were added to the turn.
    prompts: Vec<u64>,
    /// Those of them that were added.
    added: HashMap<u64, Prompt>,
    unread: Vec<Unread>,
    /// What was read before the agent told its name.
    read: HashSet<String>,
    compacting: Option<u64>,
    /// Whether the user waits for the end of a turn.
    open: bool,
    /// A turn that nobody asked for, with its prompt.
    own: Option<(TurnId, u64)>,
    working: bool,
    /// Whether the agent did anything about the prompt yet.
    began: bool,
    interrupted: bool,
    /// A stop that waits for the agent to begin, and until when.
    held: Option<Instant>,
    /// When a stopped turn without a prompt is over, unless the agent ends it before.
    fading: Option<Instant>,
    /// The calls that go on after their turn.
    beyond: Vec<Background>,
    /// Where the session can be branched off once the turn is over.
    point: Option<String>,
    /// `_meta` of the message that is being read.
    meta: Value,
    writing: Option<Writing>,
    calls: HashMap<String, Call>,
    /// The calls that started subagents, by the names of those.
    children: HashMap<String, String>,
    plan: Option<ItemId>,
    asks: HashMap<String, asks::Ask>,
    used: Usage,
    /// What the session has cost, now and before this turn.
    cost: (f64, f64),
    context: Option<Context>,
}

fn line(message: &Value) -> String {
    let mut message = message.clone();
    message["jsonrpc"] = "2.0".into();
    format!("{message}\n")
}

/// What a client says first.
fn greeting(agent: &dyn Agent) -> String {
    let mut abilities = json!({
        "fs": { "readTextFile": false, "writeTextFile": false },
        "terminal": false,
        "elicitation": { "form": {} },
    });
    if agent.commands() {
        abilities["auth"] = json!({ "terminal": true });
    }
    let more = agent.client();
    if !more.is_null() {
        abilities["_meta"] = more;
    }
    let mut params = json!({
        "protocolVersion": 1,
        "clientCapabilities": abilities,
        "clientInfo": { "name": "crucible", "title": "Crucible", "version": env!("CARGO_PKG_VERSION") },
    });
    let meta = agent.greeting();
    if !meta.is_null() {
        params["_meta"] = meta;
    }
    line(&json!({ "id": session::INITIALIZE, "method": "initialize", "params": params }))
}

/// Greets an agent only to hear what it can.
pub async fn hello(child: &mut Child, agent: &dyn Agent, name: &str) -> Option<Value> {
    let (mut input, output) = (child.stdin.take()?, child.stdout.take()?);
    // Nobody reads it, but the agent must not wait for that.
    tokio::spawn(process::tail(child.stderr.take()?));
    tell(&mut input, &greeting(agent)).await?;
    let (lines, mut said) = mpsc::channel(16);
    let read = process::read_lines(output, lines, name);
    let answer = async { answer(&mut said, session::INITIALIZE).await?.get("result").cloned() };
    tokio::select! {
        answer = answer => answer,
        () = async { read.await; std::future::pending().await } => None,
    }
}

/// Greets an agent and opens a session that nobody uses, to hear which models there are. Gives none if it wants a login
/// first.
pub async fn probe(child: &mut Child, agent: &dyn Agent, name: &str) -> Option<(Value, Option<Vec<Model>>)> {
    let (mut input, output) = (child.stdin.take()?, child.stdout.take()?);
    tokio::spawn(process::tail(child.stderr.take()?));
    let (lines, mut said) = mpsc::channel(16);
    let read = process::read_lines(output, lines, name);
    let talk = async {
        tell(&mut input, &greeting(agent)).await?;
        let hello = answer(&mut said, session::INITIALIZE).await?.get("result")?.clone();
        let params = json!({ "cwd": std::env::temp_dir(), "mcpServers": [] });
        let ask = json!({ "id": session::SESSION, "method": "session/new", "params": params });
        tell(&mut input, &line(&ask)).await?;
        let opened = answer(&mut said, session::SESSION).await?;
        if opened["error"]["code"] == session::LOCKED {
            return Some((hello, None));
        }
        let mut options = Options::default();
        options.read(&opened["result"]);
        let native = &opened["result"]["sessionId"];
        // Some only learn their models a little later.
        let later = async {
            while native.is_string() && options.models(None).is_none() {
                let Some(line) = said.recv().await else { return };
                let message: Value = serde_json::from_str(&line).unwrap_or_default();
                if message["method"] == "session/update" {
                    options.read(&message["params"]["update"]);
                }
            }
        };
        let _ = tokio::time::timeout(SOON, later).await;
        if native.is_string() && !hello["agentCapabilities"]["sessionCapabilities"]["delete"].is_null() {
            let params = json!({ "sessionId": native });
            let forget = json!({ "id": session::LOGIN, "method": "session/delete", "params": params });
            tell(&mut input, &line(&forget)).await?;
            let _ = tokio::time::timeout(SOON, answer(&mut said, session::LOGIN)).await;
        }
        Some((hello, Some(options.models(agent.thinking()).unwrap_or_default())))
    };
    tokio::select! {
        heard = talk => heard,
        () = async { read.await; std::future::pending().await } => None,
    }
}

async fn tell(input: &mut ChildStdin, line: &str) -> Option<()> {
    input.write_all(line.as_bytes()).await.ok()?;
    input.flush().await.ok()
}

/// What it answers to this request, whatever else it says before.
async fn answer(said: &mut mpsc::Receiver<String>, id: u64) -> Option<Value> {
    loop {
        let message: Value = serde_json::from_str(&said.recv().await?).unwrap_or_default();
        if message["id"] == id && message["method"].is_null() {
            return Some(message);
        }
    }
}

impl Translator {
    pub fn new(agent: Box<dyn Agent>, spec: SessionSpec) -> Self {
        let wishes = agent.wishes(&spec).into();
        Self {
            agent,
            spec,
            next: session::LOGIN,
            native: None,
            hello: Value::Null,
            steering: None,
            options: Options::default(),
            wishes,
            setting: None,
            model: None,
            patience: None,
            unlocking: false,
            loading: None,
            ready: false,
            early: Vec::new(),
            blind: false,
            prompts: Vec::new(),
            added: HashMap::new(),
            unread: Vec::new(),
            read: HashSet::new(),
            compacting: None,
            open: false,
            own: None,
            working: false,
            began: false,
            interrupted: false,
            held: None,
            fading: None,
            beyond: Vec::new(),
            point: None,
            meta: Value::Null,
            writing: None,
            calls: HashMap::new(),
            children: HashMap::new(),
            plan: None,
            asks: HashMap::new(),
            used: Usage::default(),
            cost: (0.0, 0.0),
            context: None,
        }
    }

    fn request(&mut self, method: &str, params: &Value) -> (u64, String) {
        self.next += 1;
        (self.next, line(&json!({ "id": self.next, "method": method, "params": params })))
    }

    fn prompt(&mut self, message: &Prompt, meta: &Value) -> (u64, String) {
        let words = (!message.text.is_empty()).then(|| json!({ "type": "text", "text": message.text }));
        let images = message.images.iter();
        let images = images.map(|it| json!({ "type": "image", "mimeType": it.media, "data": it.data }));
        let content: Value = words.into_iter().chain(images).collect();
        let mut params = json!({ "sessionId": self.native, "prompt": content });
        let named = self.agent.prompt(&format!("{PROMPT}{}", self.next + 1));
        let meta = if meta.is_null() { &named } else { meta };
        if !meta.is_null() {
            params["_meta"] = meta.clone();
        }
        let (id, line) = self.request("session/prompt", &params);
        self.prompts.push(id);
        (id, line)
    }

    /// Begins a turn with this message.
    fn begin(&mut self, message: &Prompt) -> String {
        self.began = false;
        if message.text.trim() == COMPACT
            && message.images.is_empty()
            && let Some(method) = self.agent.compacts(&self.hello)
        {
            let (id, line) = self.request(method, &json!({ "sessionId": self.native }));
            self.compacting = Some(id);
            return line;
        }
        self.prompt(message, &Value::Null).1
    }

    fn response(&mut self, id: u64, message: &Value, step: &mut Step) {
        let error = message.get("error").map(|it| failure(it, self.agent.name()));
        let result = &message["result"];
        if self.unlocked(id, &message["error"], step) {
            return;
        }
        if self.opened(id, result, error.as_ref(), step) {
            return;
        }
        if self.compacting == Some(id) {
            self.compacting = None;
            let how = match error {
                _ if self.interrupted => Ended::Stopped,
                Some(error) => Ended::Failed(error),
                None if result["success"] == false => {
                    Ended::Failed(format!("{} could not compact the conversation", self.agent.name()))
                }
                None => {
                    let kind = ItemKind::Notice { text: COMPACTED.into() };
                    step.events.push(ProviderEvent::Item { id: ItemId::new(), kind });
                    Ended::Finished
                }
            };
            return self.finish(how, step);
        }
        if let Some(at) = self.unread.iter().position(|it| it.request == Some(id)) {
            if matches!(self.steering, Some(Steering::Joins(_))) && error.is_none() {
                self.unread.remove(at);
                return;
            }
            // Without a name it was not taken, and goes out once the turn is over.
            let name = result["messageId"].as_str().filter(|_| error.is_none());
            if name.is_some_and(|it| self.read.remove(it)) {
                self.unread.remove(at);
            } else {
                self.unread[at].name = name.map(str::to_owned);
                self.unread[at].request = None;
            }
            return;
        }
        let Some(at) = self.prompts.iter().position(|it| *it == id) else { return };
        self.prompts.remove(at);
        let added = self.added.remove(&id);
        if message["error"]["code"] == TOO_LATE
            && !self.interrupted
            && let Some(added) = added
        {
            // The turn ended before it got there, so it begins the next one.
            let (_, line) = self.prompt(&added, &Value::Null);
            return step.replies.push(line);
        }
        self.count(&result["usage"]);
        let how = match (error, text(&result["stopReason"])) {
            (_, "cancelled") => Ended::Stopped,
            (Some(_), _) if self.interrupted => Ended::Stopped,
            (Some(error), _) => Ended::Failed(error),
            (None, reason) if self.agent.stopped(reason).is_some() => {
                Ended::Failed(self.agent.stopped(reason).unwrap_or_default().into())
            }
            (None, "max_tokens") => Ended::Failed("The answer reached the model's limit".into()),
            (None, "max_turn_requests") => Ended::Failed("The turn took too many steps".into()),
            (None, "refusal") => Ended::Failed("The model refused to go on".into()),
            (None, _) => Ended::Finished,
        };
        if let Some((turn, _)) = self.own.take_if(|it| it.1 == id && self.open) {
            // The user began one meanwhile, which goes on.
            if std::mem::take(&mut self.working) {
                step.events.push(ProviderEvent::OwnTurnEnded { turn, how, usage: None });
            }
            return;
        }
        if how == Ended::Finished {
            if !self.prompts.is_empty() {
                return;
            }
            let unread: Vec<Prompt> = self.unread.drain(..).map(|it| it.message).collect();
            if !unread.is_empty() && !self.interrupted {
                let (_, line) = self.prompt(&Prompt::join(unread), &Value::Null);
                return step.replies.push(line);
            }
        }
        self.finish(how, step);
    }

    fn count(&mut self, usage: &Value) {
        let used = |names: &[&str]| names.iter().find_map(|it| usage[*it].as_u64()).unwrap_or(0);
        self.used.input += used(&["inputTokens"]);
        self.used.output += used(&["outputTokens"]) + used(&["thoughtTokens"]);
        self.used.thinking += used(&["thoughtTokens"]);
        self.used.cache_read += used(&["cachedReadTokens", "cacheReadTokens"]);
        self.used.cache_write += used(&["cachedWriteTokens", "cacheWriteTokens"]);
    }

    fn finish(&mut self, how: Ended, step: &mut Step) {
        self.close(step);
        if self.own.is_some() {
            self.work(step);
        }
        self.leave(step);
        self.open = false;
        self.working = false;
        self.held = None;
        self.fading = None;
        self.prompts.clear();
        self.added.clear();
        self.unread.clear();
        self.read.clear();
        self.calls.clear();
        self.children.clear();
        self.plan = None;
        // What goes on in the background may still wait for an answer.
        if self.beyond.is_empty() || !matches!(how, Ended::Finished) {
            self.asks.clear();
        }
        let cost = (self.cost.0 - self.cost.1).max(0.0);
        self.cost.1 = self.cost.0;
        let used = std::mem::take(&mut self.used);
        let usage = Some(Usage { cost: (cost > 0.0).then_some(cost), context: self.context, ..used });
        step.events.extend(self.point.take().map(|at| ProviderEvent::Reached { at }));
        step.events.push(match self.own.take() {
            Some((turn, _)) => ProviderEvent::OwnTurnEnded { turn, how, usage },
            None => ProviderEvent::TurnEnded { how, usage },
        });
    }

    /// What goes on after the turn is no part of it any more.
    fn leave(&mut self, step: &mut Step) {
        let before = self.beyond.len();
        if self.interrupted {
            self.beyond.clear();
        }
        for (name, call) in &mut self.calls {
            let tool = &mut call.tool;
            if self.interrupted || tool.state != ToolState::Running || !self.agent.outlives(tool) {
                continue;
            }
            let title = if tool.title.is_empty() { &tool.name } else { &tool.title };
            self.beyond.push(Background {
                id: name.clone(),
                call: Some(tool.call.clone()),
                file: None,
                title: title.clone(),
                class: tool.class,
                since: 0,
            });
            tool.state = ToolState::Done;
            step.events.push(ProviderEvent::Item { id: call.id, kind: ItemKind::Tool(tool.clone()) });
        }
        if self.beyond.len() != before {
            step.events.push(ProviderEvent::Background(self.beyond.clone()));
        }
    }

    /// Whether there is no turn that something could belong to.
    fn idle(&self) -> bool {
        self.prompts.is_empty() && !self.woken()
    }

    fn woken(&self) -> bool {
        self.own.is_some_and(|it| it.1 == WOKEN)
    }

    /// Begins a turn without a prompt if there is none and the agent does so.
    fn rouse(&mut self) {
        if self.idle() && self.ready && !self.interrupted && self.agent.wakes(&self.meta) {
            self.own = Some((TurnId::new(), WOKEN));
        }
    }

    /// Ends the part that is being written.
    fn close(&mut self, step: &mut Step) {
        if let Some(Writing { id, thought: Some(text), .. }) = self.writing.take() {
            step.events.push(ProviderEvent::Item { id, kind: ItemKind::Thinking { text, done: true } });
        }
    }

    fn write(&mut self, update: &Value, thinking: bool, step: &mut Step) {
        let more = text(&update["content"]["text"]);
        if more.is_empty() {
            return;
        }
        let message = update["messageId"].as_str();
        let same = |it: &&mut Writing| it.thought.is_some() == thinking && it.message.as_deref() == message;
        if let Some(writing) = self.writing.as_mut().filter(same) {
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
        let thought = thinking.then(|| more.to_owned());
        self.writing = Some(Writing { id, message: message.map(str::to_owned), thought });
        step.events.push(ProviderEvent::Item { id, kind });
    }

    fn update(&mut self, mut update: Value, step: &mut Step) {
        let (whose, news) = self.agent.see(&mut update);
        match news {
            Some(News::Started) => self.began = true,
            Some(News::Prompt(name)) => self.point = Some(name),
            Some(News::Read(name)) => match self.unread.iter().position(|it| it.name.as_ref() == Some(&name))
            {
                Some(at) => drop(self.unread.remove(at)),
                None => drop(self.read.insert(name)),
            },
            Some(News::Done(done)) => done.into_iter().for_each(|it| self.done(it, step)),
            None => {}
        }
        match text(&update["sessionUpdate"]) {
            _ if whose == Whose::Nobody => return,
            "usage_update" => {
                self.spent(&update, step);
                if self.woken() {
                    self.finish(if self.interrupted { Ended::Stopped } else { Ended::Finished }, step);
                }
                return;
            }
            "available_commands_update" => {
                let skills = skills(&update["availableCommands"], &*self.agent);
                step.events.push(ProviderEvent::Skills(skills));
                return;
            }
            "config_option_update" | "current_mode_update" => return self.changed(&update, step),
            _ => {}
        }
        let kind = text(&update["sessionUpdate"]).to_owned();
        let call = text(&update["toolCallId"]);
        if let Some(at) = self.beyond.iter().position(|it| kind == "tool_call_update" && it.id == call) {
            if matches!(text(&update["status"]), "completed" | "failed") {
                self.beyond.remove(at);
                step.events.push(ProviderEvent::Background(self.beyond.clone()));
            }
            return;
        }
        if matches!(kind.as_str(), "agent_message_chunk" | "agent_thought_chunk" | "tool_call") {
            self.rouse();
        }
        // Also what `session/load` repeats.
        if self.idle() {
            return;
        }
        if matches!(
            kind.as_str(),
            "agent_message_chunk" | "agent_thought_chunk" | "tool_call" | "tool_call_update" | "plan"
        ) {
            self.work(step);
        }
        match kind.as_str() {
            "tool_call" | "tool_call_update" => self.call(&update, &whose, step),
            // What a subagent says is for the agent, which gets its last word with the call.
            _ if whose != Whose::Own => {}
            "agent_message_chunk" => self.write(&update, false, step),
            "agent_thought_chunk" => self.write(&update, true, step),
            "plan" => {
                self.close(step);
                let id = *self.plan.get_or_insert_with(ItemId::new);
                step.events.push(ProviderEvent::Item { id, kind: checklist(&update["entries"]) });
            }
            _ => {}
        }
    }

    fn told(&mut self, told: Told, step: &mut Step) {
        let (prompt, answer, cost) = match told {
            Told::Done(done) => return self.done(done, step),
            Told::Over { prompt, answer, cost } => (prompt, answer, cost),
        };
        let id = prompt.strip_prefix(PROMPT).and_then(|it| it.parse().ok());
        match id.filter(|it| self.prompts.contains(it)) {
            Some(id) => {
                self.cost.0 += cost;
                self.response(id, &answer, step);
            }
            None if self.woken() && self.agent.wakes(&json!({ "promptId": prompt })) => {
                self.cost.0 += cost;
                self.count(&answer["result"]["usage"]);
                let error = answer.get("error").map(|it| Ended::Failed(failure(it, self.agent.name())));
                let how = if self.interrupted { Ended::Stopped } else { error.unwrap_or(Ended::Finished) };
                self.finish(how, step);
            }
            None => {}
        }
    }

    /// What a call began is through, during its turn or after it.
    fn done(&mut self, done: Done, step: &mut Step) {
        if let Some(at) = self.beyond.iter().position(|it| it.id == done.call) {
            self.beyond.remove(at);
            return step.events.push(ProviderEvent::Background(self.beyond.clone()));
        }
        if !self.calls.contains_key(&done.call) {
            return;
        }
        let status = if done.failed { "failed" } else { "completed" };
        let mut update = json!({ "toolCallId": done.call, "status": status });
        if let Some(output) = done.output {
            update["content"] = json!([{ "type": "content", "content": { "type": "text", "text": output } }]);
        }
        self.call(&update, &Whose::Own, step);
    }

    fn filled(&mut self, context: Context, step: &mut Step) {
        if self.context != Some(context) {
            self.context = Some(context);
            step.events.push(ProviderEvent::Context(context));
        }
    }

    fn spent(&mut self, update: &Value, step: &mut Step) {
        if let Some(used) = update["used"].as_u64() {
            let context =
                Context { used, size: update["size"].as_u64().filter(|it| *it > 0), compacts: None };
            self.context = Some(context);
            step.events.push(ProviderEvent::Context(context));
        }
        if let Some(cost) = update["cost"]["amount"].as_f64().filter(|_| update["cost"]["currency"] == "USD")
        {
            // What an earlier process spent on this session is not this turn's.
            if !self.open && self.own.is_none() {
                self.cost.1 = cost;
            }
            self.cost.0 = cost;
        }
    }

    /// There is no word that the message arrived, so the first sign of work has to do.
    fn work(&mut self, step: &mut Step) {
        self.began = true;
        if !std::mem::replace(&mut self.working, true) {
            step.events.extend(self.own.map(|(turn, _)| ProviderEvent::OwnTurn { turn }));
            step.events.push(ProviderEvent::Working);
        }
    }

    fn call(&mut self, update: &Value, whose: &Whose, step: &mut Step) {
        let update = &self.agent.tidy(update);
        let name = text(&update["toolCallId"]);
        // The plan says the same.
        if update["rawInput"]["todos"].is_array() {
            if let Some(Call { id, mut tool, .. }) = self.calls.remove(name) {
                tool.class = ToolClass::Todo;
                tool.state = ToolState::Done;
                step.events.push(ProviderEvent::Item { id, kind: ItemKind::Tool(tool) });
            }
            return;
        }
        let parent = match whose {
            Whose::Child(child) => self.children.get(child).cloned(),
            _ => None,
        };
        // What follows belongs below the call.
        if !matches!(whose, Whose::Child(_)) {
            self.close(step);
        }
        let call = self.calls.entry(name.into()).or_insert_with(|| {
            let tool = Tool {
                call: name.into(),
                name: String::new(),
                class: ToolClass::Other,
                title: String::new(),
                input: Value::Null,
                output: String::new(),
                diff: None,
                state: ToolState::Running,
                parent,
                images: Vec::new(),
            };
            Call { id: ItemId::new(), tool, touched: Touched::default() }
        });
        let before = call.tool.clone();
        call.touched.add(update);
        tools::update(&mut call.tool, update, &self.spec.workdir);
        if let Whose::Starts(child) = whose {
            self.children.insert(child.clone(), name.into());
            call.tool.class = ToolClass::Task;
        }
        self.agent.call(&mut call.tool, update);
        if self.interrupted && call.tool.state == ToolState::Failed {
            call.tool.state = ToolState::Cancelled;
        }
        let all = pictures(&update["content"]);
        let more = !all.is_empty();
        if more {
            step.events.push(ProviderEvent::Pictures { call: name.into(), all });
        }
        if more || call.tool != before {
            step.events.push(ProviderEvent::Item { id: call.id, kind: ItemKind::Tool(call.tool.clone()) });
        }
    }

    /// Adds what had to wait for the agent to begin.
    fn catch_up(&mut self, step: &mut Step) {
        let Some(Steering::Prompt(meta)) = self.steering.clone() else { return };
        for message in std::mem::take(&mut self.unread) {
            let (id, line) = self.prompt(&message.message, &meta);
            self.added.insert(id, message.message);
            step.replies.push(line);
        }
    }

    fn cancel(&mut self) -> String {
        self.held = None;
        let mut params = json!({ "sessionId": self.native });
        let meta = self.agent.stop();
        if !meta.is_null() {
            params["_meta"] = meta;
        }
        line(&json!({ "method": "session/cancel", "params": params }))
    }
}

impl Dialect for Translator {
    fn start(&mut self) -> Vec<String> {
        vec![greeting(&*self.agent)]
    }

    fn send(&mut self, message: Prompt) -> Vec<String> {
        self.open = true;
        self.interrupted = false;
        if self.woken() {
            // The user was faster than the news of that turn, so the rest of it belongs to theirs.
            self.own = None;
            self.working = false;
            self.fading = None;
        }
        if !self.ready {
            self.early.push(message);
            return Vec::new();
        }
        vec![self.begin(&message)]
    }

    fn steer(&mut self, message: Prompt) -> Vec<String> {
        if !self.ready {
            self.early.push(message);
            return Vec::new();
        }
        if self.prompts.is_empty() && self.compacting.is_none() {
            // The turn is over by now, or never had a prompt. The daemon hears of a new one with the first
            // sign of work.
            let (id, line) = self.prompt(&message, &Value::Null);
            let turn = self.own.map_or_else(TurnId::new, |it| it.0);
            self.own = Some((turn, id));
            return vec![line];
        }
        let request = match self.steering.clone() {
            Some(Steering::Prompt(_)) if !self.began && self.agent.mixes_prompts() => None,
            Some(Steering::Prompt(meta)) if self.compacting.is_none() => {
                let (id, line) = self.prompt(&message, &meta);
                self.added.insert(id, message);
                return vec![line];
            }
            Some(Steering::Request(method)) if message.images.is_empty() => {
                let params = json!({ "sessionId": self.native, "message": message.text });
                Some(self.request(method, &params))
            }
            Some(Steering::Joins(method)) => {
                let images = message.images.iter();
                let images =
                    images.map(|it| json!({ "type": "image", "mimeType": it.media, "data": it.data }));
                let images: Vec<Value> = images.collect();
                let mut params = json!({ "sessionId": self.native, "text": message.text });
                if !images.is_empty() {
                    params["content"] = images.into();
                }
                Some(self.request(method, &params))
            }
            _ => None,
        };
        self.unread.push(Unread { message, request: request.as_ref().map(|it| it.0), name: None });
        request.into_iter().map(|it| it.1).collect()
    }

    fn answer(&mut self, native: &str, answer: &Answer) -> Vec<String> {
        self.asks.remove(native).map(|it| it.answer(answer)).into_iter().collect()
    }

    fn interrupt(&mut self) -> Vec<String> {
        self.interrupted = true;
        if self.woken() && self.prompts.is_empty() {
            self.fading = Some(Instant::now() + PATIENCE);
            let mut lines = vec![self.cancel()];
            lines.extend(self.asks.drain().map(|(_, ask)| ask.cancel()));
            return lines;
        }
        if self.prompts.is_empty() && self.compacting.is_none() {
            return Vec::new();
        }
        let mut lines = Vec::new();
        if self.agent.stops_late() && !self.began && self.compacting.is_none() {
            self.held.get_or_insert_with(|| Instant::now() + PATIENCE);
        } else {
            lines.push(self.cancel());
        }
        lines.extend(self.asks.drain().map(|(_, ask)| ask.cancel()));
        lines
    }

    fn read(&mut self, message: &str) -> Step {
        let mut step = Step::default();
        let Ok(message @ Value::Object(_)) = serde_json::from_str::<Value>(message) else {
            step.fatal = self.agent.refused(message);
            return step;
        };
        let params = &message["params"];
        self.meta = params["_meta"].clone();
        if self.agent.loads_silently()
            && !self.ready
            && self.native.is_none()
            && self.spec.native.is_some()
            && params["sessionId"].as_str() == self.spec.native.as_deref()
        {
            self.loading = Some(Instant::now() + PATIENCE);
        }
        // Agents that this one starts have sessions of their own.
        let ours = || params["sessionId"].as_str() == self.native.as_deref();
        match (message["method"].as_str(), message.get("id")) {
            (Some("session/request_permission"), Some(id)) => self.ask(id, params, &mut step),
            (Some("elicitation/create" | "session/elicitation" | "_session/elicitation"), Some(id)) => {
                self.form(id, params, &mut step);
            }
            (Some(method), Some(id)) if self.agent.wants(method, params).is_some() => {
                self.own_request(method, id, params, &mut step);
            }
            (Some(method), Some(id)) => {
                let text = format!("Crucible does not handle {method}");
                let error = json!({ "code": -32601, "message": text });
                step.replies.push(line(&json!({ "id": id, "error": error })));
            }
            (Some(method), None) if ours() => {
                let told = self.agent.told(method, params);
                if method == "session/update" {
                    let model = self.model.as_deref();
                    if let Some(context) = self.agent.context(&self.meta, model) {
                        self.filled(context, &mut step);
                    }
                    self.update(params["update"].clone(), &mut step);
                }
                if let Some(told) = told {
                    self.told(told, &mut step);
                }
            }
            (None, Some(id)) => {
                if let Some(id) = id.as_u64() {
                    self.response(id, &message, &mut step);
                }
            }
            _ => {}
        }
        if self.held.is_some() && self.began {
            step.replies.push(self.cancel());
        }
        if self.began && !self.unread.is_empty() && self.agent.mixes_prompts() && !self.interrupted {
            self.catch_up(&mut step);
        }
        step
    }

    fn busy(&self) -> bool {
        !self.beyond.is_empty()
    }

    fn due(&self) -> Option<Instant> {
        self.held.or(self.fading).or(self.patience).or(self.loading)
    }

    fn wake(&mut self) -> Step {
        let mut step = Step::default();
        let now = Instant::now();
        if self.held.is_some_and(|it| it <= now) {
            step.replies.push(self.cancel());
        }
        if self.fading.is_some_and(|it| it <= now) {
            self.finish(Ended::Stopped, &mut step);
        }
        if self.loading.take_if(|it| *it <= now).is_some() {
            self.opened(session::SESSION, &Value::Null, None, &mut step);
        }
        if self.patience.is_some_and(|it| it <= now) {
            log::warn!("{} does not say what its model can", self.agent.name());
            self.wishes.pop_front();
            self.patience = None;
            self.settle(&mut step);
        }
        step
    }
}

fn skills(commands: &Value, agent: &dyn Agent) -> Vec<Skill> {
    let commands = commands.as_array().into_iter().flatten();
    let commands = commands.filter_map(|it| {
        let (name, detail) = (it["name"].as_str()?, text(&it["description"]));
        Some(Skill {
            name: name.into(),
            detail: detail.into(),
            text: format!("/{name}"),
            switched_off: false,
            source: None,
        })
    });
    // The user finds that one under its own name.
    commands.filter(|it| it.text != COMPACT && !agent.hides(&it.name)).collect()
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
        images: Vec::new(),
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
