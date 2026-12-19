//! The conversation with an agent: what was said, thought, read, run and changed.

mod progress;
mod request;
mod rows;
mod view;

use std::collections::HashMap;

use crucible_kit::Link;
use crucible_proto::{Conversation, Event, Item, ItemId, ItemKind, Request, RequestId, ThreadId, TurnId};
use rune::{Image, Tx};
use rune_kit::diff::{self, DiffState};

pub use progress::{Agent, Mark, Todo};
pub use request::request;
use rows::Row;
pub use view::transcript;

/// The open conversation and what the user opened and closed in it.
#[derive(Default)]
pub struct Chat {
    conversation: Option<(ThreadId, Conversation)>,
    /// Where each item is in the conversation.
    places: HashMap<ItemId, usize>,
    rows: Vec<Row>,
    /// What the user opened or closed by hand. It stays that way.
    toggled: HashMap<String, bool>,
    diffs: HashMap<ItemId, DiffState>,
    nothing: DiffState,
    /// The chosen labels for each question of an open request.
    chosen: HashMap<RequestId, Vec<Vec<String>>>,
}

impl Chat {
    pub fn show(&mut self, thread: ThreadId, conversation: Conversation) {
        if self.thread() != Some(thread) {
            self.clear();
        }
        self.conversation = Some((thread, conversation));
        self.refresh(None);
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn thread(&self) -> Option<ThreadId> {
        self.conversation.as_ref().map(|it| it.0)
    }

    /// Returns whether the event belongs to the open conversation.
    pub fn apply(&mut self, seq: u64, event: &Event) -> bool {
        let Some((thread, conversation)) = &mut self.conversation else { return false };
        let item = match event {
            Event::Turn(turn) if turn.thread == *thread => None,
            Event::Item(item) if item.thread == *thread => Some(item.id),
            Event::Append { thread: of, item, .. } if of == thread => Some(*item),
            _ => return false,
        };
        crucible_core::fold(conversation, &[(seq, event.clone())], *thread);
        // Streamed text changes one row's content, not which rows there are.
        if !matches!(event, Event::Append { .. }) {
            self.refresh(item);
        }
        true
    }

    /// Whether a turn is under way.
    pub fn working(&self) -> bool {
        self.conversation
            .as_ref()
            .is_some_and(|it| it.1.turns.last().is_some_and(|turn| turn.state.is_active()))
    }

    fn refresh(&mut self, changed: Option<ItemId>) {
        let Some((_, conversation)) = &self.conversation else { return };
        if self.places.len() != conversation.items.len() {
            self.places =
                conversation.items.iter().enumerate().map(|(place, item)| (item.id, place)).collect();
        }
        let changed = match changed {
            Some(id) => {
                self.places.get(&id).map(|place| &conversation.items[*place..=*place]).unwrap_or_default()
            }
            None => &conversation.items[..],
        };
        for item in changed {
            if let ItemKind::Tool(tool) = &item.kind
                && let Some(patch) = &tool.diff
            {
                self.diffs.entry(item.id).or_default().set_files(diff::parse(patch));
            }
        }
        self.rows = rows::rows(conversation);
    }

    fn items(&self) -> &[Item] {
        self.conversation.as_ref().map_or(&[], |it| &it.1.items)
    }

    fn item(&self, id: ItemId) -> Option<&Item> {
        self.places.get(&id).and_then(|place| self.items().get(*place))
    }

    fn is_open(&self, key: &str, usually: bool) -> bool {
        self.toggled.get(key).copied().unwrap_or(usually)
    }

    fn toggle(&mut self, key: &str, usually: bool) {
        let open = self.is_open(key, usually);
        self.toggled.insert(key.to_owned(), !open);
    }

    fn diff(&self, id: ItemId) -> &DiffState {
        self.diffs.get(&id).unwrap_or(&self.nothing)
    }

    fn diff_mut(&mut self, id: ItemId) -> &mut DiffState {
        self.diffs.get_mut(&id).unwrap_or(&mut self.nothing)
    }

    /// Forgets choices for requests that are closed.
    pub fn keep_choices<'a>(&mut self, open: impl Iterator<Item = &'a Request>) {
        let open: Vec<_> = open.map(|it| it.id).collect();
        self.chosen.retain(|id, _| open.contains(id));
    }
}

/// How the interface's state leads to its [`Chat`].
pub struct Access<S> {
    pub read: fn(&S) -> &Chat,
    pub write: fn(&mut S) -> &mut Chat,
    /// Whether the files can be brought back to how they were before a turn.
    pub can_go_back: fn(&S) -> bool,
    pub go_back: fn(&mut S, TurnId),
    /// The image in this file, as soon as it is loaded.
    pub picture: fn(&S, &str) -> Option<Image>,
    /// Shows a file or an address that is mentioned.
    pub follow: fn(&mut S, Link, &mut Tx),
}

impl<S> Clone for Access<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Access<S> {}

#[cfg(test)]
mod tests;
