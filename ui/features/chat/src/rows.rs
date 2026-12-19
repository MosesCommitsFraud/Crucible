//! Which lines a conversation is shown as.

use crucible_proto::{Conversation, ItemId, ItemKind, ToolClass, ToolState, TurnId, TurnState};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Row {
    User(ItemId),
    Answer(ItemId),
    /// Thoughts directly after one another.
    Thoughts(Vec<ItemId>),
    /// Files read and searches directly after one another.
    Explored(Vec<ItemId>),
    Change(ItemId),
    Step(ItemId),
    /// A subagent and what it did.
    Task(ItemId, Vec<ItemId>),
    Notice(ItemId),
    /// From here on, the agent worked without a message.
    OnItsOwn(TurnId),
    /// The agent works, but nothing shown so far says so.
    Working(TurnId),
    /// A turn that did not simply finish.
    Ended(TurnId),
}

impl Row {
    /// Stays the same while the row grows.
    pub(crate) fn key(&self) -> String {
        match self {
            Self::User(id)
            | Self::Answer(id)
            | Self::Change(id)
            | Self::Step(id)
            | Self::Notice(id)
            | Self::Task(id, _) => id.to_string(),
            Self::Thoughts(ids) | Self::Explored(ids) => ids[0].to_string(),
            Self::Working(turn) => format!("working-{turn}"),
            Self::Ended(turn) => format!("ended-{turn}"),
            Self::OnItsOwn(turn) => format!("own-{turn}"),
        }
    }
}

pub(crate) fn rows(conversation: &Conversation) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    let mut tasks: Vec<(&str, usize)> = Vec::new();
    let mut turns = conversation.turns.iter().peekable();
    let mut busy = false;

    for (place, item) in conversation.items.iter().enumerate() {
        let starts_turn = place == 0 || conversation.items[place - 1].turn != item.turn;
        if starts_turn {
            while turns.peek().is_some_and(|turn| turn.id != item.turn) {
                let turn = turns.next().expect("just seen");
                end(&mut rows, turn.id, turn.state);
            }
            rows.extend(turns.peek().filter(|it| it.on_its_own).map(|it| Row::OnItsOwn(it.id)));
        }
        busy = false;
        let id = item.id;
        match &item.kind {
            ItemKind::User { .. } => rows.push(Row::User(id)),
            ItemKind::Text { text } => {
                busy = true;
                if !text.trim().is_empty() {
                    rows.push(Row::Answer(id));
                }
            }
            ItemKind::Thinking { done, .. } => {
                busy = !done;
                match rows.last_mut() {
                    Some(Row::Thoughts(ids)) if !starts_turn => ids.push(id),
                    _ => rows.push(Row::Thoughts(vec![id])),
                }
            }
            ItemKind::Notice { .. } => rows.push(Row::Notice(id)),
            ItemKind::Tool(tool) => {
                busy = tool.state == ToolState::Running;
                let owner = tool.parent.as_deref().and_then(|parent| tasks.iter().find(|it| it.0 == parent));
                if let Some((_, row)) = owner {
                    if let Row::Task(_, children) = &mut rows[*row] {
                        children.push(id);
                    }
                    continue;
                }
                match tool.class {
                    ToolClass::Read | ToolClass::Search if tool.state != ToolState::Failed => {
                        match rows.last_mut() {
                            Some(Row::Explored(ids)) if !starts_turn => ids.push(id),
                            _ => rows.push(Row::Explored(vec![id])),
                        }
                    }
                    ToolClass::Edit if tool.diff.is_some() => rows.push(Row::Change(id)),
                    ToolClass::Task => {
                        tasks.push((&tool.call, rows.len()));
                        rows.push(Row::Task(id, Vec::new()));
                    }
                    _ => rows.push(Row::Step(id)),
                }
            }
            ItemKind::Unknown => {}
        }
    }
    for turn in turns {
        match turn.state {
            TurnState::Starting | TurnState::Running | TurnState::Stopping if !busy => {
                rows.push(Row::Working(turn.id))
            }
            state => end(&mut rows, turn.id, state),
        }
    }
    rows
}

fn end(rows: &mut Vec<Row>, turn: TurnId, state: TurnState) {
    if matches!(state, TurnState::Failed | TurnState::Interrupted | TurnState::Stopped) {
        rows.push(Row::Ended(turn));
    }
}
