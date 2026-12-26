//! Pi's lines as provider events. Does no input or output, so recorded sessions can be replayed.

mod asks;
mod session;

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use crucible_acp::tools::text;
use crucible_agent::process::{Dialect, Step};
use crucible_agent::{Ended, Prompt, ProviderEvent, SessionSpec};
use crucible_proto::{Answer, COMPACT, COMPACTED, Context, ItemId, ItemKind, Tool, ToolState, TurnId, Usage};
use serde_json::{Value, json};

use crate::tools;

/// How long it gets for what it does not have to do.
const PATIENCE: Duration = Duration::from_secs(3);
/// When to ask again whether it is through.
const AGAIN: Duration = Duration::from_millis(500);

/// What an answer is about.
#[derive(Clone, Debug, PartialEq)]
enum Want {
    /// The places in the session that is branched off.
    Places,
    Branch,
    State,
    Models,
    Model,
    Effort,
    Commands,
    /// Where the session is before the first turn.
    Leaf,
    /// Whether the message was added to a running turn.
    Prompt {
        added: bool,
        command: bool,
    },
    Compact,
    Stop,
    /// Whether it is through, unless something happened since.
    Idle(u32),
    /// Where the session is after the turn.
    End,
    /// Nothing that matters.
    Nothing,
}

/// A part of the answer that is still being written.
struct Writing {
    id: ItemId,
    text: String,
    thinking: bool,
}

impl Writing {
    fn kind(&self, done: bool) -> ItemKind {
        let text = self.text.clone();
        if self.thinking { ItemKind::Thinking { text, done } } else { ItemKind::Text { text } }
    }
}

pub struct Translator {
    spec: SessionSpec,
    next: u64,
    asked: HashMap<u64, Want>,
    native: Option<String>,
    /// As Pi lists them, once it did.
    models: Option<Vec<Value>>,
    /// What it uses now, by the names of the command that sets it.
    model: Value,
    effort: Option<String>,
    window: Option<u64>,
    /// The place of the session after the last turn.
    leaf: Option<String>,
    ready: bool,
    early: Vec<Prompt>,
    /// Whether the user waits for the end of a turn.
    open: bool,
    /// A turn that nobody asked for.
    own: Option<TurnId>,
    working: bool,
    /// Whether it did anything since the turn began.
    began: bool,
    /// It said that it is through.
    settled: bool,
    /// Counts what makes an answer to [`Want::Idle`] outdated.
    round: u32,
    again: Option<Instant>,
    /// When the turn is over at the latest.
    ending: Option<Instant>,
    interrupted: bool,
    /// Why the last answer of the model failed.
    failure: Option<String>,
    /// It takes no messages meanwhile.
    compacting: bool,
    held: Vec<(Prompt, bool)>,
    writing: HashMap<u64, Writing>,
    calls: HashMap<String, (ItemId, Tool)>,
    asks: HashMap<String, asks::Ask>,
    used: Usage,
    cost: f64,
    context: Option<Context>,
}

impl Translator {
    pub fn new(spec: SessionSpec) -> Self {
        Self {
            spec,
            next: 0,
            asked: HashMap::new(),
            native: None,
            models: None,
            model: Value::Null,
            effort: None,
            window: None,
            leaf: None,
            ready: false,
            early: Vec::new(),
            open: false,
            own: None,
            working: false,
            began: false,
            settled: false,
            round: 0,
            again: None,
            ending: None,
            interrupted: false,
            failure: None,
            compacting: false,
            held: Vec::new(),
            writing: HashMap::new(),
            calls: HashMap::new(),
            asks: HashMap::new(),
            used: Usage::default(),
            cost: 0.0,
            context: None,
        }
    }

    fn ask(&mut self, want: Want, mut request: Value) -> String {
        self.next += 1;
        self.asked.insert(self.next, want);
        request["id"] = format!("crucible-{}", self.next).into();
        format!("{request}\n")
    }

    fn running(&self) -> bool {
        self.open || self.own.is_some()
    }

