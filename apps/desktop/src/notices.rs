//! Tells when a thread needs the user or is done and cannot be seen: through the system, with a sound and inside
//! the window. What is told and when follows T3 Code and DevBench, see tools/licenses.toml.

use crucible_kit::{Look, Texts};
use crucible_proto::{Event, Request, ThreadId, Turn, TurnState};
use crucible_theme::size;
use rune::El;
use serde::{Deserialize, Deserializer, Serialize};

use crate::app::App;
use crate::others::Thing;
use crate::settings::{Pick, setting};
use crate::sounds::Sound;

/// How the user hears of threads while the window is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tells {
    Off,
    #[default]
    System,
    Sound,
    Both,
}

const TELLS: [Tells; 4] = [Tells::Off, Tells::System, Tells::Sound, Tells::Both];

impl Tells {
    pub fn shows(self) -> bool {
        matches!(self, Self::System | Self::Both)
    }

    fn sounds(self) -> bool {
        matches!(self, Self::Sound | Self::Both)
    }
}

/// What the user wants to hear about.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Wanted {
    pub threads: Tells,
    /// Not about threads that are just done.
    pub needed: bool,
    /// Also inside the window, about threads that are not the open one.
    pub inside: bool,
    /// Review requests and mentions on the forge.
    pub forge: bool,
}

impl Default for Wanted {
    fn default() -> Self {
        Self { threads: Tells::default(), needed: false, inside: false, forge: true }
    }
}

