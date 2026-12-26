//! Another thread in a tab beside the open one: a side chat, or one that an agent gave a task.

mod pane;

use std::collections::HashSet;
use std::sync::Arc;

use crucible_chat::Chat;
use crucible_proto::{Attachment, Command, Conversation, Delivery, Event, Quote, Thread, ThreadId, Turn};
use rune::{Mods, TextEdit, Tx};
use serde::{Deserialize, Serialize};

use crate::app::{App, Loading};
use crate::field::chips;
use crate::others::Thing;
use crate::tabs::Tab;

use pane::FIELD;
pub use pane::{menus, pane, title};

/// Where a press opens a side chat or a subagent. With the control key it is the other one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Beside {
    #[default]
    Panel,
    Main,
}

pub struct Aside {
    pub chat: Chat,
    /// Whose conversation that is, or will be once it is loaded.
    shown: Option<ThreadId>,
    pub(crate) loading: Option<Loading>,
    /// A side chat the daemon still makes, and what is said in it first.
    coming: Vec<Coming>,
    /// Whether the user wants to write in it as soon as it is there.
    pub focus: bool,
}

struct Coming {
    id: ThreadId,
    of: ThreadId,
    said: (String, Vec<Attachment>),
    /// What the user goes on writing in it.
    draft: Option<String>,
}

impl Default for Aside {
    fn default() -> Self {
        Self {
            chat: Chat::named("beside-transcript"),
            shown: None,
            loading: None,
            coming: Vec::new(),
            focus: false,
        }
    }
}

/// What is asked beside the conversation, if a message begins with the word for that.
pub fn question(said: &str) -> Option<&str> {
    let words = ["/side", "/btw"];
    let rest = words.iter().find_map(|it| said.strip_prefix(it))?;
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then(|| rest.trim())
}

impl App {
    /// Whether it belongs beside another thread and not into the lists. Without that one it is like any other.
    pub fn is_side_chat(&self, thread: &Thread) -> bool {
        thread.side.is_some_and(|it| self.state.threads.contains_key(&it))
    }

    pub fn side_chats(&self, of: ThreadId) -> Vec<ThreadId> {
        // The numbers count up with the time.
        self.state.threads.values().filter(|it| it.side == Some(of)).map(|it| it.id).collect()
    }

    /// The thread in the tab that is shown beside the chat.
    pub fn aside(&self) -> Option<&Thread> {
        let Tab::Thread(id) = self.panel.shown else { return None };
        self.state.threads.get(&id).filter(|_| self.beside())
    }

    /// Whether a side chat can begin with what was said so far. While the agent works, that is what came before.
    pub fn can_ask_aside(&self) -> bool {
        let Some(thread) = self.thread().filter(|it| !self.is_side_chat(it)) else { return false };
        let works = self.state.active_turn(thread.id);
        self.forks() && !self.chat.asked().is_empty() && works.is_none_or(|it| self.chat.can_go_on(it.id))
    }

    /// Begins a side chat with these words, or an empty one to write in.
    pub fn ask_aside(&mut self, said: &str) {
        let Some(thread) = self.open.filter(|_| self.can_ask_aside()) else { return };
        let id = ThreadId::new();
        let before = self.state.active_turn(thread).map(|it| it.id);
        let files = self.attached.remove(&self.open).map(|it| it.files).unwrap_or_default();
        let coming = Coming { id, of: thread, said: (said.trim().to_owned(), files), draft: None };
        self.aside.coming.push(coming);
        self.run(Command::Fork { id, thread, before, branch: None, side: true });
    }

    /// Begins a side chat with a part of an answer in its field.
    pub fn ask_aside_about(&mut self, quote: &Quote) {
        let Some(thread) = self.open.filter(|_| self.can_ask_aside()) else { return };
        let id = ThreadId::new();
        let before = self.state.active_turn(thread).map(|it| it.id);
        let draft = Some(quote.written() + " ");
        self.aside.coming.push(Coming { id, of: thread, said: Default::default(), draft });
        self.run(Command::Fork { id, thread, before, branch: None, side: true });
    }

    /// Once the daemon has made it, the side chat is asked and shown.
    pub fn aside_arrived(&mut self) {
        let is_there = |it: &Coming| self.state.threads.contains_key(&it.id);
        let Some(at) = self.aside.coming.iter().position(is_there) else { return };
        let it = self.aside.coming.remove(at);
        let (thread, (text, attachments)) = (it.id, it.said);
        if let Some(draft) = it.draft {
            self.drafts.insert(Some(thread), self.editing(draft));
        }
        if !text.is_empty() || !attachments.is_empty() {
            self.run(Command::Send { thread, text, attachments, delivery: Delivery::Queue });
        }
        if self.open == Some(it.of) {
            self.show_aside(thread);
        }
    }

    /// Opens a side chat or a subagent where the settings say, or at the other place.
    pub fn open_aside(&mut self, thread: ThreadId, mods: Mods) {
        if (self.settings.beside == Beside::Panel) == mods.primary() || self.open.is_none() {
            self.open(thread);
        } else {
            self.show_aside(thread);
        }
    }

    pub fn show_aside(&mut self, thread: ThreadId) {
        self.aside.focus = true;
        self.show_beside(Tab::Thread(thread));
    }

