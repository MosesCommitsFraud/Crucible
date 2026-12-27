//! Codex's messages as provider events. Does no input or output, so recorded sessions can be replayed.

use std::collections::{BTreeMap, HashMap, HashSet};

use crucible_agent::Crucible;
use crucible_agent::elicit::{self, Elicited};
use crucible_agent::process::{Dialect, Step};
use crucible_agent::{Ended, Prompt, ProviderEvent, SessionSpec, inside, pictures};
use crucible_proto::{
    Answer, Background, COMPACT, Choice, Context, Extra, Goal, GoalState, GoalWish, ItemId, ItemKind, Limit,
    Mode, NO_GOAL, Question, RequestId, RequestKind, ResetCredits, Retry, Server, Time, Tool, ToolClass,
    ToolState, TurnId, Usage,
};
use serde_json::{Map, Value, json};

use crate::goal;
use crate::items::{self, text};
use crate::protocol::{self, FIRST_ID, INITIALIZE, LIMITS, MODELS, SERVERS, SKILLS, THREAD};

/// A question to the user, and what Codex wants to hear.
struct Ask {
    id: RequestId,
    /// The JSON its answer has to name.
    request: Value,
    wants: Wants,
}

enum Wants {
    Decision,
    Permissions(Value),
    /// The ids of the questions.
    Answers(Vec<String>),
    Elicited(Elicited),
}

/// What was asked of Codex about the goal, while the user waits for nothing else.
enum Asked {
    /// What the goal is, before this is done to it.
    Goal(GoalWish),
    /// To drop it.
    Cleared,
    /// To change it. The message is what a turn starts with then.
    Changed(Option<Prompt>),
    /// To go on with it in the turn that has just begun.
    Goes,
    /// To rest it, because the user stopped.
    Rests,
    /// What the goal is, before the first message of a session that had one.
    Before,
}

pub struct Translator {
    spec: SessionSpec,
    next: u64,
    native: Option<String>,
    /// Messages from before the thread was there.
    early: Vec<Prompt>,
    /// Whether the user waits for the end of a turn.
    open: bool,
    /// Codex began the running turn by itself.
    own: Option<TurnId>,
    /// The running turn. Codex names it a moment after it was asked for.
    turn: Option<String>,
    starting: Option<u64>,
    interrupted: bool,
    /// Steering messages Codex has not taken yet.
    steers: HashMap<u64, Prompt>,
    /// Those it did not take, because the turn was over. They start the next one.
    late: Vec<Prompt>,
    /// The turn is over, but not all steering messages are settled.
    ended: Option<Ended>,
    /// The provider did not answer, and Codex asks it again.
    retry: Option<(ItemId, Retry)>,
    items: HashMap<String, ItemId>,
    /// Commands under way, which may outlive their turn, and the threads of agents that Codex started.
    commands: HashSet<String>,
    /// Those with the turns that they are in.
    agents: BTreeMap<String, String>,
    /// The calls that began those and what they are about, by their threads.
    spawned: HashMap<String, (String, String)>,
    /// Those that go on without the turn.
    beyond: Vec<Background>,
    /// Paths of changes, to say what a request is about.
    changes: HashMap<String, String>,
    asks: HashMap<String, Ask>,
    usage: Usage,
    /// All tokens of the thread so far, to notice a repeated report.
    total: u64,
    /// The limits of the subscription, as reported last.
    limits: Vec<Limit>,
    servers: Vec<Server>,
    goal: Option<Goal>,
    /// The goal as it was reported last. While it is being set, it goes through states nobody needs to see.
    told: Option<Goal>,
    asked: Option<(u64, Asked)>,
    /// The goal is to go on as soon as a turn runs, so that Codex does not begin one of its own before.
    starts: bool,
    /// The turn is over, but Codex begins the next one for the goal right away. For the user it is the same.
    holds: bool,
}

impl Translator {
    pub fn new(spec: SessionSpec) -> Self {
        Self {
            goal: spec.goal.clone(),
            told: spec.goal.clone(),
            asked: None,
            starts: false,
            holds: false,
            own: None,
            spec,
            next: FIRST_ID,
            native: None,
            early: Vec::new(),
            open: false,
            turn: None,
            starting: None,
            interrupted: false,
            steers: HashMap::new(),
            late: Vec::new(),
            ended: None,
            retry: None,
            items: HashMap::new(),
            commands: HashSet::new(),
            agents: BTreeMap::new(),
            spawned: HashMap::new(),
            beyond: Vec::new(),
            changes: HashMap::new(),
            limits: Vec::new(),
            servers: Vec::new(),
            asks: HashMap::new(),
            usage: Usage::default(),
            total: 0,
        }
    }

