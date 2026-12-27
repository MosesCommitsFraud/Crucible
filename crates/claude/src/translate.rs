//! Claude Code's lines as provider events. Does no input or output, so recorded sessions can be replayed.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use crucible_agent::elicit::{self, Elicited};
use crucible_agent::process::Step;
use crucible_agent::{Ended, Prompt, ProviderEvent, pictures};
use crucible_proto::{
    Answer, Background, Choice, Context, ItemId, ItemKind, Limit, Piece, Plugin, Question, RequestId,
    RequestKind, Retry, Server, ServerState, Share, ShareKind, Skill, SkillSource, Time, Tool, ToolClass,
    ToolState, TurnId, Usage,
};
use serde_json::{Map, Value, json};

use crate::aside::Aside;
use crate::flows::{self, Flows};
use crate::goal::{self, Pursuit};
use crate::todos::Todos;
use crate::{limits, models, protocol, returning, tools};

/// The id of the request every session starts with.
pub const INITIALIZE: &str = "initialize";

/// The id of the request for what fills the context.
const CONTEXT: &str = "context";

/// What a request in the name of an MCP server is called.
const ELICITATION: &str = "elicitation";

/// And one in which Claude Code itself wants to know something.
const DIALOG: &str = "request_user_dialog";

/// A part of the answer that is still being written.
enum Block {
    Text(ItemId),
    /// Has no item while it is empty: Claude may think without showing it.
    Thinking {
        id: Option<ItemId>,
        text: String,
    },
    Tool {
        call: String,
        json: String,
    },
}

/// A question to the user.
struct Ask {
    id: RequestId,
    input: Value,
    questions: bool,
    /// What Claude would add to its rules to not ask for this again.
    rules: Value,
    /// Set if an MCP server asks.
    elicited: Option<Elicited>,
    /// Set if Claude Code asks whether to sum up first: for how many minutes nothing happened.
    rested: Option<u64>,
}

#[derive(Default)]
pub struct Translator {
    workdir: PathBuf,
    /// Whether the user wants to be asked after a long rest if the conversation is to be summed up.
    pub(crate) asks_to_compact: bool,
    /// Set while Claude does that because the user chose it: for how many minutes nothing had happened.
    rested: Option<u64>,
    native: Option<String>,
    blocks: HashMap<u64, Block>,
    calls: HashMap<String, (ItemId, Tool)>,
    asks: HashMap<String, Ask>,
    /// Messages that were streamed; their snapshots repeat what is known.
    streamed: HashSet<String>,
    /// Whether a turn is under way.
    turn: bool,
    /// Claude began that turn by itself, for instance after a background command.
    own: Option<TurnId>,
    /// The user sent a message while Claude worked by itself. The next end is not that message's.
    ends_before: bool,
    interrupted: bool,
    /// Whether commands or subagents go on without the turn that started them.
    pub background: bool,
    /// Those, and the calls that began them and others.
    tasks: Vec<Background>,
    begun: HashMap<String, String>,
    /// Where those write to that are commands, by the names of the tasks.
    files: HashMap<String, String>,
    flows: Flows,
    /// Steering messages Claude has not taken yet. It goes on with them after the result.
    steers: HashSet<String>,
    /// The calls such a message may wait for.
    pub aside: Aside,
    /// The provider did not answer, and Claude Code asks it again.
    retry: Option<(ItemId, Retry)>,
    /// The message that is being streamed.
    message: String,
    /// The last message of this turn, by the name Claude Code goes on from it with.
    said: Option<String>,
    usage: Usage,
    /// The model of the last answer, and how many tokens it read and wrote for it.
    model: String,
    context: u64,
    /// For how long the provider keeps what it has read, as far as it said so, and until when that is.
    keeps: Option<Time>,
    kept: Option<Time>,
    /// How much fits into which model, as the last result said.
    size: Option<(String, u64)>,
    /// At how many tokens it compacts the conversation by itself.
    compacts: Option<u64>,
    todos: Todos,
    /// Everything that a slash can start. Which of them are skills is said with the first turn.
    commands: Vec<Skill>,
    /// What was reported last.
    skills: Vec<Skill>,
    servers: Vec<Server>,
    plugins: Vec<Plugin>,
    /// Whether it was asked what fills the context. What Claude brings along stays the same for a session.
    asked: bool,
    /// What the process has cost so far.
    cost: f64,
    /// The limits of the subscription, as reported last.
    limits: Vec<Limit>,
    /// See [`limits::scope`].
    scope: Option<String>,
    /// Subagents that a limit stopped in the background and that nobody has sent on since.
    halted: Vec<Halted>,
    /// The thread is known to be stopped by a limit since its last turn.
    told: bool,
    goal: Pursuit,
}

/// A subagent that a limit stopped.
struct Halted {
    task: String,
    why: String,
    limit: Limit,
}

pub(crate) fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

impl Translator {
    /// `known` are the limits the account has told before.
    pub fn new(workdir: PathBuf, known: &[Limit], goal: Pursuit) -> Self {
        Self { workdir, scope: limits::scope(known), goal, ..Self::default() }
    }

