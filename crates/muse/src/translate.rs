//! Muse's messages as provider events. Does no input or output, so recorded sessions can be replayed.

mod asks;
mod session;

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use crucible_acp::tools::text;
use crucible_agent::process::{Dialect, Step};
use crucible_agent::{Ended, Prompt, ProviderEvent, SessionSpec};
use crucible_proto::{
    Answer, Background, COMPACT, COMPACTED, Context, ItemId, ItemKind, Limit, ToolState, TurnId, Usage,
};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::tools;
pub use session::{GREETED, HELLO, hello};

/// How long it gets to end a turn that was stopped.
const PATIENCE: Duration = Duration::from_secs(20);
const DAY: u64 = 24 * 60 * 60 * 1000;

/// What an answer is about.
#[derive(Clone, Debug, PartialEq)]
enum Want {
    Hello,
    Open,
    /// One of the settings of a session that is continued.
    Setting,
    Skills,
    /// The turn with this name.
    Turn(String),
    /// A message for a running turn.
    Steer(Prompt),
    /// Nothing that matters.
    Nothing,
}

/// Something of the conversation that is shown.
struct Shown {
    id: ItemId,
    item: Value,
    /// What was written of it so far, and which part of it that belongs to.
    text: String,
    part: usize,
}

/// A turn that runs.
struct Turn {
    /// Muse's name for it. A turn that only stands for the question of a helper has none.
    native: Option<String>,
    /// Set if nobody asked for it.
    own: Option<TurnId>,
    compacts: bool,
    working: bool,
}

pub struct Translator {
    spec: SessionSpec,
    next: u64,
    asked: HashMap<u64, Want>,
    /// The session, and whether it takes messages.
    native: String,
    ready: bool,
    settings: usize,
    /// Its skills, by what the user writes to use one.
    skills: HashSet<String>,
    early: Vec<Prompt>,
    turn: Option<Turn>,
    /// Turns that Muse began and that end within the user's.
    joined: HashSet<String>,
    interrupted: bool,
    /// When the turn is over at the latest.
    ending: Option<Instant>,
    items: HashMap<String, Shown>,
    todos: Option<ItemId>,
    /// Helpers that go on after the turn that called them.
    beyond: Vec<Background>,
    helpers: HashMap<String, Value>,
    asks: HashMap<String, asks::Ask>,
    used: Usage,
    /// What the session cost by now, and what of that was said before. Unknown for one that is continued.
    cost: (Option<f64>, Option<f64>),
    context: Option<Context>,
    limits: Vec<Limit>,
}

impl Translator {
    pub fn new(spec: SessionSpec) -> Self {
        let native = spec.native.clone();
        Self {
            next: 0,
            asked: HashMap::new(),
            cost: (None, native.is_none().then_some(0.0)),
            native: native.unwrap_or_else(name),
            spec,
            ready: false,
            settings: 0,
            skills: HashSet::new(),
            early: Vec::new(),
            turn: None,
            joined: HashSet::new(),
            interrupted: false,
            ending: None,
            items: HashMap::new(),
            todos: None,
            beyond: Vec::new(),
            helpers: HashMap::new(),
            asks: HashMap::new(),
            used: Usage::default(),
            context: None,
            limits: Vec::new(),
        }
    }

    fn ask(&mut self, want: Want, method: &str, mut params: Value) -> String {
        self.next += 1;
        self.asked.insert(self.next, want);
        params["sessionId"] = self.native.as_str().into();
        if params["commandId"].is_null() {
            params["commandId"] = name().into();
        }
        format!("{}\n", json!({ "jsonrpc": "2.0", "id": self.next, "method": method, "params": params }))
    }

    /// Begins a turn, or lets it wait for the running one.
    fn begin(&mut self, prompt: &Prompt, turn: &str) -> String {
        let folder = std::fs::canonicalize(&self.spec.workdir).unwrap_or_else(|_| self.spec.workdir.clone());
        let mut params = json!({
            "commandId": turn,
            "input": self.input(prompt),
            // A session that is continued would keep its old folder.
            "workspaceRoots": [folder],
            "ifBusy": "queue",
        });
        if let Some(effort) = &self.spec.effort {
            params["reasoningEffort"] = effort.as_str().into();
        }
        self.ask(Want::Turn(turn.to_owned()), "turn/start", params)
    }

