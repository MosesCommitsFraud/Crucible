//! The conversation of a thread is fetched as soon as it looks as if the user will open it, so that the click
//! already shows it.

use std::time::Duration;

use crucible_proto::{Conversation, Event, ThreadId, Time};
use rune::Tx;

use crate::app::{App, Loading};

/// How long the pointer rests on a row until it counts.
pub const RESTS: Duration = Duration::from_millis(150);
/// How long it is kept once the pointer is elsewhere.
const KEPT: Time = 1000;

#[derive(Default)]
pub struct Prefetch {
    fetched: Option<Fetched>,
    /// That of the thread that is just being opened.
    ready: Option<Conversation>,
}

struct Fetched {
    loading: Loading,
    conversation: Option<Conversation>,
    /// Since when the pointer is elsewhere.
    left: Option<Time>,
}

impl App {
    /// The pointer rests on a row of the list or presses it, or no longer does.
    pub fn rest_on(&mut self, thread: ThreadId, rests: bool, tx: &mut Tx) {
        let now = (self.clock)();
        if rests {
            self.fetch_ahead(thread);
        } else if let Some(fetched) = self.fetched_for(thread) {
            fetched.left = Some(now);
            tx.wake_after(Duration::from_millis(KEPT));
        }
    }

    fn fetch_ahead(&mut self, thread: ThreadId) {
        if self.open == Some(thread) || !self.state.threads.contains_key(&thread) {
            return;
        }
        if let Some(fetched) = self.fetched_for(thread) {
            fetched.left = None;
            return;
        }
        let loading = Loading::new(thread);
        self.prefetch.fetched = Some(Fetched { loading, conversation: None, left: None });
        if let Some(link) = &self.link {
            link.open(thread);
        }
    }

    fn fetched_for(&mut self, thread: ThreadId) -> Option<&mut Fetched> {
        self.prefetch.fetched.as_mut().filter(|it| it.loading.thread == thread)
    }

    /// A conversation that nothing on the screen waits for.
    pub fn came_ahead(&mut self, thread: ThreadId, conversation: Conversation) {
        if let Some(fetched) = self.fetched_for(thread) {
            fetched.conversation = Some(conversation);
        }
    }

    pub fn happened_ahead(&mut self, seq: u64, event: &Event) {
        if let Some(fetched) = &mut self.prefetch.fetched {
            fetched.loading.missed.push((seq, event.clone()));
        }
    }

    /// Whether the conversation is there already or on its way.
    pub fn takes_ahead(&mut self, thread: ThreadId) -> bool {
        let Some(fetched) = self.prefetch.fetched.take_if(|it| it.loading.thread == thread) else {
            return false;
        };
        (self.loading, self.prefetch.ready) = (Some(fetched.loading), fetched.conversation);
        true
    }

    pub fn show_ahead(&mut self, thread: ThreadId) {
        if let Some(conversation) = self.prefetch.ready.take() {
            self.loaded(thread, conversation);
        }
    }

    /// After the connection was lost, neither what is there nor what is on its way can be relied on.
    pub fn drop_ahead(&mut self) {
        self.prefetch = Prefetch::default();
    }

    pub fn keep_prefetch(&mut self, now: Time) {
        self.prefetch.fetched.take_if(|it| it.left.is_some_and(|left| now >= left + KEPT));
    }
}