    pub fn asking_to_compact(self, asks: bool) -> Self {
        Self { asks_to_compact: asks, ..self }
    }

    pub fn send(&mut self, uuid: &str, message: &Prompt) -> String {
        self.ends_before |= self.own.take().is_some();
        self.turn = true;
        self.told = false;
        self.interrupted = false;
        self.usage = Usage::default();
        self.steers.clear();
        protocol::user(uuid, message, false)
    }

    pub fn steer(&mut self, uuid: &str, message: &Prompt) -> String {
        self.steers.insert(uuid.into());
        protocol::user(uuid, message, true)
    }

    /// Whether a message of the user waits until Claude is done with a call, which nobody has to let through first.
    pub fn waits_for_call(&self) -> bool {
        !self.steers.is_empty() && self.asks.is_empty()
    }

    pub fn interrupt(&mut self, id: &str) -> String {
        self.interrupted = true;
        self.steers.clear();
        protocol::control(id, "interrupt")
    }

    /// The line that answers a request, unless it was withdrawn.
    pub fn answer(&mut self, native: &str, answer: &Answer) -> Option<String> {
        let ask = self.asks.remove(native);
        self.aside.starts(Instant::now());
        if let Some(asked) = ask.as_ref().and_then(|it| it.elicited.as_ref()) {
            // A stop is not a no.
            let reply = if self.interrupted { elicit::unseen() } else { asked.reply(answer) };
            return Some(protocol::reply(native, &reply));
        }
        if let Some(minutes) = ask.as_ref().and_then(|it| it.rested) {
            let (reply, compacts) =
                if self.interrupted { (returning::unseen(), false) } else { returning::reply(answer) };
            self.rested = compacts.then_some(minutes);
            return Some(protocol::reply(native, &reply));
        }
        Some(match (answer, ask) {
            // Also when the request is unknown: the daemon refuses what comes after a stop.
            (Answer::Deny { reason }, _) if reason.trim().is_empty() => {
                protocol::deny(native, "The user refused this.")
            }
            (Answer::Deny { reason }, _) => protocol::deny(native, reason),
            (Answer::Allow | Answer::AllowAlways, Some(ask)) => protocol::allow(native, &ask.input),
            (Answer::AllowSession, Some(ask)) => protocol::allow_like(native, &ask.input, &ask.rules),
            (Answer::Choices { choices }, Some(mut ask)) if ask.questions => {
                let questions = ask.input["questions"].as_array().into_iter().flatten();
                let answers: Map<String, Value> = questions
                    .zip(choices)
                    .map(|(question, chosen)| {
                        (text(&question["question"]).to_owned(), chosen.join(", ").into())
                    })
                    .collect();
                ask.input["answers"] = answers.into();
                protocol::allow(native, &ask.input)
            }
            (Answer::Choices { .. } | Answer::Saved { .. }, Some(_)) => {
                protocol::deny(native, "The answer did not fit the question.")
            }
            (_, None) => return None,
        })
    }

    /// One line from Claude.
    pub fn read(&mut self, line: &str) -> Step {
        let mut step = Step::default();
        // Anything that is not an object is output of something Claude started.
        let Ok(line @ Value::Object(_)) = serde_json::from_str::<Value>(line) else { return step };
        let parent = line["parent_tool_use_id"].as_str();
        if self.goal.hears(&line) {
            step.events.push(ProviderEvent::Goal(self.goal.goal.clone()));
        }
        match text(&line["type"]) {
            "assistant" if goal::confirms(&line) => {}
            // Claude wanted to go on by itself, for instance after a background command, and was refused at once.
            "assistant" if parent.is_none() && !self.turn && line["error"] == "rate_limit" => {
                if let Some(limit) = self.used_up() {
                    let why = text(&line["message"]["content"][0]["text"]).to_owned();
                    self.stopped(why, limit, &mut step);
                }
            }
            "system" => self.system(&line, &mut step),
            "stream_event" if parent.is_none() => self.stream(&line["event"], &mut step),
            "assistant" => {
                // Claude Code writes messages of its own too, such as that it has given up.
                if text(&line["message"]["model"]) != crate::history::NOBODY {
                    self.answered(&mut step);
                }
                if parent.is_none() {
                    self.said = line["uuid"].as_str().map(str::to_owned);
                }
                self.snapshot(&line["message"], parent, &mut step);
            }
            "user" => self.user(&line, &mut step),
            "result" => {
                step.events.extend(self.said.take().map(|at| ProviderEvent::Reached { at }));
                self.result(&line, &mut step);
            }
            "control_request" => self.request(&line, &mut step),
            "rate_limit_event" => {
                limits::reported(&line["rate_limit_info"], self.scope.as_deref(), &mut self.limits);
            }
            "control_cancel_request" => {
                if let Some(ask) = self.asks.remove(text(&line["request_id"])) {
                    step.events.push(ProviderEvent::RequestClosed { id: ask.id });
                }
            }
            "control_response" if line["response"]["request_id"] == INITIALIZE => {
                step.models = models::read(&line["response"]["response"]);
                self.commands = commands(&line["response"]["response"]);
            }
            "control_response" if line["response"]["request_id"] == CONTEXT => {
                let said = &line["response"]["response"];
                self.compacts = said["autoCompactThreshold"]
                    .as_u64()
                    .filter(|it| said["isAutoCompactEnabled"] == true && *it > 0);
                let setup = setup(said, &self.workdir);
                step.events.extend((!setup.is_empty()).then_some(ProviderEvent::Setup(setup)));
            }
            "control_response" => self.aside.hears(&line["response"]),
            _ => {}
        }
        step
    }