    fn input(&self, prompt: &Prompt) -> Value {
        let words = prompt.text.trim();
        let (first, rest) = words.split_once(char::is_whitespace).unwrap_or((words, ""));
        let skill = first.strip_prefix('/').filter(|it| self.skills.contains(*it));
        let said = match skill {
            Some(skill) if rest.trim().is_empty() => Some(json!({ "type": "skill", "selector": skill })),
            Some(skill) => Some(json!({ "type": "skill", "selector": skill, "arguments": rest.trim() })),
            None if words.is_empty() => None,
            None => Some(json!({ "type": "text", "text": prompt.text })),
        };
        let images = prompt.images.iter();
        let images =
            images.map(|it| json!({ "type": "image", "mediaType": it.media, "base64Data": it.data }));
        said.into_iter().chain(images).collect()
    }

    fn submit(&mut self, prompt: Prompt) -> Vec<String> {
        let native = name();
        let compacts = prompt.text.trim() == COMPACT && prompt.images.is_empty();
        self.turn = Some(Turn { native: Some(native.clone()), own: None, compacts, working: false });
        if compacts {
            return vec![self.ask(
                Want::Turn(native.clone()),
                "session/compact",
                json!({ "commandId": native }),
            )];
        }
        vec![self.begin(&prompt, &native)]
    }

    /// Whether something belongs to the running turn.
    fn mine(&self, turn: &Value) -> bool {
        let Some(running) = &self.turn else { return false };
        turn.as_str().is_none_or(|it| {
            running.native.as_deref() == Some(it) || self.joined.contains(it) || running.compacts
        })
    }

    fn work(&mut self, step: &mut Step) {
        if let Some(turn) = self.turn.as_mut().filter(|it| !it.working) {
            turn.working = true;
            step.events.extend(turn.own.map(|turn| ProviderEvent::OwnTurn { turn }));
            step.events.push(ProviderEvent::Working);
        }
    }

    fn response(&mut self, message: &Value, step: &mut Step) {
        let Some(want) = message["id"].as_u64().and_then(|it| self.asked.remove(&it)) else { return };
        let error = message["error"].is_object().then(|| {
            let said = text(&message["error"]["message"]);
            if said.is_empty() { "Muse Code refused it without a reason".to_owned() } else { said.to_owned() }
        });
        let result = &message["result"];
        match want {
            Want::Nothing => {}
            Want::Turn(native) => {
                let running = self.turn.as_ref().is_some_and(|it| it.native.as_ref() == Some(&native));
                let refused = match text(&result["status"]) {
                    "noop" => Some(text(&result["reason"]).to_owned()),
                    _ => error,
                };
                if let Some(refused) = refused.filter(|_| running) {
                    let refused =
                        if refused.is_empty() { "There is nothing to compact".into() } else { refused };
                    self.finish(Ended::Failed(refused), step);
                }
            }
            // The turn ended before it arrived, so it begins one.
            Want::Steer(prompt) => {
                if error.is_some() {
                    step.replies.push(self.begin(&prompt, &name()));
                }
            }
            _ => self.opened(&want, result, error, step),
        }
    }