    fn submit(&mut self, message: Prompt, added: bool) -> Vec<String> {
        if self.compacting {
            self.held.push((message, added));
            return Vec::new();
        }
        self.round += 1;
        let words = message.text.trim();
        let rest = words.strip_prefix(COMPACT).filter(|_| message.images.is_empty());
        if let Some(rest) = rest.filter(|it| it.is_empty() || it.starts_with(char::is_whitespace)) {
            let mut request = json!({ "type": "compact" });
            if !rest.trim().is_empty() {
                request["customInstructions"] = rest.trim().into();
            }
            self.compacting = true;
            return vec![self.ask(Want::Compact, request)];
        }
        let command = words.starts_with('/');
        // One sent while it works is read at the next chance, and begins a turn otherwise.
        let mut request = json!({ "type": "prompt", "message": message.text, "streamingBehavior": "steer" });
        if !message.images.is_empty() {
            let images = message.images.iter();
            let images = images.map(|it| json!({ "type": "image", "mimeType": it.media, "data": it.data }));
            request["images"] = images.collect();
        }
        vec![self.ask(Want::Prompt { added, command }, request)]
    }

    /// Asks whether it is through, which only counts if nothing happens until it answers.
    fn check(&mut self, step: &mut Step) {
        if !self.running() || self.ending.is_some() {
            return;
        }
        self.again = None;
        self.round += 1;
        let line = self.ask(Want::Idle(self.round), json!({ "type": "get_state" }));
        step.replies.push(line);
    }

    fn response(&mut self, message: &Value, step: &mut Step) {
        let id = text(&message["id"]).strip_prefix("crucible-").and_then(|it| it.parse::<u64>().ok());
        let Some(want) = id.and_then(|it| self.asked.remove(&it)) else { return };
        let data = &message["data"];
        let error = (message["success"] != true).then(|| {
            let said = text(&message["error"]);
            if said.is_empty() { "Pi refused it without a reason".to_owned() } else { said.to_owned() }
        });
        match want {
            Want::Nothing => {}
            Want::Prompt { added, command } => match error {
                // Only that message is lost, the turn goes on.
                Some(error) if added && self.began => self.notice(error, step),
                Some(error) => {
                    self.failure = Some(error);
                    self.end(step);
                }
                None => {
                    let handled =
                        data["disposition"] == "handled" || data["disposition"].is_null() && command;
                    if self.settled || handled && !self.began {
                        self.check(step);
                    }
                }
            },
            Want::Compact => {
                let waited = !self.held.is_empty();
                self.free(step);
                match error {
                    // The turn that asked for it was stopped, or has a message of its own to go on with.
                    Some(error) if waited => self.notice(error, step),
                    Some(error) if !self.interrupted => {
                        self.failure = Some(error);
                        self.end(step);
                    }
                    _ => self.check(step),
                }
            }
            Want::Stop => self.check(step),
            Want::Idle(round) => {
                if round != self.round || self.ending.is_some() {
                    return;
                }
                let waiting = self.asked.values().any(|it| matches!(it, Want::Prompt { .. } | Want::Compact));
                let busy = data["isStreaming"] == true
                    || data["isCompacting"] == true
                    || data["pendingMessageCount"].as_u64().is_some_and(|it| it > 0);
                if error.is_none() && (waiting || busy) {
                    self.again = Some(Instant::now() + AGAIN);
                    return;
                }
                self.moved(data, step);
                self.end(step);
            }
            Want::End => {
                let leaf = data["leafId"].as_str().map(str::to_owned);
                if leaf.is_some() {
                    self.leaf.clone_from(&leaf);
                }
                self.finish(leaf, step);
            }
            _ => self.opened(want, data, error, step),
        }
    }

    /// Messages may go out again.
    fn free(&mut self, step: &mut Step) {
        self.compacting = false;
        for (message, added) in std::mem::take(&mut self.held) {
            step.replies.extend(self.submit(message, added));
        }
    }

