//! Keeping an open conversation up to date.

use std::collections::{BTreeMap, BTreeSet};

use crucible_proto::{Conversation, Event, ItemId, ThreadId, TurnId};

use crate::state::append;

/// A conversation put together from its events, for clients that keep one open.
pub fn fold(conversation: &mut Conversation, events: &[(u64, Event)], thread: ThreadId) {
    let mut items = places(conversation);
    for (seq, event) in events {
        if *seq <= conversation.seq {
            continue;
        }
        conversation.seq = *seq;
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

fn places(conversation: &Conversation) -> BTreeMap<ItemId, usize> {
    conversation.items.iter().enumerate().map(|(index, item)| (item.id, index)).collect()
}

/// Leaves what was before this turn.
pub fn cut(conversation: &mut Conversation, turn: TurnId) {
    let Some(first) = conversation.turns.iter().position(|it| it.id == turn) else { return };
    let gone: BTreeSet<TurnId> = conversation.turns.drain(first..).map(|it| it.id).collect();
    conversation.items.retain(|it| !gone.contains(&it.turn));
}