    fn finish(&mut self, how: Ended, step: &mut Step) {
        let Some(turn) = self.turn.take() else { return };
        // One that failed before it began must still be seen.
        if !turn.working {
            step.events.extend(turn.own.map(|turn| ProviderEvent::OwnTurn { turn }));
        }
        self.ending = None;
        self.joined.clear();
        self.todos = None;
        let how = if self.interrupted { Ended::Stopped } else { how };
        let before = self.beyond.len();
        for (name, shown) in std::mem::take(&mut self.items) {
            let kind = text(&shown.item["kind"]);
            if kind == "reasoning" && tools::state(&shown.item) == ToolState::Running {
                let kind = ItemKind::Thinking { text: shown.text, done: true };
                step.events.push(ProviderEvent::Item { id: shown.id, kind });
                continue;
            }
            if matches!(kind, "agentMessage" | "reasoning" | "compaction") {
                continue;
            }
            let mut tool = tools::tool(&shown.item, &self.spec.workdir);
            if tool.state != ToolState::Running {
                continue;
            }
            // One without a session of its own was never begun.
            let runs = kind == "workflow" || shown.item["childSessionId"].is_string();
            tool.state = match &how {
                Ended::Finished if tools::helper(&shown.item) && runs => ToolState::Done,
                Ended::Stopped => ToolState::Cancelled,
                _ => ToolState::Failed,
            };
            if tool.state == ToolState::Done {
                self.beyond.push(Background {
                    id: name.clone(),
                    call: Some(tool.call.clone()),
                    file: None,
                    title: tool.title.clone(),
                    class: tool.class,
                    since: 0,
                });
                self.helpers.insert(name, shown.item);
            }
            step.events.push(ProviderEvent::Item { id: shown.id, kind: ItemKind::Tool(tool) });
        }
        if self.beyond.len() != before {
            step.events.push(ProviderEvent::Background(self.beyond.clone()));
        }
        // There is no turn left to show them in. One that was answered may still ask about the next part.
        let (answered, open): (HashMap<_, _>, HashMap<_, _>) =
            std::mem::take(&mut self.asks).into_iter().partition(|it| it.1.answered());
        self.asks = answered;
        for (_, ask) in open {
            step.replies.extend(ask.refuse(&self.native, "The turn is over"));
        }
        let cost = self.cost.0.zip(self.cost.1).map(|(now, before)| (now - before).max(0.0));
        if self.cost.0.is_some() {
            self.cost.1 = self.cost.0;
        }
        let used = std::mem::take(&mut self.used);
        let usage = Some(Usage {
            cost: cost.filter(|it| *it > 0.0),
            context: self.context,
            limits: self.limits.clone(),
            ..used
        });
        step.events.push(match turn.own {
            Some(turn) => ProviderEvent::OwnTurnEnded { turn, how, usage },
            None => ProviderEvent::TurnEnded { how, usage },
        });
    }

    /// A turn that nobody asked for began, for instance after a helper is through.
    fn started(&mut self, native: &str, step: &mut Step) {
        match &mut self.turn {
            Some(turn) if turn.native.as_deref() == Some(native) => {}
            Some(turn) if turn.native.is_none() => turn.native = Some(native.to_owned()),
            Some(turn) if turn.compacts => {}
            Some(_) => {
                self.joined.insert(native.to_owned());
            }
            None => self.rouse(Some(native.to_owned())),
        }
        self.work(step);
    }

    fn rouse(&mut self, native: Option<String>) {
        self.interrupted = false;
        self.turn = Some(Turn { native, own: Some(TurnId::new()), compacts: false, working: false });
    }

