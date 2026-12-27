//! Keeping an open conversation up to date.

use std::collections::{BTreeMap, BTreeSet};

use crucible_proto::{
    Conversation, Event, Item, ItemId, ItemKind, ThreadId, Tool, ToolClass, ToolState, TurnId,
};

use crate::state::append;

/// A conversation put together from its events, for clients that keep one open.
pub fn fold(conversation: &mut Conversation, events: &[(u64, Event)], thread: ThreadId) {
    let mut items = places(conversation);
    for (seq, event) in events {
        if *seq <= conversation.seq {
            continue;
        }
        conversation.seq = *seq;
        if let Event::Item(item) = event {
            // It comes with all it has.
            conversation.left_out.remove(&item.id);
        }
        match event {
            Event::Turn(turn) if turn.thread == thread => {
                match conversation.turns.iter_mut().find(|it| it.id == turn.id) {
                    Some(known) => *known = turn.clone(),
                    None => conversation.turns.push(turn.clone()),
                }
            }
            Event::Item(item) if item.thread == thread => match items.get(&item.id) {
                Some(index) => conversation.items[*index] = item.clone(),
                None => {
                    items.insert(item.id, conversation.items.len());
                    conversation.items.push(item.clone());
                }
            },
            Event::Append { thread: of, item, text } if *of == thread => {
                if let Some(index) = items.get(item) {
                    append(&mut conversation.items[*index].kind, text);
                }
            }
            Event::Unsaid { thread: of, item } if *of == thread => {
                conversation.items.retain(|it| it.id != *item);
                items = places(conversation);
            }
            Event::Cut { thread: of, turn } if *of == thread => {
                cut(conversation, *turn);
                items = places(conversation);
            }
            _ => {}
        }
    }
}

/// What a tool gave back is left out of a short conversation from here on, in bytes,
const LONG: usize = 2048;
/// but for the end of it, which is what one sees first.
const END: usize = 1024;

/// Leaves out what makes a conversation long and is only seen once its step is opened. Nothing else changes.
pub fn shorten(conversation: &mut Conversation) {
    for item in &mut conversation.items {
        conversation.left_out.extend(shorten_item(item).map(|it| (item.id, it)));
    }
}

/// The same for one item. Says how long all of its output is if only the end is left.
pub fn shorten_item(item: &mut Item) -> Option<u64> {
    let ItemKind::Tool(tool) = &mut item.kind else { return None };
    let end = end(tool)?.to_owned();
    Some(std::mem::replace(&mut tool.output, end).len() as u64)
}

/// The end of what a tool gave back, from a whole line on if there is one. `None` if all of it is wanted: what still runs
/// goes on, a list says how far it is without being opened, and what a subagent answered is a message.
fn end(tool: &Tool) -> Option<&str> {
    let whole = tool.state == ToolState::Running || matches!(tool.class, ToolClass::Task | ToolClass::Todo);
    if whole || tool.output.len() <= LONG {
        return None;
    }
    let end = &tool.output[tool.output.ceil_char_boundary(tool.output.len() - END)..];
    let lines = end.split_once('\n').map(|it| it.1).filter(|it| !it.trim().is_empty());
    lines.or(Some(end)).filter(|it| !it.trim().is_empty())
}

fn places(conversation: &Conversation) -> BTreeMap<ItemId, usize> {
    conversation.items.iter().enumerate().map(|(index, item)| (item.id, index)).collect()
}

/// Leaves what was before this turn.
pub fn cut(conversation: &mut Conversation, turn: TurnId) {
    let Some(first) = conversation.turns.iter().position(|it| it.id == turn) else { return };
    let gone: BTreeSet<TurnId> = conversation.turns.drain(first..).map(|it| it.id).collect();
    conversation.items.retain(|it| !gone.contains(&it.turn));
}