    fn id(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    fn turn(&mut self, message: &Prompt) -> String {
        let id = self.id();
        self.starting = Some(id);
        if message.text.trim() == COMPACT {
            return protocol::request(id, "thread/compact/start", &json!({ "threadId": self.native }));
        }
        let mut params = json!({
            "threadId": self.native,
            "input": protocol::input(message),
            "summary": "auto",
        });
        if let Some(effort) = &self.spec.effort {
            params["effort"] = effort.as_str().into();
        }
        if let Some(speed) = self.spec.extras.get(&Extra::Speed) {
            params["serviceTier"] = speed.as_str().into();
        }
        if !self.spec.note.is_empty() {
            params["additionalContext"] = protocol::beside(&self.spec.note);
        }
        protocol::request(id, "turn/start", &params)
    }

    fn stop(&mut self, turn: &str) -> String {
        let id = self.id();
        protocol::request(id, "turn/interrupt", &json!({ "threadId": self.native, "turnId": turn }))
    }

    fn response(&mut self, id: u64, line: &Value, step: &mut Step) {
        let error = line["error"]["message"].as_str();
        match id {
            INITIALIZE => step.fatal = error.map(str::to_owned),
            MODELS => {
                step.models = Some(protocol::models(&line["result"])).filter(|models| !models.is_empty());
            }
            // Older versions do not know the request.
            SKILLS => {
                let skills = protocol::skills(&line["result"]);
                step.events.extend((!skills.is_empty()).then_some(ProviderEvent::Skills(skills)));
            }
            // Older versions do not know the request.
            SERVERS => {
                self.servers = protocol::servers(&line["result"]);
                step.events.push(ProviderEvent::Servers(self.servers.clone()));
            }
            // Older versions, and accounts with an API key, have none.
            LIMITS => read_limits(&line["result"], &mut self.limits),
            THREAD => match (error, line["result"]["thread"]["id"].as_str()) {
                (None, Some(native)) => {
                    self.native = Some(native.into());
                    step.events.push(ProviderEvent::Session { native: native.into() });
                    if self.interrupted && self.open {
                        self.early.clear();
                        if self.active() {
                            // Codex goes on with it by itself. The turn is over once it rests.
                            let params = goal::change(Some(native), None, "paused");
                            step.replies.push(self.ask("thread/goal/set", &params, Asked::Rests));
                        } else {
                            self.finish(Ended::Stopped, step);
                        }
                    } else if self.spec.native.is_some() && self.active() {
                        // Codex goes on with it by itself, and says so before it answers this.
                        let ask = self.ask("thread/goal/get", &json!({ "threadId": native }), Asked::Before);
                        step.replies.push(ask);
                    } else {
                        self.begin(step);
                    }
                }
                _ => {
                    let continues = self.spec.native.is_some() || self.spec.from.is_some();
                    step.lost = continues && error.is_some_and(crucible_agent::is_gone);
                    step.fatal = Some(error.unwrap_or("Codex did not open a thread").into());
                }
            },
            _ if self.starting == Some(id) => {
                self.starting = None;
                match error {
                    Some(error) => self.finish(Ended::Failed(error.into()), step),
                    None => self.started(text(&line["result"]["turn"]["id"]), true, step),
                }
            }
            _ if self.asked.as_ref().is_some_and(|it| it.0 == id) => {
                if let Some((_, asked)) = self.asked.take() {
                    self.heard(asked, error, &line["result"], step);
                }
            }
            _ => {
                if let Some(message) = self.steers.remove(&id) {
                    if error.is_some() {
                        self.late.push(message);
                    }
                    self.settle(step);
                }
            }
        }
    }

    /// The messages that waited for the thread.
    fn begin(&mut self, step: &mut Step) {
        if self.early.is_empty() {
            return;
        }
        let wish = goal::wish(&self.early[0]).filter(|_| self.early.len() == 1);
        let message = Prompt::join(std::mem::take(&mut self.early));
        step.replies.push(match wish {
            Some(wish) => self.look(wish),
            None => self.turn(&message),
        });
    }

    /// Said twice: in the `answer` to the request and as a notification. A message that Codex took into a turn of its
    /// own is only named in the answer, so the notification is what counts.
    fn started(&mut self, turn: &str, answer: bool, step: &mut Step) {
        if turn.is_empty() || self.turn.as_deref() == Some(turn) || (answer && self.turn.is_some()) {
            return;
        }
        if !self.open {
            if answer {
                return;
            }
            if self.interrupted {
                step.replies.push(self.stop(turn));
                return;
            }
            let own = TurnId::new();
            self.open = true;
            self.own = Some(own);
            self.usage = Usage::default();
            step.events.push(ProviderEvent::OwnTurn { turn: own });
        }
        self.turn = Some(turn.into());
        self.holds = false;
        step.events.push(ProviderEvent::Working);
        step.events.push(ProviderEvent::Reached { at: turn.into() });
        if self.interrupted {
            self.starts = false;
            step.replies.push(self.stop(turn));
            return;
        }
        if std::mem::take(&mut self.starts) {
            step.replies.push(self.go());
            if let Some(goal) = &mut self.goal {
                goal.state = GoalState::Active;
            }
            self.tell(step);
        }
        if !self.late.is_empty() {
            let message = Prompt::join(std::mem::take(&mut self.late));
            step.replies.extend(self.steer(message));
        }
    }

    fn notification(&mut self, method: &str, params: &Value, step: &mut Step) {
        // Agents that Codex starts have threads of their own.
        if let Some(agent) = params["threadId"].as_str().filter(|it| self.native.as_deref() != Some(it)) {
            match method {
                "turn/started" => {
                    self.agents.insert(agent.into(), text(&params["turn"]["id"]).into());
                    if !self.open {
                        self.leave(step);
                    }
                }
                "turn/completed" | "thread/closed" => {
                    self.agents.remove(agent);
                    if let Some(at) = self.beyond.iter().position(|it| it.id == agent) {
                        self.beyond.remove(at);
                        step.events.push(ProviderEvent::Background(self.beyond.clone()));
                    }
                }
                "item/started" => self.done_by(agent, &params["item"], false, step),
                "item/completed" => self.done_by(agent, &params["item"], true, step),
                "serverRequest/resolved" => self.resolved(&params["requestId"], step),
                _ => {}
            }
            return;
        }
        let user = params["item"]["type"] == "userMessage";
        if method.ends_with("elta") || (method.starts_with("item/") && !user) {
            self.heard_again(step);
        }
        match method {
            "turn/started" => self.started(text(&params["turn"]["id"]), false, step),
            "thread/goal/updated" => self.know(goal::read(&params["goal"]), step),
            "thread/goal/cleared" => self.know(None, step),
            "turn/completed" => self.completed(&params["turn"], step),
            "item/started" => self.item(&params["item"], false, step),
            "item/completed" => self.item(&params["item"], true, step),
            "item/agentMessage/delta" | "item/plan/delta" | "item/commandExecution/outputDelta" => {
                let more = text(&params["delta"]);
                if let Some(id) = self.items.get(text(&params["itemId"])).filter(|_| !more.is_empty()) {
                    step.events.push(ProviderEvent::Append { id: *id, text: more.into() });
                }
            }
            "item/reasoning/summaryTextDelta" | "item/reasoning/textDelta" => {
                self.think(text(&params["itemId"]), text(&params["delta"]), step);
            }
            "item/reasoning/summaryPartAdded" if self.items.contains_key(text(&params["itemId"])) => {
                self.think(text(&params["itemId"]), "\n\n", step);
            }
            "turn/plan/updated" => {
                let id = *self.items.entry("plan".into()).or_insert_with(ItemId::new);
                step.events.push(ProviderEvent::Item { id, kind: items::plan(params) });
            }
            "thread/tokenUsage/updated" => self.count(&params["tokenUsage"], step),
            "account/rateLimits/updated" => limits(&params["rateLimits"], &mut self.limits),
            "mcpServer/startupStatus/updated" => {
                if protocol::server_state(params, &mut self.servers) {
                    step.events.push(ProviderEvent::Servers(self.servers.clone()));
                }
            }
            "serverRequest/resolved" => self.resolved(&params["requestId"], step),
            "error" if params["willRetry"] == true && self.turn.is_some() => {
                self.asks_again(&params["error"], step);
            }
            // The last one comes again with the end of the turn.
            "error" | "warning" | "configWarning" => {
                let said = [&params["error"]["message"], &params["message"], &params["summary"]];
                log::warn!("Codex: {}", said.map(text).concat());
            }
            _ => {}
        }
    }

    fn resolved(&mut self, request: &Value, step: &mut Step) {
        if let Some(ask) = self.asks.remove(&request.to_string()) {
            step.events.push(ProviderEvent::RequestClosed { id: ask.id });
        }
    }

    fn asks_again(&mut self, error: &Value, step: &mut Step) {
        let before = self.retry.take();
        let said = text(&error["message"]);
        // Such as "Reconnecting... 2/5". Once it waits for the network, it goes on without an end.
        let counted = said.split(|it: char| !it.is_ascii_digit() && it != '/').find_map(|it| {
            let (attempt, most) = it.split_once('/')?;
            Some((attempt.parse::<u32>().ok()?, most.parse::<u32>().ok()?))
        });
        let counted = counted.filter(|(attempt, most)| *attempt > 0 && *most > 0);
        let next = before.as_ref().map_or(1, |it| it.1.attempt.saturating_add(1));
        let more = text(&error["additionalDetails"]).trim();
        let info = &error["codexErrorInfo"];
        let limits = ["usageLimitExceeded", "rateLimitExceeded"];
        let status = info.as_object().and_then(|it| it.values().next()?["httpStatusCode"].as_u64());
        let retry = Retry {
            attempt: counted.map_or(next, |it| it.0),
            most: counted.map(|it| it.1),
            wait: None,
            why: if more.is_empty() { said } else { more }.to_owned(),
            limited: limits.contains(&text(info)) || status == Some(429),
            state: ToolState::Running,
        };
        let id = before.map_or_else(ItemId::new, |it| it.0);
        step.events.push(ProviderEvent::Item { id, kind: ItemKind::Retry(retry.clone()) });
        self.retry = Some((id, retry));
    }

    /// The provider answers again.
    fn heard_again(&mut self, step: &mut Step) {
        if let Some((id, retry)) = self.retry.take() {
            let kind = ItemKind::Retry(Retry { state: ToolState::Done, ..retry });
            step.events.push(ProviderEvent::Item { id, kind });
        }
    }

    /// Has no item while it is empty: Codex may think without showing it.
    fn think(&mut self, native: &str, more: &str, step: &mut Step) {
        if more.is_empty() {
            return;
        }
        step.events.push(match self.items.get(native) {
            Some(id) => ProviderEvent::Append { id: *id, text: more.into() },
            None => {
                let id = ItemId::new();
                self.items.insert(native.into(), id);
                ProviderEvent::Item { id, kind: ItemKind::Thinking { text: more.into(), done: false } }
            }
        });
    }

    /// What an agent did or said that Codex started.
    fn done_by(&mut self, agent: &str, item: &Value, done: bool, step: &mut Step) {
        self.remember_agents(item);
        let Some((call, _)) = self.spawned.get(agent) else { return };
        for (index, kind) in items::kinds(item, &self.spec.workdir, done).into_iter().enumerate() {
            let kind = match kind {
                ItemKind::Tool(tool) => ItemKind::Tool(Tool { parent: Some(call.clone()), ..tool }),
                ItemKind::Text { text } if done && !text.trim().is_empty() => {
                    ItemKind::Said { text, parent: call.clone() }
                }
                _ => continue,
            };
            let key = format!("{agent}/{}/{index}", text(&item["id"]));
            let id = *self.items.entry(key).or_insert_with(ItemId::new);
            step.events.push(ProviderEvent::Item { id, kind });
        }
    }

    fn remember_agents(&mut self, item: &Value) {
        if item["type"] != "collabAgentToolCall" || item["tool"] != "spawnAgent" {
            return;
        }
        let threads = item["receiverThreadIds"].as_array().into_iter().flatten().filter_map(Value::as_str);
        let task = text(&item["prompt"]).lines().next().unwrap_or_default();
        let call = (text(&item["id"]).to_owned(), task.to_owned());
        self.spawned.extend(threads.map(|it| (it.to_owned(), call.clone())));
    }

    /// Agents that still work go on without the turn.
    fn leave(&mut self, step: &mut Step) {
        let before = self.beyond.len();
        for agent in self.agents.keys() {
            let Some((call, title)) = self.spawned.get(agent) else { continue };
            if self.beyond.iter().all(|it| it.id != *agent) {
                self.beyond.push(Background {
                    id: agent.clone(),
                    call: Some(call.clone()),
                    file: None,
                    title: title.clone(),
                    class: ToolClass::Task,
                    since: 0,
                });
            }
        }
        if self.beyond.len() != before {
            step.events.push(ProviderEvent::Background(self.beyond.clone()));
        }
    }

    fn item(&mut self, item: &Value, done: bool, step: &mut Step) {
        self.remember_agents(item);
        let native = text(&item["id"]);
        let kinds = items::kinds(item, &self.spec.workdir, done);
        if done {
            self.commands.remove(native);
        } else if item["type"] == "commandExecution" {
            self.commands.insert(native.into());
        }
        if item["type"] == "fileChange" {
            let titles = kinds.iter().filter_map(|it| match it {
                ItemKind::Tool(tool) => Some(tool.title.as_str()),
                _ => None,
            });
            self.changes.insert(native.into(), titles.collect::<Vec<_>>().join(", "));
        }
        let all = pictures(&item["result"]["content"]);
        if done && !all.is_empty() {
            step.events.push(ProviderEvent::Pictures { call: native.into(), all });
        }
        for (index, kind) in kinds.into_iter().enumerate() {
            let key = if index == 0 { native.to_owned() } else { format!("{native}/{index}") };
            let id = *self.items.entry(key).or_insert_with(ItemId::new);
            step.events.push(ProviderEvent::Item { id, kind });
        }
    }

    fn completed(&mut self, turn: &Value, step: &mut Step) {
        if self.turn.as_deref() != turn["id"].as_str() {
            return;
        }
        self.turn = None;
        self.ended = Some(match text(&turn["status"]) {
            "interrupted" => Ended::Stopped,
            "failed" => Ended::Failed(failure(&turn["error"])),
            _ => Ended::Finished,
        });
        self.settle(step);
    }

    /// The turn goes on until Codex has taken every steering message.
    fn settle(&mut self, step: &mut Step) {
        if !self.steers.is_empty() {
            return;
        }
        match self.ended.take() {
            Some(Ended::Finished) if !self.late.is_empty() => {
                let message = Prompt::join(std::mem::take(&mut self.late));
                step.replies.push(self.turn(&message));
            }
            // Codex goes on in a moment.
            Some(Ended::Finished) if self.active() => self.holds = true,
            Some(how) => self.finish(how, step),
            None => {}
        }
    }

    fn finish(&mut self, how: Ended, step: &mut Step) {
        self.open = false;
        self.turn = None;
        self.ended = None;
        // What a stop does to the goal is still to be heard.
        self.asked.take_if(|it| !matches!(it.1, Asked::Rests));
        (self.starts, self.holds) = (false, false);
        self.tell(step);
        self.late.clear();
        // The daemon closes one that is still open.
        self.retry = None;
        self.leave(step);
        let agents = &self.agents;
        self.items.retain(|it, _| it.split_once('/').is_some_and(|it| agents.contains_key(it.0)));
        self.changes.clear();
        // What goes on in the background may still wait for an answer.
        if self.beyond.is_empty() || !matches!(how, Ended::Finished) {
            self.asks.clear();
        }
        self.usage.limits = self.limits.clone();
        let usage = Some(std::mem::take(&mut self.usage));
        step.events.push(match self.own.take() {
            Some(turn) => ProviderEvent::OwnTurnEnded { turn, how, usage },
            None => ProviderEvent::TurnEnded { how, usage },
        });
    }

    /// Whether Codex works toward a goal, and so goes on after its turn.
    fn active(&self) -> bool {
        self.goal.as_ref().is_some_and(|it| it.state == GoalState::Active)
    }

    fn ask(&mut self, method: &str, params: &Value, asked: Asked) -> String {
        let id = self.id();
        self.asked = Some((id, asked));
        protocol::request(id, method, params)
    }

    /// Does something to the goal. What it is has to be known first.
    fn look(&mut self, wish: GoalWish) -> String {
        self.ask("thread/goal/get", &json!({ "threadId": self.native }), Asked::Goal(wish))
    }

    fn know(&mut self, goal: Option<Goal>, step: &mut Step) {
        self.goal = goal;
        // Between the change and the turn it is not what the user asked for yet.
        if self.starts || matches!(self.asked, Some((_, Asked::Changed(Some(_)) | Asked::Goes))) {
            return;
        }
        self.tell(step);
        if self.holds && !self.active() {
            let how = if self.interrupted { Ended::Stopped } else { Ended::Finished };
            self.finish(how, step);
        }
    }

    fn tell(&mut self, step: &mut Step) {
        if self.goal != self.told {
            self.told.clone_from(&self.goal);
            step.events.push(ProviderEvent::Goal(self.goal.clone()));
        }
    }

    /// Ends the turn that a wish began, unless Codex works on something in it.
    fn answered(&mut self, said: Option<String>, step: &mut Step) {
        if let Some(text) = said {
            let id = ItemId::new();
            step.events.push(ProviderEvent::Item { id, kind: ItemKind::Notice { text } });
        }
        if self.open && self.turn.is_none() && !self.holds {
            let how = if self.interrupted { Ended::Stopped } else { Ended::Finished };
            self.finish(how, step);
        }
    }

    fn heard(&mut self, asked: Asked, error: Option<&str>, result: &Value, step: &mut Step) {
        if let Some(error) = error {
            match asked {
                // It is asked again with the next message.
                Asked::Before => self.begin(step),
                Asked::Goes | Asked::Rests => {
                    log::warn!("Codex: the goal: {error}");
                    if let Some(goal) = &mut self.goal {
                        goal.state = GoalState::Paused;
                    }
                    self.rest(self.goal.clone(), step);
                }
                _ if self.turn.is_some() => self.answered(Some(error.to_owned()), step),
                _ => self.finish(Ended::Failed(error.to_owned()), step),
            }
            return;
        }
        match asked {
            Asked::Before => {
                self.know(goal::read(&result["goal"]), step);
                if self.interrupted {
                    self.early.clear();
                }
                if self.interrupted && self.turn.is_none() {
                    self.finish(Ended::Stopped, step);
                } else if self.turn.is_none() {
                    self.begin(step);
                } else if !self.early.is_empty() {
                    let message = Prompt::join(std::mem::take(&mut self.early));
                    step.replies.extend(self.steer(message));
                }
            }
            Asked::Goal(wish) => {
                self.know(goal::read(&result["goal"]), step);
                if self.interrupted && self.turn.is_none() {
                    return self.finish(Ended::Stopped, step);
                }
                self.fulfil(wish, step);
            }
            Asked::Cleared => {
                self.know(None, step);
                let said = (result["cleared"] == false).then(|| NO_GOAL.to_owned());
                self.answered(said, step);
            }
            Asked::Changed(message) => {
                self.goal = goal::read(&result["goal"]);
                match message {
                    _ if self.interrupted && self.turn.is_none() => self.finish(Ended::Stopped, step),
                    // Codex was faster with a turn of its own.
                    Some(message) if self.turn.is_some() => {
                        step.replies.extend(self.steer(message));
                        step.replies.push(self.go());
                    }
                    Some(message) => {
                        (self.starts, self.holds) = (true, false);
                        step.replies.push(self.turn(&message));
                    }
                    None => {
                        self.tell(step);
                        self.answered(None, step);
                    }
                }
            }
            Asked::Goes | Asked::Rests => self.rest(goal::read(&result["goal"]), step),
        }
    }

    /// What became of the goal after it was to go on or to rest. A stop may have waited for nothing else.
    fn rest(&mut self, goal: Option<Goal>, step: &mut Step) {
        self.know(goal, step);
        if self.open && self.interrupted && self.turn.is_none() && self.starting.is_none() {
            self.finish(Ended::Stopped, step);
        }
    }

    fn go(&mut self) -> String {
        let params = goal::change(self.native.as_deref(), None, "active");
        self.ask("thread/goal/set", &params, Asked::Goes)
    }

    /// The goal is known now.
    fn fulfil(&mut self, wish: GoalWish, step: &mut Step) {
        let native = self.native.clone();
        let native = native.as_deref();
        let runs = self.turn.is_some();
        match (wish, self.goal.clone()) {
            (GoalWish::Show, Some(goal)) => self.answered(Some(goal::describe(&goal)), step),
            (GoalWish::Show | GoalWish::Pause | GoalWish::Resume, None) => {
                self.answered(Some(NO_GOAL.to_owned()), step);
            }
            (GoalWish::Clear, _) => {
                let clear = json!({ "threadId": native, "origin": "user" });
                step.replies.push(self.ask("thread/goal/clear", &clear, Asked::Cleared));
            }
            (GoalWish::Pause, Some(_)) => {
                let params = goal::change(native, None, "paused");
                step.replies.push(self.ask("thread/goal/set", &params, Asked::Changed(None)));
            }
            // The turn that runs already is followed by the next one.
            (GoalWish::Resume, Some(_)) if runs => {
                let params = goal::change(native, None, "active");
                step.replies.push(self.ask("thread/goal/set", &params, Asked::Changed(None)));
            }
            (GoalWish::Resume, Some(_)) => {
                (self.starts, self.holds) = (true, false);
                step.replies.push(self.turn(&Prompt::default()));
            }
            (GoalWish::Set(objective), known) => {
                if let Some(why) = goal::refused(&objective) {
                    return match runs {
                        true => self.answered(Some(why), step),
                        false => self.finish(Ended::Failed(why), step),
                    };
                }
                if known.is_some() {
                    // Else what the last one took would count for this one.
                    let clear = json!({ "threadId": native, "origin": "user" });
                    let id = self.id();
                    step.replies.push(protocol::request(id, "thread/goal/clear", &clear));
                }
                let message: Prompt = goal::starts(&objective).as_str().into();
                let state = if runs { "active" } else { "paused" };
                let params = goal::change(native, Some(&objective), state);
                let then = (!runs).then(|| message.clone());
                step.replies.push(self.ask("thread/goal/set", &params, Asked::Changed(then)));
                if runs {
                    step.replies.extend(self.steer(message));
                }
            }
        }
    }

    fn count(&mut self, report: &Value, step: &mut Step) {
        let total = report["total"]["totalTokens"].as_u64().unwrap_or(0);
        if total == self.total {
            return;
        }
        self.total = total;
        let used = |key: &str| report["last"][key].as_u64().unwrap_or(0);
        let (read, written) = (used("cachedInputTokens"), used("cacheWriteInputTokens"));
        // Codex counts cached tokens as input too.
        self.usage.input += used("inputTokens").saturating_sub(read + written);
        self.usage.output += used("outputTokens");
        self.usage.thinking += used("reasoningOutputTokens").min(used("outputTokens"));
        self.usage.cache_read += read;
        self.usage.cache_write += written;
        let size = report["modelContextWindow"].as_u64().filter(|it| *it > 0);
        let context = Context { used: used("totalTokens"), size, compacts: None };
        self.usage.context = Some(context);
        step.events.push(ProviderEvent::Context(context));
    }

    fn request(&mut self, method: &str, line: &Value, step: &mut Step) {
        let (request, params) = (&line["id"], &line["params"]);
        let permission = |tool: &str, class, title: String| RequestKind::Permission {
            tool: tool.into(),
            class,
            title,
            input: params.clone(),
            lasting: true,
            always: None,
        };
        let reason = text(&params["reason"]);
        let (kind, wants) = match method {
            "item/commandExecution/requestApproval" => {
                let network = text(&params["networkApprovalContext"]["host"]);
                let title = match (text(&params["command"]), network) {
                    ("", "") => reason.to_owned(),
                    ("", host) => host.to_owned(),
                    (command, _) => items::shell(command),
                };
                (permission("Shell", ToolClass::Command, title), Wants::Decision)
            }
            "item/fileChange/requestApproval" => {
                let known = self.changes.get(text(&params["itemId"])).filter(|it| !it.is_empty());
                let title = match (known, text(&params["grantRoot"])) {
                    (Some(paths), _) => paths.clone(),
                    (None, "") => reason.to_owned(),
                    (None, folder) => inside(folder, &self.spec.workdir),
                };
                (permission("Edit", ToolClass::Edit, title), Wants::Decision)
            }
            "item/permissions/requestApproval" => {
                let title = if reason.is_empty() { params["permissions"].to_string() } else { reason.into() };
                let wants = Wants::Permissions(params["permissions"].clone());
                (permission("Permissions", ToolClass::Other, title), wants)
            }
            "item/tool/requestUserInput" => {
                let asked = || params["questions"].as_array().into_iter().flatten();
                let ids = asked().map(|it| text(&it["id"]).to_owned()).collect();
                (RequestKind::Question { questions: asked().map(question).collect() }, Wants::Answers(ids))
            }
            // Also how Codex asks whether a tool of a server may run. Nobody would see it while nothing goes on.
            "mcpServer/elicitation/request" => {
                let asked = elicit::request(app(params), params);
                let asked = asked.filter(|_| self.open || !self.beyond.is_empty());
                let Some((mut kind, asked)) = asked else {
                    step.replies.push(protocol::reply(request, &elicit::unseen()));
                    return;
                };
                if self.spec.mode == Mode::Full && asked.is_permission() {
                    step.replies.push(protocol::reply(request, &asked.reply(&Answer::Allow)));
                    return;
                }
                if let RequestKind::Permission { always, .. } = &mut kind {
                    *always = own_tool(params).filter(|_| self.spec.crucible.is_some());
                }
                (kind, Wants::Elicited(asked))
            }
            _ => {
                step.replies.push(protocol::unsupported(request, method));
                return;
            }
        };
        let id = RequestId::new();
        let native = request.to_string();
        self.asks.insert(native.clone(), Ask { id, request: request.clone(), wants });
        step.events.push(ProviderEvent::RequestOpened { id, native, kind });
    }
}

impl Dialect for Translator {
    fn busy(&self) -> bool {
        !self.commands.is_empty() || !self.agents.is_empty()
    }