/// Earlier versions asked about each reason alone. Whoever wanted to hear of none still does not.
impl<'de> Deserialize<'de> for Wanted {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct Known {
            threads: Option<Tells>,
            needed: bool,
            inside: bool,
            forge: Option<bool>,
            done: Option<bool>,
            asks: Option<bool>,
            failed: Option<bool>,
        }
        let known = Known::deserialize(from)?;
        let none = [known.done, known.asks, known.failed] == [Some(false); 3];
        let before = if none { Tells::Off } else { Tells::default() };
        Ok(Self {
            threads: known.threads.unwrap_or(before),
            needed: known.needed,
            inside: known.inside,
            forge: known.forge.unwrap_or(true),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Done,
    Permission,
    Question,
    Failed,
    /// Its agent has used up what the subscription allows for now.
    Limit,
    Interrupted,
    /// The user began it and stayed somewhere else.
    Started,
}

impl Why {
    /// Never what was said: others may see the screen.
    pub fn text(self, texts: &Texts) -> &'static str {
        match self {
            Self::Done => texts.told_done,
            Self::Permission => texts.told_permission,
            Self::Question => texts.told_question,
            Self::Failed => texts.told_failed,
            Self::Limit => texts.told_limit,
            Self::Interrupted => texts.told_interrupted,
            Self::Started => texts.told_started,
        }
    }

    fn sound(self) -> Sound {
        if self == Self::Done { Sound::Done } else { Sound::Asks }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Told {
    pub thread: ThreadId,
    pub title: String,
    pub why: Why,
}

/// What happens outside of the window.
#[derive(Clone, Debug, PartialEq)]
pub enum Say {
    Show(Told),
    /// A guide through a pull request is ready, or was not written.
    Guide {
        run: crate::guides::Run,
        failed: bool,
    },
    Play(Sound),
    /// The user is back and sees for themself.
    Forget(Vec<ThreadId>),
}

/// Does one of them. Only a real window has it.
pub type Teller = Box<dyn Fn(Say)>;

impl App {
    /// Looks at an event before it is applied, because only a change is worth telling.
    pub fn tell(&mut self, event: &Event) {
        if let Some(told) = self.notice(event) {
            self.announce(told, true);
        }
    }

    pub fn announce(&mut self, told: Told, sounds: bool) {
        let wanted = self.settings.notices;
        let quiet = wanted.needed && told.why == Why::Done;
        let threads = if quiet { Tells::Off } else { wanted.threads };
        if let Some(teller) = self.teller.as_ref().filter(|_| sounds && threads.sounds()) {
            teller(Say::Play(told.why.sound()));
        }
        if self.focused {
            if wanted.inside && !self.sees(told.thread) {
                self.show_toast(told);
            }
        } else if threads.shows()
            && let Some(teller) = &self.teller
        {
            self.unseen.insert(told.thread);
            teller(Say::Show(told));
            self.count_unread();
        }
    }

    /// Whether it is in front of the user.
    pub fn sees(&self, thread: ThreadId) -> bool {
        self.focused && self.page.is_none() && self.open == Some(thread)
    }

    /// The user is back at the window, so nothing outside of it has to say more.
    pub fn forget_unseen(&mut self) {
        if self.unseen.is_empty() {
            return;
        }
        let unseen = std::mem::take(&mut self.unseen).into_iter().collect();
        if let Some(teller) = &self.teller {
            teller(Say::Forget(unseen));
        }
        self.count_unread();
    }

    /// It may have been deleted since.
    pub fn open_told(&mut self, thread: ThreadId) {
        if self.state.threads.contains_key(&thread) {
            self.go_to(thread);
        }
    }

    fn notice(&self, event: &Event) -> Option<Told> {
        match event {
            // One that is told again only says more.
            Event::RequestOpened(request) if self.state.requests.contains_key(&request.id) => None,
            Event::RequestOpened(request) => self.asked_by(request),
            Event::Turn(turn) => {
                let before = self.state.turns.get(&turn.thread)?;
                let ends = before.id == turn.id && before.state.is_active();
                ends.then(|| self.ended_by(turn))?
            }
            _ => None,
        }
    }

    pub fn asked_by(&self, request: &Request) -> Option<Told> {
        // What another agent asks for is answered where the user talks to the one that started it.
        let thread = self.tasks.get(&request.thread).copied().unwrap_or(request.thread);
        let why = if request.kind.wants_input() { Why::Question } else { Why::Permission };
        let title = self.state.threads.get(&thread)?.title.clone();
        Some(Told { thread, title, why })
    }

    /// What there is to say about a turn that has ended.
    pub fn ended_by(&self, turn: &Turn) -> Option<Told> {
        // Nobody asked for the second, so nobody waits for it.
        if self.tasks.contains_key(&turn.thread) || (turn.compacts && turn.on_its_own) {
            return None;
        }
        let thread = self.state.threads.get(&turn.thread)?;
        let why = match turn.state {
            TurnState::Finished => {
                // With a message waiting, the thread goes on by itself.
                let goes_on = !thread.queue.is_empty();
                let away = thread.state == crucible_proto::ThreadState::Archived
                    || thread.snoozed_until.is_some_and(|it| it > (self.clock)());
                (!goes_on && !away).then_some(Why::Done)
            }
            TurnState::Failed
                if turn.stopped_by().is_some()
                    || self.used_up_at(self.machine_of(Thing::Thread(thread.id)), &thread.account) =>
            {
                Some(Why::Limit)
            }
            TurnState::Failed => Some(Why::Failed),
            TurnState::Interrupted => Some(Why::Interrupted),
            _ => None,
        };
        Some(Told { thread: thread.id, title: thread.title.clone(), why: why? })
    }
}

/// How the user wants to hear of what.
pub fn rows(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let (texts, now, usual) = (look.texts, app.settings.notices, Wanted::default());
    let place = |it: Tells| TELLS.iter().position(|tells| *tells == it);
    let switch = [texts.off, texts.on];
    let threads = Pick {
        key: "notices",
        name: texts.thread_notices,
        detail: Some(texts.thread_notices_detail),
        choices: &[texts.off, texts.notices_only, texts.sound_only, texts.notices_and_sound],
        chosen: place(now.threads),
        usual: place(usual.threads).unwrap_or_default(),
        wide: 224.0,
        picture: None,
    };
    let needed = setting(
        look,
        "notices-needed",
        texts.notices_needed,
        Some(texts.notices_needed_detail),
        &switch,
        (Some(now.needed.into()), Some(usual.needed.into())),
        |app, choice, _| app.settings.notices.needed = choice == 1,
    );
    // There is nothing to choose from while nothing is told.
    let needed = if now.threads == Tells::Off { needed.disabled(true).opacity(size::OFF) } else { needed };
    vec![
        threads.build(app, look, layer, |app, at, _| {
            app.settings.notices.threads = TELLS[at.min(TELLS.len() - 1)];
        }),
        needed,
        setting(
            look,
            "notices-inside",
            texts.notices_inside,
            Some(texts.notices_inside_detail),
            &switch,
            (Some(now.inside.into()), Some(usual.inside.into())),
            |app, choice, _| app.settings.notices.inside = choice == 1,
        ),
        setting(
            look,
            "notices-forge",
            texts.notices_forge,
            Some(texts.notices_forge_detail),
            &switch,
            (Some(now.forge.into()), Some(usual.forge.into())),
            |app, choice, _| app.settings.notices.forge = choice == 1,
        ),
    ]
}