    fn system(&mut self, line: &Value, step: &mut Step) {
        match text(&line["subtype"]) {
            // Comes with every turn.
            "init" => {
                if !std::mem::replace(&mut self.asked, true) {
                    step.replies.push(protocol::context(CONTEXT));
                }
                let native = line["session_id"].as_str().map(str::to_owned);
                if native.is_some() && native != self.native {
                    self.native.clone_from(&native);
                    step.events.extend(native.map(|native| ProviderEvent::Session { native }));
                }
                let names = line["skills"].as_array().into_iter().flatten().filter_map(Value::as_str);
                let skills = tell_apart(&self.commands, &names.collect::<Vec<_>>());
                if !skills.is_empty() && skills != self.skills {
                    self.skills.clone_from(&skills);
                    step.events.push(ProviderEvent::Skills(skills));
                }
                let servers = servers(line);
                if servers != self.servers {
                    self.servers.clone_from(&servers);
                    step.events.push(ProviderEvent::Servers(servers));
                }
                let plugins = plugins(line);
                if plugins != self.plugins {
                    self.plugins.clone_from(&plugins);
                    step.events.push(ProviderEvent::Plugins(plugins));
                }
            }
            // Mostly comes after the list that has the task in it.
            "task_started" => {
                let (id, call) = (text(&line["task_id"]), text(&line["tool_use_id"]));
                self.halted.retain(|it| it.task != id);
                if call.is_empty() {
                    return;
                }
                self.begun.insert(id.into(), call.into());
                // It takes the place of the call, unless a subagent began it.
                if line["task_type"] == flows::TASK
                    && self.calls.get(call).is_some_and(|it| it.1.parent.is_none())
                    && let Some((item, tool)) = self.calls.remove(call)
                {
                    self.aside.ends(call);
                    step.events.push(self.flows.begin(line, item, &tool.input));
                }
                if let Some(task) = self.tasks.iter_mut().find(|it| it.id == id && it.call.is_none()) {
                    task.call = Some(call.into());
                    step.events.push(ProviderEvent::Background(self.tasks.clone()));
                }
            }
            "task_progress" => step.events.extend(self.flows.goes_on(line)),
            "task_updated" => step.events.extend(self.flows.ends(line)),
            "task_notification" => {
                step.events.extend(self.flows.ends(line));
                self.halts(line, step);
            }
            // Always the whole list of what is under way.
            "background_tasks_changed" => {
                let tasks = line["tasks"].as_array().into_iter().flatten();
                // Ambient ones never end, and those on another computer do not need this process.
                let tasks = tasks.filter(|it| it["ambient"] != true && it["off_host"] != true);
                let tasks: Vec<Background> = tasks
                    .map(|it| Background {
                        id: text(&it["task_id"]).into(),
                        call: self.begun.get(text(&it["task_id"])).cloned(),
                        file: self.files.get(text(&it["task_id"])).cloned(),
                        title: text(&it["description"]).lines().next().unwrap_or_default().into(),
                        class: match text(&it["task_type"]) {
                            "local_bash" => ToolClass::Command,
                            "local_agent" | "remote_agent" | "in_process_teammate" => ToolClass::Task,
                            _ => ToolClass::Other,
                        },
                        since: 0,
                    })
                    .collect();
                self.background = !tasks.is_empty();
                self.tasks.clone_from(&tasks);
                step.events.push(ProviderEvent::Background(tasks));
            }
            "api_retry" if self.turn => {
                let read = |key: &str| line[key].as_u64();
                let count = |key: &str| read(key).map(|it| u32::try_from(it).unwrap_or(u32::MAX).max(1));
                let retry = Retry {
                    attempt: count("attempt").unwrap_or(1),
                    most: count("max_retries"),
                    wait: read("retry_delay_ms"),
                    why: format!("Claude API {}.", text(&line["error"]).replace('_', " ")),
                    limited: read("error_status") == Some(429),
                    state: ToolState::Running,
                };
                let id = self.retry.take().map_or_else(ItemId::new, |it| it.0);
                step.events.push(ProviderEvent::Item { id, kind: ItemKind::Retry(retry.clone()) });
                self.retry = Some((id, retry));
            }
            "compact_boundary" => {
                // What was said before is no longer a place to go on from.
                self.said = None;
                step.events.push(match self.rested.take() {
                    Some(minutes) => notice(&crucible_proto::compacted_after(minutes)),
                    None => notice(crucible_proto::COMPACTED),
                });
            }
            _ => {}
        }
    }

    /// The window that is used up now and starts over last.
    fn used_up(&self) -> Option<Limit> {
        let now = crucible_agent::now();
        let reached = self.limits.iter().filter(|it| it.reached && it.resets.is_some_and(|it| it > now));
        reached.max_by_key(|it| it.resets).cloned()
    }