    fn stop_background(&mut self, agent: &str) -> Vec<String> {
        let Some(turn) = self.agents.get(agent).cloned() else { return Vec::new() };
        let id = self.id();
        vec![protocol::request(id, "turn/interrupt", &json!({ "threadId": agent, "turnId": turn }))]
    }

    fn start(&mut self) -> Vec<String> {
        let mut lines = protocol::greeting();
        lines.push(protocol::list_skills(&self.spec));
        lines.push(protocol::read_limits());
        lines.push(protocol::list_servers());
        lines.push(protocol::thread(&self.spec));
        lines
    }

    fn send(&mut self, message: Prompt) -> Vec<String> {
        self.open = true;
        self.interrupted = false;
        self.usage = Usage::default();
        if self.native.is_none() {
            self.early.push(message);
            return Vec::new();
        }
        // Codex went on by itself a moment before. The message goes into what it does there.
        if self.own.take().is_some() && self.turn.is_some() {
            return self.steer(message);
        }
        self.holds = false;
        if let Some(wish) = goal::wish(&message) {
            return vec![self.look(wish)];
        }
        vec![self.turn(&message)]
    }

    fn steer(&mut self, message: Prompt) -> Vec<String> {
        if self.native.is_none() {
            self.early.push(message);
            return Vec::new();
        }
        if let Some(wish) = goal::wish(&message).filter(|_| self.turn.is_some() || self.holds) {
            return vec![self.look(wish)];
        }
        if self.holds {
            // It need not wait for what Codex begins next.
            self.holds = false;
            return vec![self.turn(&message)];
        }
        let Some(turn) = self.turn.clone() else {
            self.late.push(message);
            return Vec::new();
        };
        let id = self.id();
        let params =
            json!({ "threadId": self.native, "expectedTurnId": turn, "input": protocol::input(&message) });
        self.steers.insert(id, message);
        vec![protocol::request(id, "turn/steer", &params)]
    }