    /// Nothing is lost with the tab, so a side chat in which nothing was asked goes for good. It is named after the
    /// first thing that is said in it.
    pub fn forget_unused(&mut self, gone: &[Tab]) {
        for tab in gone {
            let Tab::Thread(thread) = *tab else { continue };
            let unused = self
                .state
                .threads
                .get(&thread)
                .is_some_and(|it| self.is_side_chat(it) && it.title.is_empty());
            let written = self.drafts.get(&Some(thread)).is_some_and(|it| !it.text.trim().is_empty());
            if unused && !written {
                self.run(Command::DeleteThread { thread });
            }
        }
    }

    /// Loads the conversation of the tab that is shown, unless it is there.
    pub fn look_at_aside(&mut self) {
        let shown = self.aside().map(|it| it.id);
        if self.aside.shown == shown {
            return;
        }
        self.aside.shown = shown;
        self.aside.chat.clear();
        self.aside.loading = shown.map(Loading::new);
        if let (Some(thread), Some(link)) = (shown, &self.link) {
            link.open(thread);
        }
    }

    /// Something of it may have been missed, if it is on this computer.
    pub fn load_aside_again(&mut self, machine: Option<&Arc<str>>) {
        let Some(thread) = self.aside.shown else { return };
        if self.others.homes.of(Thing::Thread(thread)).as_ref() != machine {
            return;
        }
        self.aside.loading = Some(Loading::ask(self.link.as_ref(), &self.aside.chat, thread));
    }

    /// Whether its conversation is still to come, for the first time or `anew`.
    pub fn aside_waits_for(&self, thread: ThreadId, anew: bool) -> bool {
        self.aside.loading.as_ref().is_some_and(|it| it.thread == thread && it.anew == anew)
    }

    pub fn aside_loaded(&mut self, mut parts: Vec<Conversation>) {
        let Some(loading) = self.aside.loading.take() else { return };
        let thread = loading.thread;
        let turns = parts.first().map_or(Vec::new(), |it| it.turns.clone());
        self.without_copied(thread, turns, &mut parts);
        self.aside.chat.ask_again();
        self.aside.chat.show_parts(thread, parts);
        for (seq, event) in loading.missed {
            self.aside.chat.apply(seq, &event);
        }
        self.fetch_earlier();
    }

    /// A side chat only shows what was said in it. The rest stands in the thread it is beside of.
    /// `turns` are all of the thread, of which only the end of its conversation knows.
    pub fn without_copied(&self, thread: ThreadId, turns: Vec<Turn>, parts: &mut Vec<Conversation>) {
        let Some(it) = self.state.threads.get(&thread).filter(|it| self.is_side_chat(it)) else { return };
        let own = turns.iter().filter(|turn| turn.started >= it.created);
        let own: HashSet<_> = own.map(|it| it.id).collect();
        for part in parts.iter_mut() {
            part.turns.retain(|it| own.contains(&it.id));
            // What was copied stands before all of its own, so nothing is missing before that.
            if part.items.first().is_some_and(|it| !own.contains(&it.turn)) {
                part.earlier = None;
            }
            part.items.retain(|it| own.contains(&it.turn));
        }
        let last = parts.iter().position(|it| it.earlier.is_none()).map_or(parts.len(), |it| it + 1);
        parts.truncate(last);
    }

    pub fn aside_happened(&mut self, seq: u64, event: &Event) {
        if let Event::ThreadRemoved(thread) = event {
            let gone = [Tab::Thread(*thread)];
            self.panels.values_mut().for_each(|it| it.close(&gone));
            if self.panel.at(gone[0]).is_some() {
                self.drop_tabs(&gone);
            }
        }
        match &mut self.aside.loading {
            Some(loading) => loading.missed.push((seq, event.clone())),
            None => _ = self.aside.chat.apply(seq, event),
        }
        self.aside_arrived();
        if let Some(thread) = self.aside().filter(|it| it.unread).map(|it| it.id) {
            self.run_unasked(Command::MarkRead { thread });
        }
    }

    /// The keyboard goes to a side chat that was just opened.
    pub fn focus_aside(&mut self, tx: &mut Tx) {
        if std::mem::take(&mut self.aside.focus) {
            tx.focus_when_shown_in(FIELD, "input", false);
        }
    }

    pub fn send_aside(&mut self, delivery: Delivery) {
        let Some(thread) = self.aside().map(|it| it.id).filter(|_| self.can_send_aside()) else { return };
        let now = delivery == Delivery::Steer && self.delivery_aside(false) != Delivery::Steer;
        if self.finish_change(thread, now) {
            return;
        }
        let Some(written) = self.drafts.get_mut(&Some(thread)) else { return };
        let text = chips::source(written).trim().to_owned();
        let focused = written.focused;
        *written = TextEdit::new("");
        written.focused = focused;
        self.run(Command::Send { thread, text, attachments: Vec::new(), delivery });
        self.save();
    }

    pub fn can_send_aside(&self) -> bool {
        let Some(thread) = self.aside() else { return false };
        let written = self.drafts.get(&Some(thread.id)).is_some_and(|it| !it.text.trim().is_empty());
        written && self.untrusted().is_none()
    }
}