    /// The turn is over but for the place it ended at.
    fn end(&mut self, step: &mut Step) {
        if !self.running() || self.ending.is_some() {
            return;
        }
        let mut request = json!({ "type": "get_entries" });
        if let Some(leaf) = &self.leaf {
            request["since"] = leaf.as_str().into();
        }
        self.ending = Some(Instant::now() + PATIENCE);
        let line = self.ask(Want::End, request);
        step.replies.push(line);
    }

    fn finish(&mut self, leaf: Option<String>, step: &mut Step) {
        self.ending = None;
        self.again = None;
        if !self.running() {
            return;
        }
        self.close(step);
        if self.own.is_some() {
            self.work(step);
        }
        for (_, ask) in self.asks.drain() {
            step.replies.push(ask.cancel());
        }
        for (id, mut tool) in std::mem::take(&mut self.calls).into_values() {
            tool.state = if self.interrupted { ToolState::Cancelled } else { ToolState::Failed };
            step.events.push(ProviderEvent::Item { id, kind: ItemKind::Tool(tool) });
        }
        let how = match self.failure.take() {
            _ if self.interrupted => Ended::Stopped,
            Some(failure) => Ended::Failed(failure),
            None => Ended::Finished,
        };
        let cost = std::mem::take(&mut self.cost);
        let used = std::mem::take(&mut self.used);
        let usage = Some(Usage { cost: (cost > 0.0).then_some(cost), context: self.context, ..used });
        self.open = false;
        self.working = false;
        self.began = false;
        self.settled = false;
        step.events.extend(leaf.map(|at| ProviderEvent::Reached { at }));
        step.events.push(match self.own.take() {
            Some(turn) => ProviderEvent::OwnTurnEnded { turn, how, usage },
            None => ProviderEvent::TurnEnded { how, usage },
        });
    }

    fn work(&mut self, step: &mut Step) {
        if !std::mem::replace(&mut self.working, true) {
            step.events.extend(self.own.map(|turn| ProviderEvent::OwnTurn { turn }));
            step.events.push(ProviderEvent::Working);
        }
    }

    fn notice(&mut self, text: String, step: &mut Step) {
        if self.running() && !text.trim().is_empty() {
            self.work(step);
            step.events.push(ProviderEvent::Item { id: ItemId::new(), kind: ItemKind::Notice { text } });
        }
    }

    /// Ends the parts that are being written.
    fn close(&mut self, step: &mut Step) {
        for writing in std::mem::take(&mut self.writing).into_values().filter(|it| it.thinking) {
            step.events.push(ProviderEvent::Item { id: writing.id, kind: writing.kind(true) });
        }
    }

    fn write(&mut self, piece: &Value, step: &mut Step) {
        let at = piece["contentIndex"].as_u64().unwrap_or(0);
        let Some((what, phase)) = text(&piece["type"]).split_once('_') else { return };
        if !matches!(what, "text" | "thinking") {
            return;
        }
        match phase {
            // After a lost connection it begins again, and what it wrote before does not count.
            "start" => {
                if let Some(writing) = self.writing.get_mut(&at) {
                    writing.text.clear();
                    step.events.push(ProviderEvent::Item { id: writing.id, kind: writing.kind(false) });
                }
            }
            "delta" => {
                let more = text(&piece["delta"]);
                if more.is_empty() {
                    return;
                }
                if let Some(writing) = self.writing.get_mut(&at) {
                    writing.text.push_str(more);
                    step.events.push(ProviderEvent::Append { id: writing.id, text: more.into() });
                    return;
                }
                let writing = Writing { id: ItemId::new(), text: more.into(), thinking: what == "thinking" };
                step.events.push(ProviderEvent::Item { id: writing.id, kind: writing.kind(false) });
                self.writing.insert(at, writing);
            }
            "end" => {
                if let Some(mut writing) = self.writing.remove(&at) {
                    let whole = piece["content"].as_str().filter(|it| *it != writing.text).map(str::to_owned);
                    let changed = whole.is_some();
                    writing.text = whole.unwrap_or(writing.text);
                    if writing.thinking || changed {
                        step.events.push(ProviderEvent::Item { id: writing.id, kind: writing.kind(true) });
                    }
                }
            }
            _ => {}
        }
    }