    fn answer(&mut self, native: &str, answer: &Answer) -> Vec<String> {
        let Some(ask) = self.asks.remove(native) else {
            // The daemon refuses what comes after a stop, without having shown it to anyone.
            return Vec::new();
        };
        let result = match (ask.wants, answer) {
            (Wants::Decision, Answer::Allow) => json!({ "decision": "accept" }),
            (Wants::Decision, Answer::AllowSession) => json!({ "decision": "acceptForSession" }),
            (Wants::Decision, _) => json!({ "decision": "decline" }),
            (Wants::Permissions(asked), Answer::Allow) => json!({ "permissions": asked, "scope": "turn" }),
            (Wants::Permissions(asked), Answer::AllowSession) => {
                json!({ "permissions": asked, "scope": "session" })
            }
            (Wants::Permissions(_), _) => json!({ "permissions": {} }),
            (Wants::Answers(ids), Answer::Choices { choices }) => {
                let answers: Map<String, Value> = ids
                    .into_iter()
                    .zip(choices)
                    .map(|(id, chosen)| (id, json!({ "answers": chosen })))
                    .collect();
                json!({ "answers": answers })
            }
            (Wants::Answers(_), _) => json!({ "answers": {} }),
            // Codex remembers a no, which a stop is not.
            (Wants::Elicited(_), _) if self.interrupted => elicit::unseen(),
            (Wants::Elicited(asked), answer) => asked.reply(answer),
        };
        let mut lines = vec![protocol::reply(&ask.request, &result)];
        // Codex has no place for a reason in its answer.
        if let Answer::Deny { reason } = answer
            && !reason.trim().is_empty()
        {
            lines.extend(self.steer(reason.as_str().into()));
        }
        lines
    }

