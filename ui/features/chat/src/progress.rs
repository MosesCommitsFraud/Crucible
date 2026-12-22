//! What a conversation says about its state: what is still to do, and who else works on it.

use crucible_proto::{Context, Item, ItemKind, Time, Tool, ToolClass, ToolState, TurnId};

use crate::Chat;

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

/// A subagent of the last turn.
#[derive(Debug, PartialEq, Eq)]
pub struct Agent<'a> {
    pub call: &'a str,
    pub task: &'a str,
    pub state: ToolState,
    /// The last thing it did.
    pub step: Option<&'a str>,
    /// How long it has worked, or did.
    pub took: Option<Time>,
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

    /// Who ever worked for the agent, the first one first.
    pub fn all_agents(&self, now: Time) -> Vec<Agent<'_>> {
        self.workers(None, now)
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
        let step = |of: &Tool| {
            let mut steps = tools.iter().rev().filter(|it| it.1.parent.as_deref() == Some(&of.call));
            steps.next().map(|it| if it.1.title.is_empty() { &*it.1.name } else { &*it.1.title })
        };
        tools
            .iter()
            .filter(|it| it.1.class == ToolClass::Task)
            .map(|(item, tool)| Agent {
                call: &tool.call,
                task: if tool.title.is_empty() { &tool.name } else { &tool.title },
                state: tool.state,
                step: step(tool),
                took: item.started.map(|it| item.ended.unwrap_or(now).saturating_sub(it)),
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