    fn item(&mut self, item: &Value, step: &mut Step) {
        let (name, kind) = (text(&item["itemId"]).to_owned(), text(&item["kind"]));
        if self.helpers.contains_key(&name) {
            return self.helped(&name, item, step);
        }
        let ours = self.mine(&item["turnId"]) || kind == "compaction" && self.turn.is_some();
        if matches!(kind, "userMessage" | "reminderChild") || !ours || tools::hidden(item) {
            return;
        }
        let before = self.items.get(&name).map_or(0, |it| it.item["revision"].as_u64().unwrap_or(0));
        if before > 0 && item["revision"].as_u64().unwrap_or(0) <= before {
            return;
        }
        self.work(step);
        let shown = self.items.entry(name).or_insert_with(|| Shown {
            id: ItemId::new(),
            item: Value::Null,
            text: String::new(),
            part: 0,
        });
        // Later ones leave out what did not change.
        match shown.item.as_object_mut().zip(item.as_object()) {
            Some((known, news)) => known.extend(news.clone()),
            None => shown.item = item.clone(),
        }
        let done = tools::state(&shown.item) != ToolState::Running;
        let id = shown.id;
        let kind = match kind {
            "agentMessage" | "reasoning" => {
                let parts = item["summary"].as_array().into_iter().flatten().filter_map(Value::as_str);
                let parts = parts.filter(|it| !it.is_empty()).collect::<Vec<_>>().join("\n\n");
                let whole = if parts.is_empty() { text(&item["text"]).to_owned() } else { parts };
                if !whole.is_empty() {
                    shown.text = whole;
                }
                if shown.text.is_empty() {
                    return;
                }
                let text = shown.text.clone();
                if kind == "reasoning" { ItemKind::Thinking { text, done } } else { ItemKind::Text { text } }
            }
            "compaction" => return self.compacted(id, step),
            _ => ItemKind::Tool(tools::tool(&shown.item, &self.spec.workdir)),
        };
        step.events.push(ProviderEvent::Item { id, kind });
    }

    fn compacted(&mut self, id: ItemId, step: &mut Step) {
        let Some(item) = self.items.values().find(|it| it.id == id).map(|it| it.item.clone()) else { return };
        let state = tools::state(&item);
        if state == ToolState::Running {
            return;
        }
        let good = state == ToolState::Done && matches!(text(&item["outcome"]), "" | "compacted");
        if good {
            let kind = ItemKind::Notice { text: COMPACTED.into() };
            step.events.push(ProviderEvent::Item { id, kind });
        }
        if self.turn.as_ref().is_some_and(|it| it.compacts) {
            let why =
                [&item["failureReason"], &item["reason"]].map(text).into_iter().find(|it| !it.is_empty());
            let why = why.unwrap_or("Muse Code did not compact the conversation").to_owned();
            self.finish(if good { Ended::Finished } else { Ended::Failed(why) }, step);
        }
    }

    /// A helper went on after its turn.
    fn helped(&mut self, name: &str, item: &Value, step: &mut Step) {
        if tools::state(item) != ToolState::Running {
            self.helpers.remove(name);
            self.beyond.retain(|it| it.id != name);
            step.events.push(ProviderEvent::Background(self.beyond.clone()));
        }
    }

    fn delta(&mut self, params: &Value, step: &mut Step) {
        let Some(shown) = self.items.get_mut(text(&params["itemId"])) else { return };
        let (more, field) = (text(&params["delta"]), params["field"].as_str().unwrap_or("text"));
        if more.is_empty() || tools::state(&shown.item) != ToolState::Running {
            return;
        }
        if matches!(field, "output" | "visibleOutput") {
            let so_far = format!("{}{more}", text(&shown.item["visibleOutput"]));
            shown.item["visibleOutput"] = so_far.into();
            let kind = ItemKind::Tool(tools::tool(&shown.item, &self.spec.workdir));
            return step.events.push(ProviderEvent::Item { id: shown.id, kind });
        }
        let part = field.strip_prefix("summary.").and_then(|it| it.parse().ok()).unwrap_or(0);
        if field != "text" && !field.starts_with("summary.") {
            return;
        }
        let new = shown.text.is_empty();
        let gap = if !new && part != shown.part { "\n\n" } else { "" };
        shown.part = part;
        let more = format!("{gap}{more}");
        shown.text.push_str(&more);
        step.events.push(if new {
            let kind = match text(&shown.item["kind"]) {
                "reasoning" => ItemKind::Thinking { text: more, done: false },
                _ => ItemKind::Text { text: more },
            };
            ProviderEvent::Item { id: shown.id, kind }
        } else {
            ProviderEvent::Append { id: shown.id, text: more }
        });
    }

