//! What a screen reader hears from the open thread: where its turn stands and, if the user wants that, what the
//! agent says and does on the way.

use std::collections::HashSet;

use crucible_kit::Texts;
use crucible_proto::{ItemId, RequestId, ThreadId, Time, TurnId, TurnState};
use rune::{LiveRegion, Tx};
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::overview::{self, Status};

/// Nobody listens to more of a message.
const LONGEST: usize = 2_000;
/// The same for a step.
const STEP: usize = 120;
/// The milliseconds between two steps that are read.
const PAUSE: Time = 2_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Aloud {
    #[default]
    Status,
    Messages,
    Everything,
}

/// Where a thread stands, as it is said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stand {
    New,
    Working(TurnId),
    Permission(RequestId),
    Input(RequestId),
    Done(TurnId),
    Failed(TurnId),
    Stopped(TurnId),
}

impl Stand {
    fn words(self, texts: &Texts) -> Option<&'static str> {
        Some(match self {
            Self::New => return None,
            Self::Working(_) => texts.says_working,
            Self::Permission(_) => texts.says_permission,
            Self::Input(_) => texts.says_input,
            Self::Done(_) => texts.says_done,
            Self::Failed(_) => texts.failed,
            Self::Stopped(_) => texts.says_stopped,
        })
    }
}

/// What was said already.
pub struct Heard {
    thread: ThreadId,
    level: Aloud,
    stand: Stand,
    messages: HashSet<ItemId>,
    /// Whether all of the conversation was there.
    whole: bool,
    step: Option<(ItemId, String)>,
    /// When the last of the steps was read.
    stepped: Time,
}

impl App {
    /// For what is said outside of the window's own drawing.
    pub fn spoken(&self) -> &'static Texts {
        self.texts(self.language.as_deref())
    }

    fn stand(&self) -> Stand {
        if let Some(request) = self.open.and_then(|it| self.state.requests_of(it).next()) {
            return match overview::asked(request) {
                Status::Permission => Stand::Permission(request.id),
                _ => Stand::Input(request.id),
            };
        }
        let Some(turn) = self.chat.last_turn() else { return Stand::New };
        match turn.state {
            TurnState::Finished => Stand::Done(turn.id),
            TurnState::Failed => Stand::Failed(turn.id),
            TurnState::Stopped | TurnState::Interrupted => Stand::Stopped(turn.id),
            _ => Stand::Working(turn.id),
        }
    }

    /// Says what is new in the open thread, and names it in the title of the window.
    pub fn speak(&mut self, tx: &mut Tx) {
        self.name_window(tx);
        for it in self.unheard() {
            tx.announce(it, LiveRegion::Polite);
        }
    }

    /// What a screen reader has not heard yet. To open a thread is no news.
    pub fn unheard(&mut self) -> Vec<String> {
        let Some(thread) = self.open.filter(|it| self.chat.thread() == Some(*it)) else {
            self.heard = None;
            return Vec::new();
        };
        let (texts, level, stand, now) = (self.spoken(), self.settings.aloud, self.stand(), (self.clock)());
        let messages = match level {
            Aloud::Status => HashSet::new(),
            _ => self.chat.remarks().map(|it| it.0).collect(),
        };
        let whole = self.chat.is_whole();
        let steps = level == Aloud::Everything && matches!(stand, Stand::Working(_));
        let step = self.chat.doing(texts).filter(|_| steps);
        let before = self.heard.take().filter(|it| (it.thread, it.level) == (thread, level));
        let Some(before) = before else {
            self.heard = Some(Heard { thread, level, stand, messages, whole, step, stepped: now });
            return Vec::new();
        };
        let mut said: Vec<String> = self
            .chat
            .remarks()
            .filter(|it| messages.contains(&it.0) && !before.messages.contains(&it.0))
            // What came in above was said before the thread was opened.
            .filter(|it| before.whole || before.messages.iter().max().is_some_and(|last| it.0 > *last))
            .map(|(_, text)| spoken(text, texts))
            .filter(|it| !it.is_empty())
            .collect();
        // After an answer the same turn only goes on.
        let goes_on =
            matches!((before.stand, stand), (Stand::Permission(_) | Stand::Input(_), Stand::Working(_)));
        if stand != before.stand && !goes_on {
            said.extend(stand.words(texts).map(str::to_owned));
        }
        // Steps may follow each other faster than anybody can listen. Then only the latest counts.
        let new = step.is_some() && step != before.step;
        let (step, stepped) = if new && now < before.stepped + PAUSE {
            (before.step, before.stepped)
        } else if new {
            said.extend(step.as_ref().map(|it| it.1.chars().take(STEP).collect()));
            (step, now)
        } else {
            (step, before.stepped)
        };
        self.heard = Some(Heard { thread, level, stand, messages, whole, step, stepped });
        said
    }

    fn name_window(&mut self, tx: &mut Tx) {
        let title = self.window_title(self.spoken());
        if title != self.title {
            tx.set_title(title.clone());
            self.title = title;
        }
    }

    /// The project and the thread. Whoever has windows read out hears first what may need them.
    pub fn window_title(&self, texts: &Texts) -> String {
        let Some(thread) = self.thread().filter(|it| !it.title.trim().is_empty()) else {
            return "Crucible".into();
        };
        let name = thread.title.trim();
        let project = overview::project(self, thread).map(|it| it.name.as_str());
        if !self.settings.title_says {
            return project.map_or_else(|| name.to_owned(), |it| format!("{it} / {name}"));
        }
        let place = project.map_or_else(|| name.to_owned(), |it| format!("{name} - {it}"));
        let status = match overview::status(self, thread) {
            Status::Permission => texts.says_permission,
            Status::Question | Status::Plan => texts.says_input,
            Status::Working(_) => texts.says_working,
            Status::Limited => texts.limit_stopped,
            Status::Failed => texts.failed,
            Status::Idle(_) => return place,
        };
        format!("{status}: {place}")
    }
}

/// A message without the marks of its form.
fn spoken(text: &str, texts: &Texts) -> String {
    let cut = text.char_indices().nth(LONGEST).map(|it| it.0);
    let plain =
        |line: &str| line.trim().trim_start_matches(['#', '>']).trim().replace("**", "").replace('`', "");
    let lines = text[..cut.unwrap_or(text.len())].lines().filter(|it| !it.trim_start().starts_with("```"));
    let mut words = lines.map(plain).filter(|it| !it.is_empty()).collect::<Vec<_>>().join(" ");
    if cut.is_some() {
        words.push(' ');
        words.push_str(texts.says_more);
    }
    words
}