    fn spent(&mut self, usage: &Value, step: &mut Step) {
        let used = usage["totalTokens"].as_u64().filter(|it| *it > 0);
        let Some(context) = used.map(|used| Context { used, size: self.window, compacts: None }) else {
            return;
        };
        if self.context.replace(context) != Some(context) {
            step.events.push(ProviderEvent::Context(context));
        }
    }

    /// A message is complete, whoever wrote it.
    fn message(&mut self, message: &Value, step: &mut Step) {
        if message["role"] == "custom" && message["display"] == true {
            return self.notice(tools::words(&message["content"]), step);
        }
        if message["role"] != "assistant" {
            return;
        }
        self.close(step);
        let usage = &message["usage"];
        let of = |name: &str| usage[name].as_u64().unwrap_or(0);
        self.used.input += of("input");
        self.used.output += of("output");
        self.used.cache_read += of("cacheRead");
        self.used.cache_write += of("cacheWrite");
        self.cost += usage["cost"]["total"].as_f64().unwrap_or(0.0);
        self.spent(usage, step);
        // It may try again, and only how the last one ended counts.
        self.failure = (message["stopReason"] == "error").then(|| {
            let said = text(&message["errorMessage"]);
            if said.is_empty() { "The model reported an error".into() } else { said.to_owned() }
        });
    }

    fn tool(&mut self, event: &Value, step: &mut Step) {
        let call = text(&event["toolCallId"]);
        let began = event["type"] == "tool_execution_start";
        if !began && !self.calls.contains_key(call) {
            return;
        }
        if began {
            self.close(step);
        }
        let (id, tool) = self.calls.entry(call.into()).or_insert_with(|| {
            let mut tool = tools::new(call, text(&event["toolName"]), &event["args"], &self.spec.workdir);
            // One that a script of another call made.
            tool.parent = event["parentToolCallId"].as_str().map(str::to_owned);
            (ItemId::new(), tool)
        });
        match text(&event["type"]) {
            "tool_execution_update" => tools::result(tool, &event["partialResult"]),
            "tool_execution_end" => {
                tools::result(tool, &event["result"]);
                tool.state = match event["isError"] == true {
                    true if self.interrupted => ToolState::Cancelled,
                    true => ToolState::Failed,
                    false => ToolState::Done,
                };
            }
            _ => {}
        }
        let (id, tool) = (*id, tool.clone());
        if tool.state != ToolState::Running {
            self.calls.remove(call);
        }
        step.events.push(ProviderEvent::Item { id, kind: ItemKind::Tool(tool) });
    }

    fn compacted(&mut self, event: &Value, step: &mut Step) {
        let result = &event["result"];
        // One the user asked for ends with the answer to that.
        if !self.asked.values().any(|it| *it == Want::Compact) {
            self.free(step);
        }
        if result.is_null() || !self.running() {
            return;
        }
        if event["willRetry"] == true {
            self.failure = None;
        }
        self.work(step);
        let kind = ItemKind::Notice { text: COMPACTED.into() };
        step.events.push(ProviderEvent::Item { id: ItemId::new(), kind });
        if let Some(used) = result["estimatedTokensAfter"].as_u64() {
            let context = Context { used, size: self.window, compacts: None };
            self.context = Some(context);
            step.events.push(ProviderEvent::Context(context));
        }
    }
}

impl Dialect for Translator {
    fn start(&mut self) -> Vec<String> {
        if self.spec.from.is_some() {
            vec![self.ask(Want::Places, json!({ "type": "get_entries" }))]
        } else {
            self.greet()
        }
    }

    fn lost(&self, said: &str) -> bool {
        (self.spec.native.is_some() || self.spec.from.is_some()) && crucible_agent::is_gone(said)
    }