    fn spent(&mut self, params: &Value) {
        let of = |name: &str| params["usage"][name].as_u64();
        let read = of("cacheReadTokens").or(of("cachedTokens")).unwrap_or(0);
        let written = of("cacheWriteTokens").unwrap_or(0);
        // Muse counts those as input too.
        self.used.input += of("inputTokens").unwrap_or(0).saturating_sub(read + written);
        self.used.output += of("outputTokens").unwrap_or(0);
        self.used.cache_read += read;
        self.used.cache_write += written;
        self.cost.0 = params["cumulative"]["cost"]["usd"].as_f64().or(self.cost.0);
    }

    fn limited(&mut self, params: &Value) {
        let limit = |window: &str, lasts: Option<u64>, said: &Value| {
            let used = said["usedPercent"].as_f64().map(|it| it / 100.0);
            Limit {
                window: window.into(),
                lasts,
                used,
                resets: said["resetsAtMs"].as_u64(),
                warned: false,
                reached: used.is_some_and(|it| it >= 1.0),
            }
        };
        let lasts = params["window"]["windowDurationMins"].as_u64().map(|it| it * 60_000);
        self.limits = vec![
            limit("five_hour", lasts, &params["window"]),
            limit("seven_day", Some(7 * DAY), &params["weekly"]),
        ];
    }

    fn todos(&mut self, params: &Value, step: &mut Step) {
        let entries = params["items"].as_array().into_iter().flatten();
        let entries = entries.filter(|it| it["status"] != "cancelled").map(|it| {
            let status =
                if it["status"] == "inProgress" { "in_progress".into() } else { it["status"].clone() };
            json!({ "content": it["text"], "status": status })
        });
        let kind = crucible_acp::checklist(&entries.collect());
        self.work(step);
        step.events.push(ProviderEvent::Item { id: *self.todos.get_or_insert_with(ItemId::new), kind });
    }

    fn notified(&mut self, method: &str, params: &Value, step: &mut Step) {
        // That is about the account and names no session.
        if method == "usage/changed" {
            return self.limited(params);
        }
        if text(&params["sessionId"]) != self.native {
            return;
        }
        let ours = self.mine(&params["turnId"]);
        match method {
            "view/gap" => step.fatal = Some("Muse Code lost track of what it told Crucible".into()),
            "session/viewHealthChanged" if params["health"] == "unavailable" => {
                step.fatal = Some("Muse Code cannot say any more what happens in this session".into());
            }
            "session/contextUsage" => {
                let Some(used) = params["usedTokens"].as_u64() else { return };
                let context = Context { used, size: params["windowTokens"].as_u64(), compacts: None };
                self.context = Some(context);
                step.events.push(ProviderEvent::Context(context));
            }
            "turn/started" => self.started(text(&params["turnId"]), step),
            "item/started" | "item/updated" | "item/completed" => self.item(&params["item"], step),
            "item/delta" => self.delta(params, step),
            "session/tokenUsage" => self.spent(params),
            "session/todoListChanged" if self.turn.is_some() => self.todos(params, step),
            "approval/requested" | "approval/updated" | "userInput/requested" => {
                self.requested(method, params, step);
            }
            "approval/resolved" => self.settled(text(&params["approvalId"]), step),
            "userInput/settled" => self.settled(text(&params["userInputId"]), step),
            "turn/completed" if ours => {
                let native = self.turn.as_ref().and_then(|it| it.native.as_deref());
                // One that joined ends before the user's.
                if native != params["turnId"].as_str() || self.turn.as_ref().is_some_and(|it| it.compacts) {
                    self.joined.remove(text(&params["turnId"]));
                    return;
                }
                let why = [&params["error"]["message"], &params["reason"]].map(text);
                let why = why.into_iter().find(|it| !it.is_empty()).unwrap_or("Muse Code stopped").to_owned();
                let how = match text(&params["terminal"]) {
                    "completed" => Ended::Finished,
                    "cancelled" => Ended::Stopped,
                    _ => Ended::Failed(why),
                };
                self.finish(how, step);
            }
            _ => {}
        }
    }
}

/// Muse sorts its names by time.
fn name() -> String {
    Uuid::now_v7().to_string()
}