    /// A subagent in the background that a limit stopped. Claude Code mostly does not wake Claude for it.
    fn halts(&mut self, line: &Value, step: &mut Step) {
        let said = [&line["failure"]["message"], &line["summary"]].map(text);
        let why = said.into_iter().find(|it| !it.is_empty()).unwrap_or_default();
        if line["status"] != "failed" || !why.contains("limit") {
            return;
        }
        let Some(limit) = self.used_up() else { return };
        self.halted.push(Halted { task: text(&line["task_id"]).into(), why: why.into(), limit });
        self.wait_for_halted(step);
    }

    /// Without a turn, nobody would send on the subagents that a limit stopped.
    fn wait_for_halted(&mut self, step: &mut Step) {
        let now = crucible_agent::now();
        self.halted.retain(|it| it.limit.resets > Some(now));
        if self.turn {
            return;
        }
        if let Some(it) = self.halted.iter().max_by_key(|it| it.limit.resets) {
            let (why, limit) = (it.why.clone(), it.limit.clone());
            self.stopped(why, limit, step);
        }
    }

    /// Tells once, as a turn of its own, that a limit stopped the thread while no turn was under way.
    fn stopped(&mut self, why: String, limit: Limit, step: &mut Step) {
        if std::mem::replace(&mut self.told, true) {
            return;
        }
        let mut limits = self.limits.clone();
        // Another model may have been let through since.
        limits.retain(|it| it.window != limit.window);
        limits.insert(0, limit);
        let (turn, usage) = (TurnId::new(), Some(Usage { limits, ..Usage::default() }));
        step.events.push(ProviderEvent::OwnTurn { turn });
        step.events.push(ProviderEvent::OwnTurnEnded { turn, how: Ended::Failed(why), usage });
    }

    /// The provider answers again.
    fn answered(&mut self, step: &mut Step) {
        if let Some((id, retry)) = self.retry.take() {
            let kind = ItemKind::Retry(Retry { state: ToolState::Done, ..retry });
            step.events.push(ProviderEvent::Item { id, kind });
        }
    }