    fn send(&mut self, message: Prompt) -> Vec<String> {
        // If it began one of its own just now, the rest of that belongs to the user's.
        if self.own.take().is_some() {
            self.working = false;
        }
        self.open = true;
        self.interrupted = false;
        self.failure = None;
        if !self.ready {
            self.early.push(message);
            return Vec::new();
        }
        self.submit(message, false)
    }

    fn steer(&mut self, message: Prompt) -> Vec<String> {
        if !self.ready {
            self.early.push(message);
            return Vec::new();
        }
        if !self.running() {
            // The turn is over by now. The daemon hears of the new one with the first sign of work.
            self.own = Some(TurnId::new());
            self.interrupted = false;
        }
        self.submit(message, true)
    }

    fn answer(&mut self, native: &str, answer: &Answer) -> Vec<String> {
        self.asks.remove(native).map(|it| it.answer(answer)).into_iter().collect()
    }

    fn interrupt(&mut self) -> Vec<String> {
        self.interrupted = true;
        if !self.running() || !self.ready {
            return Vec::new();
        }
        let mut lines: Vec<String> = self.asks.drain().map(|(_, ask)| ask.cancel()).collect();
        self.held.clear();
        if self.compacting {
            // That cannot be stopped. The turn ends anyway, and the next message waits.
            self.ending = Some(Instant::now());
            return lines;
        }
        // It would begin with what is waiting right after it stopped.
        lines.push(self.ask(Want::Nothing, json!({ "type": "clear_queue" })));
        lines.push(self.ask(Want::Stop, json!({ "type": "abort" })));
        lines
    }

    fn read(&mut self, line: &str) -> Step {
        let mut step = Step::default();
        let Ok(event @ Value::Object(_)) = serde_json::from_str::<Value>(line) else { return step };
        match text(&event["type"]) {
            "response" => self.response(&event, &mut step),
            "extension_ui_request" => self.dialog(&event, &mut step),
            "agent_start" => {
                if !self.running() {
                    self.own = Some(TurnId::new());
                    self.interrupted = false;
                    self.failure = None;
                }
                self.began = true;
                self.settled = false;
                self.round += 1;
                self.work(&mut step);
            }
            "agent_settled" => {
                self.settled = true;
                self.check(&mut step);
            }
            "compaction_start" => self.compacting = true,
            "compaction_end" => self.compacted(&event, &mut step),
            "auto_retry_end" if event["success"] == false => {
                self.failure = event["finalError"].as_str().map(str::to_owned).or(self.failure.take());
            }
            "extension_error" => {
                let name = text(&event["extensionPath"]).rsplit(['/', '\\']).next().unwrap_or_default();
                self.notice(format!("{name}: {}", text(&event["error"])), &mut step);
            }
            "message_end" if self.running() || event["message"]["role"] == "custom" => {
                self.message(&event["message"], &mut step);
            }
            "message_update" if self.running() => {
                self.work(&mut step);
                self.spent(&event["usage"], &mut step);
                self.write(&event["assistantMessageEvent"], &mut step);
            }
            "tool_execution_start" | "tool_execution_update" | "tool_execution_end" if self.running() => {
                self.work(&mut step);
                self.tool(&event, &mut step);
            }
            _ => {}
        }
        step
    }

    fn due(&self) -> Option<Instant> {
        let expiring = self.asks.values().filter_map(|it| it.until);
        [self.again, self.ending].into_iter().flatten().chain(expiring).min()
    }

    fn wake(&mut self) -> Step {
        let mut step = Step::default();
        let now = Instant::now();
        let over: HashSet<String> = self
            .asks
            .iter()
            .filter(|it| it.1.until.is_some_and(|it| it <= now))
            .map(|it| it.0.clone())
            .collect();
        for native in over {
            // It went on without an answer.
            step.events
                .extend(self.asks.remove(&native).map(|it| ProviderEvent::RequestClosed { id: it.id }));
        }
        if self.ending.is_some_and(|it| it <= now) {
            self.finish(None, &mut step);
        }
        if self.again.is_some_and(|it| it <= now) {
            self.check(&mut step);
        }
        step
    }
}

#[cfg(test)]
mod tests;