impl Dialect for Translator {
    fn start(&mut self) -> Vec<String> {
        self.asked.insert(HELLO, Want::Hello);
        self.next = HELLO;
        vec![hello(self.brings())]
    }

    fn send(&mut self, prompt: Prompt) -> Vec<String> {
        // If it began one of its own just now, that belongs to the user's.
        let own = self.turn.take().and_then(|it| it.native);
        self.interrupted = false;
        self.ending = None;
        if !self.ready {
            self.early.push(prompt);
            return Vec::new();
        }
        let lines = self.submit(prompt);
        self.joined.extend(own);
        lines
    }

    fn steer(&mut self, prompt: Prompt) -> Vec<String> {
        if !self.ready {
            self.early.push(prompt);
            return Vec::new();
        }
        let running = self.turn.as_ref().filter(|it| !it.compacts).and_then(|it| it.native.clone());
        let Some(running) = running else {
            // The turn is over by now, or takes nothing. It begins one of its own once Muse gets to it.
            return vec![self.begin(&prompt, &name())];
        };
        let params = json!({ "expectedTurnId": running, "input": self.input(&prompt) });
        vec![self.ask(Want::Steer(prompt), "turn/steer", params)]
    }

    fn answer(&mut self, native: &str, answer: &Answer) -> Vec<String> {
        let Some(ask) = self.asks.get_mut(native) else { return Vec::new() };
        let Some((method, params)) = ask.answer(answer) else { return Vec::new() };
        vec![self.ask(Want::Nothing, method, params)]
    }

    fn interrupt(&mut self) -> Vec<String> {
        self.interrupted = true;
        let Some(turn) = self.turn.as_ref().filter(|_| self.ready) else { return Vec::new() };
        // A compaction cannot be stopped, but nobody has to wait for it.
        let patience = if turn.compacts || turn.native.is_none() { Duration::ZERO } else { PATIENCE };
        let native = turn.native.clone().filter(|_| !turn.compacts);
        self.ending = Some(Instant::now() + patience);
        // It would go on with the other ones first.
        let turns: Vec<_> = self.joined.iter().cloned().chain(native).collect();
        let stop = |turn: String| self.ask(Want::Nothing, "turn/interrupt", json!({ "turnId": turn }));
        turns.into_iter().map(stop).collect()
    }

    fn stop_background(&mut self, id: &str) -> Vec<String> {
        let Some(item) = self.helpers.get(id) else { return Vec::new() };
        let (method, key) = match text(&item["kind"]) {
            "subagent" => ("subagent/stop", "subagentId"),
            _ => ("workflow/cancel", "workflowRunId"),
        };
        let params = json!({ key: item[key] });
        vec![self.ask(Want::Nothing, method, params)]
    }

    fn read(&mut self, line: &str) -> Step {
        let mut step = Step::default();
        let Ok(message @ Value::Object(_)) = serde_json::from_str::<Value>(line) else { return step };
        let params = &message["params"];
        match (message["method"].as_str(), &message["id"]) {
            (None, _) => self.response(&message, &mut step),
            (Some(method), Value::Null) => self.notified(method, params, &mut step),
            // It only wants to know that somebody looks. The answer goes the other way.
            (Some(method @ ("approval/request" | "userInput/request")), id) => {
                step.replies.push(format!("{}\n", json!({ "jsonrpc": "2.0", "id": id, "result": {} })));
                self.notified(&format!("{method}ed"), params, &mut step);
            }
            (Some(_), id) => {
                let error = json!({ "code": -32601, "message": "Crucible does not know that" });
                step.replies.push(format!("{}\n", json!({ "jsonrpc": "2.0", "id": id, "error": error })));
            }
        }
        step
    }

    fn busy(&self) -> bool {
        !self.beyond.is_empty()
    }

    fn due(&self) -> Option<Instant> {
        self.ending
    }

    fn wake(&mut self) -> Step {
        let mut step = Step::default();
        if self.ending.is_some_and(|it| it <= Instant::now()) {
            self.finish(Ended::Stopped, &mut step);
        }
        step
    }
}

#[cfg(test)]
mod tests;