    fn interrupt(&mut self) -> Vec<String> {
        self.interrupted = true;
        self.steers.clear();
        self.late.clear();
        let mut lines = Vec::new();
        if self.active() && self.native.is_some() {
            // Before the turn ends, else Codex begins the next one.
            let params = goal::change(self.native.as_deref(), None, "paused");
            lines.push(self.ask("thread/goal/set", &params, Asked::Rests));
        }
        // Without one, as soon as it is known.
        let turn = self.turn.clone();
        lines.extend(turn.map(|it| self.stop(&it)));
        lines
    }

    fn read(&mut self, line: &str) -> Step {
        let mut step = Step::default();
        let Ok(line @ Value::Object(_)) = serde_json::from_str::<Value>(line) else { return step };
        match (line["method"].as_str(), line.get("id")) {
            (Some(method), Some(_)) => self.request(method, &line, &mut step),
            (Some(method), None) => self.notification(method, &line["params"], &mut step),
            (None, Some(id)) => {
                if let Some(id) = id.as_u64() {
                    self.response(id, &line, &mut step);
                }
            }
            (None, None) => {}
        }
        step
    }
}

/// Who asks: the app that is behind a server of Codex's own, else the server.
/// The tool of Crucible this is about, if Codex offers to remember it.
fn own_tool(params: &Value) -> Option<String> {
    let meta = &params["_meta"];
    let asks = params["serverName"] == Crucible::NAME && meta["codex_approval_kind"] == "mcp_tool_call";
    let lasts = meta["persist"].as_array().into_iter().flatten().any(|it| it == "always");
    let tool = text(&meta["tool_name"]);
    let fits = !tool.is_empty()
        && tool.len() <= 128
        && tool.chars().all(|it| it.is_ascii_alphanumeric() || it == '_' || it == '-');
    (asks && lasts && fits).then(|| tool.to_owned())
}

fn app(params: &Value) -> &str {
    let meta = &params["_meta"];
    let names =
        [&meta["app_name"], &meta["tool_params"]["app_name"], &meta["connector_name"], &params["serverName"]];
    names.into_iter().map(text).find(|it| !it.is_empty()).unwrap_or("MCP")
}

fn question(it: &Value) -> Question {
    let choice = |it: &Value| Choice {
        label: text(&it["label"]).into(),
        description: text(&it["description"]).into(),
    };
    Question {
        header: text(&it["header"]).into(),
        text: text(&it["question"]).into(),
        multiple: false,
        options: it["options"].as_array().into_iter().flatten().map(choice).collect(),
    }
}

fn failure(error: &Value) -> String {
    match (text(&error["message"]), text(&error["additionalDetails"])) {
        ("", "") => "Codex stopped for an unknown reason".into(),
        (message, "") => message.into(),
        (message, details) => format!("{message}\n{details}"),
    }
}

#[cfg(test)]
mod tests;

/// Takes in the answer to [`protocol::read_limits`]: every bucket where it lists them all, else the one it has always
/// named.
pub(crate) fn read_limits(result: &Value, into: &mut Vec<Limit>) {
    match result["rateLimitsByLimitId"].as_object().filter(|it| !it.is_empty()) {
        Some(buckets) => buckets.values().for_each(|it| limits(it, into)),
        None => limits(&result["rateLimits"], into),
    }
}

/// The credits that start the limits over, from the answer to [`protocol::read_limits_and_credits`].
pub(crate) fn read_credits(result: &Value) -> Option<ResetCredits> {
    let said = &result["rateLimitResetCredits"];
    let left = said["availableCount"].as_i64()?.max(0);
    let credits = said["credits"].as_array().into_iter().flatten().filter(|it| it["status"] == "available");
    let expires = credits.filter_map(|it| moment(&it["expiresAt"])).min();
    Some(ResetCredits { left: u32::try_from(left).unwrap_or(u32::MAX), expires })
}

/// Codex writes times in seconds; milliseconds would be a thousand times larger.
fn moment(said: &Value) -> Option<Time> {
    let at = said.as_u64().filter(|it| *it > 0)?;
    Some(if at < 100_000_000_000 { at * 1000 } else { at })
}

/// Takes in what Codex says about the windows of the subscription: a first and a second one, each with how much is
/// used, how long it lasts and when it starts over. A report leaves out what did not change, so a window keeps it.
/// Another bucket than the usual one, for a model of its own, is named after it.
fn limits(snapshot: &Value, into: &mut Vec<Limit>) {
    const MINUTE: Time = 60 * 1000;
    let bucket = snapshot["limitId"].as_str().filter(|it| !it.is_empty() && *it != "codex");
    for window in [&snapshot["primary"], &snapshot["secondary"]] {
        let Some(percent) = window["usedPercent"].as_f64().filter(|it| it.is_finite() && *it >= 0.0) else {
            continue;
        };
        let lasts = window["windowDurationMins"].as_u64().filter(|it| *it > 0).map(|it| it * MINUTE);
        let name = match lasts.map(|it| it / MINUTE) {
            Some(300) => "five_hour".to_owned(),
            Some(10_080) => "seven_day".to_owned(),
            Some(minutes) => format!("{minutes}_minutes"),
            None => continue,
        };
        let name = match bucket {
            Some(bucket) => format!("{name}_{bucket}"),
            None => name,
        };
        let resets = moment(&window["resetsAt"]);
        let used = percent / 100.0;
        let limit =
            Limit { window: name, lasts, used: Some(used), resets, warned: false, reached: used >= 1.0 };
        match into.iter_mut().find(|it| it.window == limit.window) {
            Some(known) => {
                let resets = limit.resets.or(known.resets);
                *known = Limit { resets, ..limit };
            }
            None => into.push(limit),
        }
    }
}
