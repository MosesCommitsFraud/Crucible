//! What a conversation says about its state: what is still to do, and who else works on it.

use crucible_kit::{Dots, Texts};
use crucible_proto::{
    Context, Conversation, Item, ItemId, ItemKind, Time, Tool, ToolClass, ToolState, Turn, TurnId, TurnState,
};
use serde_json::Value;

use crate::Chat;
use crate::steps::{dots, live_label};

/// What Claude Code answers at once to the call of a subagent that goes on in the background. It is meant for the
/// model alone.
const LAUNCHED: &str = "Async agent launched successfully.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Open,
    Current,
    Done,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Todo<'a> {
    pub mark: Mark,
    pub text: &'a str,
}

/// What a turn did to files, as far as its tools say so.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Changed<'a> {
    /// Each once, as the tools call them.
    pub files: Vec<&'a str>,
    pub added: usize,
    pub removed: usize,
}

/// A subagent of the last turn.
#[derive(Debug, PartialEq, Eq)]
pub struct Agent<'a> {
    pub item: ItemId,
    pub call: &'a str,
    pub task: &'a str,
    pub state: ToolState,
    /// The last thing it did.
    pub step: Option<&'a str>,
    /// What it does right now. Between two steps it thinks.
    pub does: Dots,
    /// What it was asked to work with, if that was said.
    pub model: Option<&'a str>,
    pub effort: Option<&'a str>,
    /// How long it has worked, or did.
    pub took: Option<Time>,
}

impl Agent<'_> {
    /// It works in the background, though its call was answered long ago.
    pub fn goes_on(&mut self, since: Option<Time>, now: Time) {
        self.state = ToolState::Running;
        self.took = since.filter(|it| *it > 0).map(|it| now.saturating_sub(it)).or(self.took);
    }
}

/// What a subagent came back with, as far as its call says so.
pub(crate) fn came_back(tool: &Tool) -> &str {
    let said = tool.output.trim();
    if is_launched(tool) { "" } else { said }
}

fn is_launched(tool: &Tool) -> bool {
    tool.class == ToolClass::Task && tool.output.trim_start().starts_with(LAUNCHED)
}

impl Chat {
    /// Whether the agent has changed a file itself in this conversation.
    pub fn has_edited(&self) -> bool {
        let edits = |it: &Item| matches!(&it.kind, ItemKind::Tool(tool) if tool.class == ToolClass::Edit && tool.state == ToolState::Done);
        self.conversation.as_ref().is_some_and(|it| it.1.items.iter().any(edits))
    }

    /// What the agent changed itself, as its tools call the files, the last first.
    pub fn edited(&self) -> impl Iterator<Item = &str> {
        let items = self.conversation.as_ref().map(|it| &it.1.items);
        items.into_iter().flat_map(|it| it.iter().rev()).filter_map(|it| match &it.kind {
            ItemKind::Tool(tool) if tool.class == ToolClass::Edit && tool.state == ToolState::Done => {
                Some(tool.title.as_str())
            }
            _ => None,
        })
    }