    fn stream(&mut self, event: &Value, step: &mut Step) {
        let index = event["index"].as_u64().unwrap_or(0);
        match text(&event["type"]) {
            "message_start" => {
                if !self.turn {
                    let turn = TurnId::new();
                    (self.turn, self.own) = (true, Some(turn));
                    (self.interrupted, self.usage) = (false, Usage::default());
                    self.told = false;
                    step.events.push(ProviderEvent::OwnTurn { turn });
                }
                self.answered(step);
                self.blocks.clear();
                let message = &event["message"];
                text(&message["id"]).clone_into(&mut self.message);
                self.streamed.insert(self.message.clone());
                let read = |key: &str| message["usage"][key].as_u64().unwrap_or(0);
                self.context = read("input_tokens")
                    + read("cache_read_input_tokens")
                    + read("cache_creation_input_tokens");
                self.model = text(&message["model"]).to_owned();
                let kept = &message["usage"]["cache_creation"];
                let written = |key: &str| kept[key].as_u64().unwrap_or(0) > 0;
                if written("ephemeral_1h_input_tokens") {
                    self.keeps = Some(60 * 60 * 1000);
                } else if written("ephemeral_5m_input_tokens") {
                    self.keeps = Some(5 * 60 * 1000);
                }
                // One that only reads keeps it as long again.
                self.kept = self.keeps.map(|it| crucible_agent::now() + it);
                step.events.push(ProviderEvent::Working);
            }
            "message_delta" => {
                self.context += event["usage"]["output_tokens"].as_u64().unwrap_or(0);
                step.events.extend(self.full().map(ProviderEvent::Context));
            }
            "content_block_start" => {
                let content = &event["content_block"];
                let block = match text(&content["type"]) {
                    "text" => {
                        let id = ItemId::new();
                        step.events
                            .push(ProviderEvent::Item { id, kind: ItemKind::Text { text: String::new() } });
                        Block::Text(id)
                    }
                    "thinking" => Block::Thinking { id: None, text: String::new() },
                    "tool_use" => {
                        let call = text(&content["id"]).to_owned();
                        self.call(&call, text(&content["name"]), &json!({}), None, step);
                        Block::Tool { call, json: String::new() }
                    }
                    _ => return,
                };
                self.blocks.insert(index, block);
            }
            "content_block_delta" => {
                let delta = &event["delta"];
                match self.blocks.get_mut(&index) {
                    Some(Block::Text(id)) => {
                        let more = text(&delta["text"]);
                        if !more.is_empty() {
                            step.events.push(ProviderEvent::Append { id: *id, text: more.into() });
                        }
                    }
                    Some(Block::Thinking { id, text: thought }) => {
                        let more = text(&delta["thinking"]);
                        if more.is_empty() {
                            return;
                        }
                        thought.push_str(more);
                        step.events.push(match id {
                            Some(id) => ProviderEvent::Append { id: *id, text: more.into() },
                            None => {
                                let kind = ItemKind::Thinking { text: more.into(), done: false };
                                ProviderEvent::Item { id: *id.insert(ItemId::new()), kind }
                            }
                        });
                    }
                    Some(Block::Tool { json, .. }) => json.push_str(text(&delta["partial_json"])),
                    None => {}
                }
            }
            "content_block_stop" => match self.blocks.remove(&index) {
                Some(Block::Thinking { id: Some(id), text }) => {
                    step.events
                        .push(ProviderEvent::Item { id, kind: ItemKind::Thinking { text, done: true } });
                }
                Some(Block::Tool { call, json }) => {
                    if let Ok(input @ Value::Object(_)) = serde_json::from_str(&json) {
                        self.describe(&call, &input, step);
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    /// A complete part of a message. Only news if it was not streamed: subagents and Claude Code's own
    /// messages are not.
    fn snapshot(&mut self, message: &Value, parent: Option<&str>, step: &mut Step) {
        let streamed = self.streamed.contains(text(&message["id"]));
        for block in message["content"].as_array().into_iter().flatten() {
            match text(&block["type"]) {
                "tool_use" => {
                    let call = text(&block["id"]);
                    if self.calls.contains_key(call) {
                        self.describe(call, &block["input"], step);
                    } else if !streamed {
                        text(&message["id"]).clone_into(&mut self.message);
                        self.call(call, text(&block["name"]), &block["input"], parent, step);
                    }
                }
                "text" if !streamed && !text(&block["text"]).trim().is_empty() => {
                    let text = text(&block["text"]).to_owned();
                    let kind = match parent {
                        Some(parent) => ItemKind::Said { text, parent: parent.into() },
                        None => ItemKind::Text { text },
                    };
                    step.events.push(ProviderEvent::Item { id: ItemId::new(), kind });
                }
                _ => {}
            }
        }
    }

    fn call(&mut self, call: &str, name: &str, input: &Value, parent: Option<&str>, step: &mut Step) {
        let tool = Tool {
            call: call.into(),
            name: tools::name(name),
            class: tools::class(name),
            title: tools::title(input, &self.workdir),
            input: input.clone(),
            output: String::new(),
            diff: None,
            state: ToolState::Running,
            parent: parent.map(str::to_owned),
            images: Vec::new(),
        };
        let id = ItemId::new();
        step.events.push(ProviderEvent::Item { id, kind: ItemKind::Tool(tool.clone()) });
        // What a subagent calls goes on by itself.
        if parent.is_none() {
            self.aside.begins(call, &self.message, tool.class, Instant::now());
        }
        self.calls.insert(call.into(), (id, tool));
    }

    /// Fills in a call's input once it is complete.
    fn describe(&mut self, call: &str, input: &Value, step: &mut Step) {
        let Some((id, tool)) = self.calls.get_mut(call).filter(|(_, tool)| tool.input != *input) else {
            return;
        };
        tool.title = tools::title(input, &self.workdir);
        tool.input = input.clone();
        step.events.push(ProviderEvent::Item { id: *id, kind: ItemKind::Tool(tool.clone()) });
    }

    fn user(&mut self, line: &Value, step: &mut Step) {
        if let Some(uuid) = line["uuid"].as_str() {
            step.events.extend(self.steers.remove(uuid).then_some(ProviderEvent::Read));
        }
        let Some(blocks) = line["message"]["content"].as_array() else { return };
        let results = blocks.iter().filter(|block| block["type"] == "tool_result");
        for block in results {
            self.aside.ends(text(&block["tool_use_id"]));
            let Some((id, mut tool)) = self.calls.remove(text(&block["tool_use_id"])) else { continue };
            let failed = block["is_error"] == true;
            tool.state = if failed { ToolState::Failed } else { ToolState::Done };
            tool.output = tools::output(&block["content"]);
            if tool.class == ToolClass::Command && !failed {
                self.goes_to(&tool, step);
            }
            if tool.class == ToolClass::Todo
                && !failed
                && let Some(list) = self.todos.after(&tool)
            {
                tool.output = list;
            }
            // The structured result belongs to the line, so it is only clear whose it is if it is alone.
            if tool.class == ToolClass::Edit && !failed && blocks.len() == 1 {
                tool.diff = tools::diff(&line["tool_use_result"], &tool.title);
                if let (Some(_), Some(input)) = (&tool.diff, tool.input.as_object_mut()) {
                    tool.output.clear();
                    ["content", "old_string", "new_string", "edits"].iter().for_each(|key| {
                        input.remove(*key);
                    });
                }
            }
            let all = pictures(&block["content"]);
            if !all.is_empty() {
                step.events.push(ProviderEvent::Pictures { call: tool.call.clone(), all });
            }
            step.events.push(ProviderEvent::Item { id, kind: ItemKind::Tool(tool) });
        }
    }

    /// A command that goes on in the background writes to a file, and only the result of its call says to which.
    fn goes_to(&mut self, tool: &Tool, step: &mut Step) {
        let Some((id, file)) = tools::file(&tool.output) else { return };
        // What any command writes can look like that.
        if self.begun.get(id).is_none_or(|call| *call != tool.call) {
            return;
        }
        self.files.insert(id.into(), file.into());
        if let Some(task) = self.tasks.iter_mut().find(|it| it.id == id) {
            task.file = Some(file.into());
            step.events.push(ProviderEvent::Background(self.tasks.clone()));
        }
    }

    fn result(&mut self, line: &Value, step: &mut Step) {
        self.count(line);
        self.blocks.clear();
        self.streamed.clear();
        if std::mem::take(&mut self.ends_before) || !self.turn {
            self.usage = Usage::default();
            return;
        }
        let failed = line["is_error"] == true;
        if failed && is_lost(&failure(line)) {
            (step.lost, step.fatal) = (true, Some(failure(line)));
            return;
        }
        if !self.steers.is_empty() && !failed {
            return;
        }
        let aborted = text(&line["terminal_reason"]).starts_with("aborted");
        let how = match (self.interrupted && (failed || aborted), failed) {
            (true, _) => Ended::Stopped,
            (_, true) => Ended::Failed(failure(line)),
            _ => Ended::Finished,
        };
        // What still goes on in the background puts off the check.
        if !self.background && self.goal.ends(matches!(how, Ended::Finished)) {
            step.events.push(ProviderEvent::Goal(self.goal.goal.clone()));
        }
        self.turn = false;
        // The daemon closes one that is still open.
        self.retry = None;
        // What goes on in the background may still wait for an answer.
        if !(self.background && matches!(how, Ended::Finished)) {
            self.asks.clear();
        }
        self.rested = None;
        // Calls that are still open were cut off, and the daemon closes them. Only subagents may go on.
        self.keep_calls_of_helpers();
        self.aside.clear();
        self.usage.limits = self.limits.clone();
        let usage = Some(std::mem::take(&mut self.usage));
        let finished = matches!(how, Ended::Finished);
        self.told = matches!(how, Ended::Failed(_)) && self.used_up().is_some();
        step.events.push(match self.own.take() {
            Some(turn) => ProviderEvent::OwnTurnEnded { turn, how, usage },
            None => ProviderEvent::TurnEnded { how, usage },
        });
        if finished {
            self.wait_for_halted(step);
        }
    }

    /// Forgets all calls but those of subagents that work in the background.
    fn keep_calls_of_helpers(&mut self) {
        let calls = std::mem::take(&mut self.calls);
        let goes_on = |tool: &Tool| {
            let mut above = tool.parent.as_deref();
            // A circle must not hold it up.
            for _ in 0..64 {
                let Some(call) = above else { return false };
                if self.tasks.iter().any(|it| it.call.as_deref() == Some(call)) {
                    return true;
                }
                above = calls.get(call).and_then(|it| it.1.parent.as_deref());
            }
            false
        };
        let left = calls.iter().filter(|it| goes_on(&it.1.1)).map(|it| (it.0.clone(), it.1.clone()));
        self.calls = left.collect();
    }

    fn full(&self) -> Option<Context> {
        let size = self.size.as_ref().filter(|it| it.0 == self.model).map(|it| it.1);
        (self.context > 0).then_some(Context { used: self.context, size, compacts: self.compacts })
    }

    fn count(&mut self, line: &Value) {
        let used = |key: &str| line["usage"][key].as_u64().unwrap_or(0);
        self.usage.input += used("input_tokens");
        self.usage.output += used("output_tokens");
        let thinking = line["usage"]["output_tokens_details"]["thinking_tokens"].as_u64().unwrap_or(0);
        self.usage.thinking += thinking.min(used("output_tokens"));
        self.usage.cache_read += used("cache_read_input_tokens");
        self.usage.cache_write += used("cache_creation_input_tokens");
        if self.context > 0 {
            // A name may carry a variant, such as `[1m]`.
            let of = |name: &str| name.split('[').next() == Some(self.model.as_str());
            let mut models = line["modelUsage"].as_object().into_iter().flatten();
            let size = models.find(|it| of(it.0)).and_then(|it| it.1["contextWindow"].as_u64());
            self.size = size.filter(|it| *it > 0).map(|it| (self.model.clone(), it));
            self.usage.context = self.full();
            self.usage.kept = self.kept;
        }
        // The reported cost adds up over the life of the process.
        if let Some(total) = line["total_cost_usd"].as_f64() {
            *self.usage.cost.get_or_insert(0.0) += (total - self.cost).max(0.0);
            self.cost = total;
        }
    }

    fn request(&mut self, line: &Value, step: &mut Step) {
        let native = text(&line["request_id"]).to_owned();
        let request = &line["request"];
        if request["subtype"] == ELICITATION {
            return self.elicit(native, request, step);
        }
        if request["subtype"] == DIALOG && request["dialog_kind"] == returning::KIND {
            return self.returns(native, &request["payload"], step);
        }
        if request["subtype"] != "can_use_tool" {
            step.replies.push(protocol::unsupported(&native, text(&request["subtype"])));
            return;
        }
        let name = text(&request["tool_name"]);
        let input = request["input"].clone();
        let kind = match name {
            "AskUserQuestion" => RequestKind::Question { questions: questions(&input) },
            "ExitPlanMode" => RequestKind::Plan { plan: text(&input["plan"]).into() },
            _ => RequestKind::Permission {
                tool: tools::name(name),
                class: tools::class(name),
                title: tools::title(&input, &self.workdir),
                input: input.clone(),
                lasting: true,
                always: None,
            },
        };
        let id = RequestId::new();
        let rules = tools::rules(name, &request["permission_suggestions"]);
        let questions = name == "AskUserQuestion";
        self.asks.insert(native.clone(), Ask { id, input, questions, rules, elicited: None, rested: None });
        step.events.push(ProviderEvent::RequestOpened { id, native, kind });
    }

    /// Claude Code asks whether to sum up before it goes on.
    fn returns(&mut self, native: String, payload: &Value, step: &mut Step) {
        if !self.turn {
            return step.replies.push(protocol::reply(&native, &returning::unseen()));
        }
        let (minutes, kind) = returning::asked(payload);
        let id = RequestId::new();
        let (input, rules, rested) = (Value::Null, Value::Null, Some(minutes));
        self.asks.insert(native.clone(), Ask { id, input, questions: false, rules, elicited: None, rested });
        step.events.push(ProviderEvent::RequestOpened { id, native, kind });
    }

    /// An MCP server wants to know something. Outside a turn nobody would see it.
    fn elicit(&mut self, native: String, request: &Value, step: &mut Step) {
        let server = request["display_name"].as_str().unwrap_or(text(&request["mcp_server_name"]));
        let params = json!({
            "mode": request["mode"], "message": request["message"], "requestedSchema": request["requested_schema"],
        });
        let Some((kind, asked)) = elicit::request(server, &params).filter(|_| self.turn) else {
            return step.replies.push(protocol::reply(&native, &elicit::unseen()));
        };
        let id = RequestId::new();
        let (input, rules, elicited) = (Value::Null, Value::Null, Some(asked));
        let ask = Ask { id, input, questions: false, rules, elicited, rested: None };
        self.asks.insert(native.clone(), ask);
        step.events.push(ProviderEvent::RequestOpened { id, native, kind });
    }
}

/// What Claude brings along, without the conversation, which Crucible knows better. Old versions know neither
/// the request nor the ids.
fn setup(said: &Value, workdir: &Path) -> Vec<Share> {
    let categories = said["categories"].as_array().into_iter().flatten();
    let later = said["toolSearch"]["enabled"] == true;
    let list = |value: &Value, name: &dyn Fn(&Value) -> String| {
        let mut pieces: Vec<Piece> = value
            .as_array()
            .into_iter()
            .flatten()
            // Tools that are only loaded once they are needed take no room yet.
            .filter(|it| !later || it["isLoaded"] != false)
            .map(|it| Piece { name: name(it), tokens: it["tokens"].as_u64().unwrap_or(0) })
            .filter(|it| it.tokens > 0)
            .collect();
        pieces.sort_by_key(|it| std::cmp::Reverse(it.tokens));
        pieces
    };
    categories
        .filter(|it| it["kind"] == "used")
        .filter_map(|it| {
            let (kind, pieces) = match text(&it["id"]) {
                "messages" => return None,
                "system_prompt" => (ShareKind::System, Vec::new()),
                "system_tools" => (ShareKind::Tools, Vec::new()),
                "mcp_instructions" => {
                    (ShareKind::Mcp, list(&said["mcpInstructions"], &|it| text(&it["serverName"]).to_owned()))
                }
                "mcp_tools" => {
                    let name = |it: &Value| {
                        let server = it["serverName"].as_str().map(|it| format!("{it}: "));
                        server.unwrap_or_default() + tool_name(text(&it["name"]))
                    };
                    (ShareKind::Mcp, list(&said["mcpTools"], &name))
                }
                "custom_agents" => {
                    (ShareKind::Agents, list(&said["agents"], &|it| text(&it["agentType"]).to_owned()))
                }
                "memory_files" => {
                    let name = |it: &Value| crucible_agent::inside(text(&it["path"]), workdir);
                    (ShareKind::Rules, list(&said["memoryFiles"], &name))
                }
                "skills" => {
                    let skills = &said["skills"]["skillFrontmatter"];
                    (ShareKind::Skills, list(skills, &|it| text(&it["name"]).to_owned()))
                }
                _ => (ShareKind::Other, Vec::new()),
            };
            let tokens = it["tokens"].as_u64().filter(|it| *it > 0)?;
            Some(Share { kind, tokens, pieces })
        })
        .collect()
}

/// The plugins that the first line of a turn names. Their id comes from where Claude Code keeps them, in a folder
/// of their marketplace: `…/plugins/cache/<marketplace>/<plugin>/…`.
fn plugins(init: &Value) -> Vec<Plugin> {
    let listed = init["plugins"].as_array().into_iter().flatten();
    let plugins = listed.filter_map(|it| {
        let name = it["name"].as_str()?.to_owned();
        let path = text(&it["path"]).replace('\\', "/");
        let parts: Vec<&str> = path.split('/').collect();
        let market = parts.windows(3).find(|it| it[0] == "cache" && it[2] == name).map(|it| it[1]);
        let id = market.map_or_else(|| name.clone(), |market| format!("{name}@{market}"));
        Some(Plugin { name, id, switched_off: false })
    });
    plugins.collect()
}

/// The MCP servers that the first line of a turn names, with the tools that belong to each.
fn servers(init: &Value) -> Vec<Server> {
    let tools: Vec<&str> = init["tools"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let listed = init["mcp_servers"].as_array().into_iter().flatten();
    let servers = listed.filter_map(|it| {
        let name = it["name"].as_str()?;
        let state = match text(&it["status"]) {
            "connected" => ServerState::Ready,
            "pending" => ServerState::Starting,
            "needs-auth" => ServerState::SignIn,
            "failed" => ServerState::Failed,
            "disabled" => ServerState::Off,
            _ => ServerState::Unknown,
        };
        let prefix = format!("mcp__{}__", in_tools(name));
        let tools = tools.iter().filter_map(|it| it.strip_prefix(&prefix)).map(str::to_owned).collect();
        let problem = it["error"].as_str().map(str::to_owned);
        Some(Server { name: name.to_owned(), state, tools, problem, switched_off: false })
    });
    servers.collect()
}

/// A server as Claude Code calls it in the names of its tools: `claude.ai Google Drive` is `claude_ai_Google_Drive`.
pub fn in_tools(server: &str) -> String {
    let plain = |it: char| if it.is_ascii_alphanumeric() || it == '-' { it } else { '_' };
    let name: String = server.chars().map(plain).collect();
    if !server.starts_with("claude.ai ") {
        return name;
    }
    // Only for those of the account it leaves out what is there twice.
    name.split('_').filter(|it| !it.is_empty()).collect::<Vec<_>>().join("_")
}

/// An MCP tool without its server, which Claude writes in front of it.
fn tool_name(name: &str) -> &str {
    name.strip_prefix("mcp__").and_then(|it| it.split_once("__")).map_or(name, |it| it.1)
}

fn notice(text: &str) -> ProviderEvent {
    ProviderEvent::Item { id: ItemId::new(), kind: ItemKind::Notice { text: text.into() } }
}

fn questions(input: &Value) -> Vec<Question> {
    let choice = |it: &Value| Choice {
        label: text(&it["label"]).into(),
        description: text(&it["description"]).into(),
    };
    let questions = input["questions"].as_array().into_iter().flatten();
    questions
        .map(|it| Question {
            header: text(&it["header"]).into(),
            text: text(&it["question"]).into(),
            multiple: it["multiSelect"] == true,
            options: it["options"].as_array().into_iter().flatten().map(choice).collect(),
        })
        .collect()
}

/// Whether Claude Code says that it does not have the session it was to continue, or the place in it.
pub fn is_lost(said: &str) -> bool {
    ["No conversation found with session ID", "No message found with message.uuid"]
        .iter()
        .any(|it| said.contains(it))
}

fn failure(line: &Value) -> String {
    let errors = line["errors"].as_array().into_iter().flatten().filter_map(Value::as_str);
    let reason = [&line["terminal_reason"], &line["subtype"]].map(text).into_iter().find(|it| !it.is_empty());
    std::iter::once(text(&line["result"]))
        // Meant for the developers of Claude Code.
        .chain(errors.filter(|it| !it.starts_with("[ede_diagnostic]")))
        .find(|it| !it.is_empty())
        .map_or_else(|| format!("Claude Code stopped: {}", reason.unwrap_or("unknown reason")), str::to_owned)
}

fn commands(response: &Value) -> Vec<Skill> {
    let commands = response["commands"].as_array().into_iter().flatten();
    let commands = commands.filter_map(|it| {
        let name = it["name"].as_str()?;
        let (detail, source) = whose(name, text(&it["description"]));
        Some(Skill { detail: detail.to_owned(), source: Some(source), ..skill(name) })
    });
    commands.collect()
}

pub fn skill(name: &str) -> Skill {
    Skill {
        name: name.to_owned(),
        detail: String::new(),
        text: format!("/{name}"),
        switched_off: false,
        source: None,
    }
}

/// Claude Code writes behind a description where the skill comes from. Those of a plugin begin with its name.
fn whose<'a>(name: &str, detail: &'a str) -> (&'a str, SkillSource) {
    let marks = [
        (" (user)", SkillSource::Personal),
        (" (project)", SkillSource::Project),
        (" (project, gitignored)", SkillSource::Project),
        (" (bundled)", SkillSource::System),
    ];
    let marked = marks.into_iter().find_map(|(mark, source)| Some((detail.strip_suffix(mark)?, source)));
    marked.unwrap_or((detail, if name.contains(':') { SkillSource::App } else { SkillSource::Other }))
}

/// The commands with the ones among them that are `skills`. Crucible has its own for what would change a session
/// without its knowledge.
fn tell_apart(commands: &[Skill], skills: &[&str]) -> Vec<Skill> {
    const OWN: [&str; 3] = ["clear", "compact", "fork"];
    let told = commands.iter().filter_map(|it| match skills.contains(&it.name.as_str()) {
        true => Some(it.clone()),
        false if OWN.contains(&it.name.as_str()) => None,
        false => Some(Skill { source: None, ..it.clone() }),
    });
    told.collect()
}

#[cfg(test)]
mod tests;
