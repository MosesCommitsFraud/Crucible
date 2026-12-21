//! Tells through the system when a thread needs the user and cannot be seen.

use crucible_kit::{Look, Texts};
use crucible_proto::{Event, RequestKind, ThreadId, TurnState};
use rune::El;
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::settings::{group, setting};

/// What the user wants to hear about.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wanted {
    pub done: bool,
    pub asks: bool,
    pub failed: bool,
    /// Review requests and mentions on the forge.
    pub forge: bool,
}

impl Default for Wanted {
    fn default() -> Self {
        Self { done: true, asks: true, failed: true, forge: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why {
    Done,
    Permission,
    Question,
    Failed,
    Interrupted,
}

impl Why {
    /// Never what was said: others may see the screen.
    pub fn text(self, texts: &Texts) -> &'static str {
        match self {
            Self::Done => texts.notice_done,
            Self::Permission => texts.notice_permission,
            Self::Question => texts.notice_question,
            Self::Failed => texts.turn_failed,
            Self::Interrupted => texts.turn_interrupted,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Told {
    pub thread: ThreadId,
    pub title: String,
    pub why: Why,
}

/// Shows one. Only a real window has it.
pub type Teller = Box<dyn Fn(Told)>;

impl App {
    /// Looks at an event before it is applied, because only a change is worth telling.
    pub fn tell(&self, event: &Event) {
        if let Some(teller) = &self.teller
            && let Some(notice) = self.notice(event)
        {
            teller(notice);
        }
    }

    /// It may have been deleted since.
    pub fn open_told(&mut self, thread: ThreadId) {
        if self.state.threads.contains_key(&thread) {
            self.go_to(thread);
        }
    }

    fn notice(&self, event: &Event) -> Option<Told> {
        let wanted = self.settings.notices;
        let (thread, why) = match event {
            Event::RequestOpened(request) if wanted.asks => {
                let asks = matches!(request.kind, RequestKind::Question { .. });
                (request.thread, if asks { Why::Question } else { Why::Permission })
            }
            Event::Turn(turn) => {
                let before = self.state.turns.get(&turn.thread)?;
                if before.id != turn.id || !before.state.is_active() {
                    return None;
                }
                let why = match turn.state {
                    // With a message waiting, the thread goes on by itself.
                    TurnState::Finished => {
                        let goes_on =
                            self.state.threads.get(&turn.thread).is_some_and(|it| !it.queue.is_empty());
                        (wanted.done && !goes_on).then_some(Why::Done)
                    }
                    TurnState::Failed => wanted.failed.then_some(Why::Failed),
                    TurnState::Interrupted => wanted.failed.then_some(Why::Interrupted),
                    _ => None,
                };
                (turn.thread, why?)
            }
            _ => return None,
        };
        let seen = self.focused && self.page.is_none() && self.open == Some(thread);
        let title = self.state.threads.get(&thread).filter(|_| !seen)?.title.clone();
        Some(Told { thread, title, why })
    }
}

/// Which of them the user wants.
pub fn page(app: &App, look: &Look) -> Vec<El> {
    let (texts, now, usual) = (look.texts, app.settings.notices, Wanted::default());
    let choices = [texts.off, texts.on];
    let rows = vec![
        setting(
            look,
            "done",
            texts.notice_done,
            None,
            &choices,
            (Some(now.done.into()), Some(usual.done.into())),
            |app, choice, _| {
                app.settings.notices.done = choice == 1;
            },
        ),
        setting(
            look,
            "asks",
            texts.notices_ask,
            None,
            &choices,
            (Some(now.asks.into()), Some(usual.asks.into())),
            |app, choice, _| {
                app.settings.notices.asks = choice == 1;
            },
        ),
        setting(
            look,
            "failed",
            texts.notices_failed,
            None,
            &choices,
            (Some(now.failed.into()), Some(usual.failed.into())),
            |app, choice, _| {
                app.settings.notices.failed = choice == 1;
            },
        ),
        setting(
            look,
            "forge",
            texts.notices_forge,
            None,
            &choices,
            (Some(now.forge.into()), Some(usual.forge.into())),
            |app, choice, _| {
                app.settings.notices.forge = choice == 1;
            },
        ),
    ];
    vec![group(look, "wanted", None, rows)]
}