    /// The same for one turn, with how many lines that were.
    pub fn changed_in(&self, turn: TurnId) -> Changed<'_> {
        let mut changed = Changed::default();
        // What a subagent did in the background may stand behind later turns.
        for item in self.items().iter().rev().filter(|it| it.turn == turn) {
            let ItemKind::Tool(tool) = &item.kind else { continue };
            if tool.class != ToolClass::Edit || tool.state != ToolState::Done {
                continue;
            }
            if !changed.files.contains(&tool.title.as_str()) {
                changed.files.push(&tool.title);
            }
            for file in self.diff(item.id).files() {
                changed.added += file.additions();
                changed.removed += file.deletions();
            }
        }
        changed
    }

    /// What the shell runs right now.
    pub fn running_command(&self) -> Option<&str> {
        self.items().iter().rev().find_map(|it| match &it.kind {
            ItemKind::Tool(tool) if tool.class == ToolClass::Command && tool.state == ToolState::Running => {
                Some(tool.input["command"].as_str().unwrap_or(&tool.title))
            }
            _ => None,
        })
    }

    /// The agent's list of things to do as it is now. Empty once everything was done in an earlier turn.
    pub fn todos(&self) -> Vec<Todo<'_>> {
        let found = self.items().iter().rev().find_map(|item| match &item.kind {
            ItemKind::Tool(tool) if tool.class == ToolClass::Todo && tool.parent.is_none() => {
                let todos: Vec<_> = tool.output.lines().filter_map(todo).collect();
                (!todos.is_empty()).then_some((item.turn, todos))
            }
            _ => None,
        });
        let last = self.conversation.as_ref().and_then(|it| it.1.turns.last()).map(|it| it.id);
        found
            .filter(|(turn, todos)| Some(*turn) == last || todos.iter().any(|it| it.mark != Mark::Done))
            .map(|it| it.1)
            .unwrap_or_default()
    }

    /// What the agent does right now, once that has taken `least` milliseconds. Most steps are over too soon to be read.
    pub fn lasting(&self, texts: &Texts, now: Time, least: Time) -> Option<(Dots, String)> {
        let running = |it: &Item| match &it.kind {
            ItemKind::Tool(tool) if tool.state == ToolState::Running && tool.parent.is_none() => {
                Some(tool.class)
            }
            _ => None,
        };
        let (item, class) = self.items().iter().rev().find_map(|it| Some((it, running(it)?)))?;
        let since = item.started.or_else(|| item.id.made())?;
        (now.saturating_sub(since) >= least).then(|| (dots(class), live_label(self, texts, item.id)))
    }

    /// How full the model's memory was when that was last known.
    pub fn context(&self) -> Option<Context> {
        let turns = &self.conversation.as_ref()?.1.turns;
        turns.iter().rev().find_map(|it| it.usage.as_ref()?.context)
    }

    /// Who worked for the agent in the last turn.
    pub fn agents(&self, now: Time) -> Vec<Agent<'_>> {
        let last = self.conversation.as_ref().and_then(|it| it.1.turns.last()).map(|it| it.id);
        last.map(|it| self.workers(Some(it), now)).unwrap_or_default()
    }

    /// A call by the name the provider has for it.
    pub fn call(&self, call: &str) -> Option<(ItemId, &Tool)> {
        self.items().iter().rev().find_map(|it| match &it.kind {
            ItemKind::Tool(tool) if tool.call == call => Some((it.id, tool)),
            _ => None,
        })
    }

    /// The one that this call began.
    pub fn agent(&self, item: ItemId, now: Time) -> Option<Agent<'_>> {
        let turn = self.item(item)?.turn;
        self.workers(Some(turn), now).into_iter().find(|it| it.item == item)
    }

    /// Who ever worked for the agent, the first one first.
    pub fn all_agents(&self, now: Time) -> Vec<Agent<'_>> {
        self.workers(None, now)
    }

    /// What this subagent was asked, did and answered, as a conversation of its own. If it `goes_on` in the
    /// background, the answer to its call does not end it.
    pub fn of_agent(&self, task: ItemId, goes_on: bool) -> Option<Conversation> {
        let (item, tool) = (self.item(task)?, self.tool(task)?);
        let of = |kind: ItemKind| Item { id: task, kind, ..item.clone() };
        let asked = [&tool.input["prompt"], &tool.input["description"]];
        let asked = asked.into_iter().find_map(Value::as_str).unwrap_or(&tool.title);
        // The message of the user has the number of the turn, for that of the call is taken by the answer.
        let first = item.turn.to_string().parse().unwrap_or_else(|_| ItemId::new());
        let asked = ItemKind::User { text: asked.to_owned(), attachments: Vec::new() };
        let mut items = vec![Item { id: first, started: None, ended: None, ..of(asked) }];
        let mut within = vec![tool.call.as_str()];
        for it in self.items() {
            let kind = match &it.kind {
                ItemKind::Said { text, parent } if *parent == tool.call => {
                    ItemKind::Text { text: text.clone() }
                }
                ItemKind::Tool(step) => match step.parent.as_deref().filter(|it| within.contains(it)) {
                    None => continue,
                    Some(parent) => {
                        within.push(&step.call);
                        let parent = (parent != tool.call).then(|| parent.to_owned());
                        ItemKind::Tool(Tool { parent, ..step.clone() })
                    }
                },
                ItemKind::Said { parent, .. } if within.contains(&parent.as_str()) => it.kind.clone(),
                _ => continue,
            };
            items.push(Item { kind, ..it.clone() });
        }
        let runs = |it: &Item| matches!(&it.kind, ItemKind::Tool(it) if it.state == ToolState::Running);
        let state = match tool.state {
            _ if goes_on || tool.state == ToolState::Running || items.iter().any(runs) => TurnState::Running,
            ToolState::Failed => TurnState::Failed,
            ToolState::Cancelled => TurnState::Stopped,
            _ => TurnState::Finished,
        };
        // Its last words are mostly the answer itself.
        let last = items.iter().rev().find_map(|it| match &it.kind {
            ItemKind::Text { text } => Some(text.trim()),
            _ => None,
        });
        let answer = came_back(tool);
        if state != TurnState::Running && !answer.is_empty() && last.is_none_or(|it| !answer.starts_with(it))
        {
            items.push(of(ItemKind::Text { text: answer.to_owned() }));
        }
        let turn = self.turns().iter().find(|it| it.id == item.turn)?.clone();
        let (started, ended) = (item.started.unwrap_or(turn.started), item.ended);
        let ended = ended.filter(|_| state != TurnState::Running);
        let turn = Turn { state, started, ended, usage: None, error: None, on_its_own: false, ..turn };
        let left_out = &self.conversation.as_ref()?.1.left_out;
        let left_out = items.iter().filter_map(|it| Some((it.id, *left_out.get(&it.id)?))).collect();
        Some(Conversation { seq: 0, turns: vec![turn], items, left_out, earlier: None })
    }

    /// The last thing said or done in the newest turn.
    pub(crate) fn newest(&self) -> Option<&Item> {
        let turn = self.last_turn()?.id;
        self.items().iter().rev().find(|it| it.turn == turn)
    }

    /// Only those of this turn, if it is given.
    fn workers(&self, turn: Option<TurnId>, now: Time) -> Vec<Agent<'_>> {
        let tools: Vec<_> = self
            .items()
            .iter()
            .filter(|it| turn.is_none_or(|turn| it.turn == turn))
            .filter_map(|it| match &it.kind {
                ItemKind::Tool(tool) => Some((it, tool)),
                _ => None,
            })
            .collect();
        let last = |of: &Tool| {
            let mut steps = tools.iter().rev().filter(|it| it.1.parent.as_deref() == Some(&of.call));
            steps.next().map(|it| it.1)
        };
        let step = |of: &Tool| last(of).map(|it| if it.title.is_empty() { &*it.name } else { &*it.title });
        // The answer to the call of one in the background says when it began. How long it took, only its steps know.
        let ended = |item: &Item, of: &Tool| {
            if !is_launched(of) {
                return Some(item.ended.unwrap_or(now));
            }
            let steps = tools.iter().filter(|it| it.1.parent.as_deref() == Some(&of.call));
            steps.filter_map(|it| it.0.ended).max()
        };
        let does = |of: &Tool| {
            let running = last(of).filter(|it| it.state == ToolState::Running);
            running.map_or(Dots::Think, |it| dots(it.class))
        };
        tools
            .iter()
            .filter(|it| it.1.class == ToolClass::Task)
            .map(|(item, tool)| Agent {
                item: item.id,
                call: &tool.call,
                task: if tool.title.is_empty() { &tool.name } else { &tool.title },
                state: tool.state,
                step: step(tool),
                does: does(tool),
                model: tool.input["model"].as_str().filter(|it| !it.is_empty()),
                effort: ["effort", "reasoning_effort"].iter().find_map(|it| tool.input[*it].as_str()),
                took: item.started.and_then(|it| Some(ended(item, tool)?.saturating_sub(it))),
            })
            .collect()
    }
}

/// `- [x] text`, as every adapter writes it.
pub(crate) fn todo(line: &str) -> Option<Todo<'_>> {
    let (mark, text) = line.strip_prefix("- [")?.split_once("] ")?;
    let mark = match mark {
        "x" => Mark::Done,
        "~" => Mark::Current,
        " " => Mark::Open,
        _ => return None,
    };
    Some(Todo { mark, text })
}
