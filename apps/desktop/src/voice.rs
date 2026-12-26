//! Dictation: what is said into the microphone becomes text in the message that is written. How it behaves is taken
//! from T3 Code, see tools/licenses.toml.
//!
//! This keeps where a dictation stands. What it takes to record, to download the model and to run it lies behind
//! [`Works`], so that pictures and tests get by without any of it.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use crucible_kit::Texts;
use crucible_proto::{Delivery, ThreadId, Time};
use crucible_voice::microphone::Trouble;
use rune::{Key, KeyEvent, TextEdit, Tx};
use serde::{Deserialize, Serialize};

mod draw;
mod live;
mod meter;
mod wave;
mod works;

pub use draw::{BARS, button, far_pill, pill, wave, why, wide};
pub use live::Reach;
pub use works::Real;

use crate::app::App;
use crate::toasts::Tone;

/// How long it says that nothing was heard.
const SHORTLY: Time = 2_500;

/// What the user chose about it, as it is kept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wanted {
    pub on: bool,
    /// By its name. The one of the system without.
    pub microphone: Option<String>,
    /// The code of what is spoken. Found out without.
    pub language: Option<String>,
}

impl Default for Wanted {
    fn default() -> Self {
        Self { on: true, microphone: None, language: None }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Idle,
    /// The engine and the model come from the network.
    Loading {
        done: u64,
        total: u64,
    },
    Checking,
    /// The microphone opens.
    Starting,
    Recording {
        since: Time,
    },
    Transcribing,
    /// Nothing was said, which is shown until then.
    Nothing(Time),
    Failed(Failure),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    Microphone(Trouble),
    /// The recording is still there, to try it again.
    Text,
    /// The same, and it cannot work before Windows has what programs in C++ need.
    Runtime,
    Download(Hitch),
}

/// Why a download did not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hitch {
    Network,
    /// So many bytes more are needed on the drive.
    Space(u64),
    Damaged,
    /// Another window is at it.
    Busy,
    Disk,
}

/// What came of something that was begun.
#[derive(Clone, Debug)]
pub enum Step {
    Came {
        done: u64,
        total: u64,
    },
    Checking,
    /// The model is there.
    Installed,
    NotInstalled(Hitch),
    /// The microphone gives its first sound.
    Began,
    Level(f32),
    Recorded(Arc<Vec<f32>>),
    Silent(Trouble),
    Heard(String),
    NotHeard(Failure),
    /// Counts whatever was begun since.
    Seen(Seen),
}

/// What there is on this computer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub microphones: Vec<String>,
    /// The one the system uses.
    pub usual: Option<String>,
    pub installed: bool,
    /// What is taken on the drive, also by half a download.
    pub bytes: u64,
}

/// Brings a step to the window, with the number of the dictation it belongs to.
pub type Say = Arc<dyn Fn(u64, Step) + Send + Sync>;

/// What is done outside of the window's own state. Nothing here waits.
pub trait Works: Send + Sync {
    fn installed(&self) -> bool;
    /// How much is downloaded.
    fn bytes(&self) -> u64;
    fn download(&self, number: u64);
    fn cancel(&self);
    /// Gets the engine ready for the next recording.
    fn warm(&self);
    fn record(&self, number: u64, microphone: Option<String>);
    /// Ends the recording and hands it over.
    fn stop(&self);
    /// Drops the recording.
    fn discard(&self);
    fn hear(&self, number: u64, language: Option<&str>, samples: Arc<Vec<f32>>);
    /// The same for what is recorded from that sample on, while it goes on. `None` when that is too little.
    fn read(&self, number: u64, language: Option<&str>, from: usize) -> Option<Reach>;
    /// Nobody waits for that text any more.
    fn leave(&self, number: u64);
    fn remove(&self);
    /// Looks for microphones and for what is installed.
    fn look(&self);
}

/// The draft a dictation belongs to. It stays with it when another thread is opened.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    Thread(ThreadId),
    /// A new thread that is not sent yet.
    Unsent(ThreadId),
}

/// A recording as long as this is not thrown away without a question.
const LONG: Time = 10_000;

#[derive(Default)]
pub struct Voice {
    pub wanted: Wanted,
    pub stage: Stage,
    pub seen: Seen,
    /// How high the line was, from 0 to 1, the latest last.
    pub levels: VecDeque<f32>,
    meter: meter::Meter,
    pub wave: wave::Wave,
    works: Option<Arc<dyn Works>>,
    /// What came from an earlier one does not count any more.
    number: u64,
    /// The last number that was given, also to a reading.
    last: u64,
    live: live::Live,
    spot: Option<Spot>,
    /// Sends the message this way once the text is there.
    then: Option<Delivery>,
    /// To try it again when it did not become text.
    recorded: Option<Arc<Vec<f32>>>,
    /// Whether a long recording is really to be thrown away is asked right now.
    pub asks_away: bool,
}

impl Voice {
    /// Whether there is a button for it.
    pub fn on(&self) -> bool {
        self.wanted.on && self.there()
    }

    /// Whether this computer can do it at all.
    pub fn there(&self) -> bool {
        self.works.is_some()
    }

    pub fn bytes(&self) -> u64 {
        self.works.as_ref().map_or(0, |it| it.bytes())
    }

    pub fn loads(&self) -> bool {
        matches!(self.stage, Stage::Loading { .. } | Stage::Checking)
    }

    /// Whether text is still to come.
    pub fn busy(&self) -> bool {
        matches!(self.stage, Stage::Starting | Stage::Recording { .. } | Stage::Transcribing)
    }

    /// Whether the message goes out as soon as the text is there.
    pub fn sends(&self) -> bool {
        self.then.is_some()
    }

    /// Whether what is dictated belongs to this new thread.
    pub fn is_for_unsent(&self, id: ThreadId) -> bool {
        // Also while it can be tried again.
        let awaited = self.busy() || matches!(self.stage, Stage::Failed(Failure::Text | Failure::Runtime));
        awaited && self.spot == Some(Spot::Unsent(id))
    }

    fn begin(&mut self, stage: Stage) -> u64 {
        self.last += 1;
        self.number = self.last;
        (self.stage, self.then) = (stage, None);
        self.live.forget();
        self.number
    }

    fn download(&mut self) {
        let total = self.bytes();
        let number = self.begin(Stage::Loading { done: 0, total });
        if let Some(works) = &self.works {
            works.download(number);
        }
    }

    fn hear(&mut self, samples: Arc<Vec<f32>>) {
        let then = self.then;
        let number = self.begin(Stage::Transcribing);
        (self.then, self.recorded) = (then, Some(samples.clone()));
        if let Some(works) = &self.works {
            // What was read for good is not read again.
            let rest = match self.live.from {
                0 => samples,
                from => Arc::new(samples.get(from..).unwrap_or_default().to_vec()),
            };
            works.hear(number, self.wanted.language.as_deref(), rest);
        }
    }

    /// Reads what was said so far, if it is time for that.
    fn read(&mut self, now: Time) {
        if !matches!(self.stage, Stage::Recording { .. }) || !self.live.wants(now) {
            return;
        }
        let Some(works) = &self.works else { return };
        let number = self.last + 1;
        if let Some(reach) = works.read(number, self.wanted.language.as_deref(), self.live.from) {
            self.last = number;
            self.live.ask(number, reach, now);
        }
    }

    /// Lets go of whatever goes on.
    fn drop_all(&mut self) {
        let reading = self.live.forget();
        if let Some(works) = &self.works {
            if let Some(number) = reading {
                works.leave(number);
            }
            match self.stage {
                Stage::Loading { .. } | Stage::Checking => works.cancel(),
                Stage::Starting | Stage::Recording { .. } => works.discard(),
                Stage::Transcribing => works.leave(self.number),
                Stage::Idle | Stage::Nothing(_) | Stage::Failed(_) => {}
            }
        }
        self.begin(Stage::Idle);
        self.asks_away = false;
        (self.recorded, self.spot) = (None, None);
        self.live = live::Live::default();
        self.levels.clear();
    }
}

impl App {
    /// From now on there is a microphone and an engine.
    pub fn await_voice(&mut self, works: Arc<dyn Works>) {
        self.voice.works = Some(works);
    }

    #[cfg(test)]
    pub fn voice_number(&self) -> u64 {
        self.voice.number
    }

    fn voice_spot(&self) -> Spot {
        self.open.map_or_else(|| Spot::Unsent(self.writing_id()), Spot::Thread)
    }

    /// Whether what is dictated goes into the message in front of the user.
    pub fn dictates_here(&self) -> bool {
        self.voice.busy() && self.voice.spot == Some(self.voice_spot())
    }

    /// Whether sending waits for what is being said.
    pub fn sends_spoken(&self) -> bool {
        self.dictates_here() && !self.voice.sends()
    }

    /// Which thread the dictation belongs to, when another one is open.
    pub fn dictates_for(&self, texts: &Texts) -> Option<String> {
        match self.voice.spot.filter(|_| self.voice.busy() && !self.dictates_here())? {
            Spot::Thread(id) => {
                self.state.threads.get(&id).map(|it| texts.voice_for.replacen("{}", &it.title, 1))
            }
            Spot::Unsent(_) => Some(texts.voice_for_new.to_owned()),
        }
    }

    /// Opens the thread that is dictated into.
    pub fn go_where_dictated(&mut self) {
        match self.voice.spot {
            Some(Spot::Thread(id)) => self.open(id),
            Some(Spot::Unsent(id)) => self.open_unsent(id),
            None => {}
        }
    }

    /// Whether the keys for it do something. A dictation can be stopped from anywhere.
    pub fn can_dictate(&self) -> bool {
        let here = self.page.is_none() && self.palette.is_none() && self.board.is_none();
        self.voice.on() && (self.voice.busy() || here && self.question().is_none())
    }

    /// The button and its keys: downloads what is missing, begins, and stops.
    pub fn press_voice(&mut self, tx: &mut Tx) {
        if !self.can_dictate() {
            return;
        }
        match self.voice.stage {
            Stage::Idle | Stage::Nothing(_) | Stage::Failed(Failure::Microphone(_)) => self.dictate(tx),
            Stage::Failed(Failure::Download(_)) => self.voice.download(),
            Stage::Failed(Failure::Text | Failure::Runtime) => self.transcribe_again(),
            Stage::Starting => self.leave_voice(),
            Stage::Recording { .. } => self.stop_recording(None),
            Stage::Loading { .. } | Stage::Checking | Stage::Transcribing => {}
        }
    }

    fn dictate(&mut self, tx: &mut Tx) {
        let Some(works) = self.voice.works.clone() else { return };
        if !works.installed() {
            self.voice.download();
            return;
        }
        let number = self.voice.begin(Stage::Starting);
        (self.voice.spot, self.voice.recorded) = (Some(self.voice_spot()), None);
        self.voice.live = live::Live::default();
        self.voice.levels.clear();
        self.voice.wave.begin(self.voice_spot());
        self.voice.meter = meter::Meter::default();
        works.record(number, self.voice.wanted.microphone.clone());
        // While something is said.
        works.warm();
        // Enter and Escape are about it from now on.
        self.write(tx);
    }

    fn stop_recording(&mut self, then: Option<Delivery>) {
        self.voice.then = then;
        match self.voice.stage {
            Stage::Recording { .. } => {
                self.voice.stage = Stage::Transcribing;
                if let Some(works) = &self.voice.works {
                    works.stop();
                }
            }
            // Nothing can have been said yet.
            Stage::Starting => self.leave_voice(),
            _ => {}
        }
    }

    pub fn transcribe_again(&mut self) {
        if let Some(samples) = self.voice.recorded.clone() {
            self.voice.hear(samples);
        }
    }

    /// Discards a recording, cancels a download or puts away what went wrong.
    pub fn leave_voice(&mut self) {
        let spot = self.voice.spot;
        // When it only went wrong at the end, the words that are there are better than none.
        if self.voice.busy() {
            let mut live = std::mem::take(&mut self.voice.live);
            self.in_spot(spot, |draft| live.take_out(draft));
            self.voice.live = live;
            self.voice.wave.drop_words();
        }
        self.voice.drop_all();
        self.tidy(spot);
    }

    /// Escape, where nothing lies above the message.
    pub fn voice_key(&mut self, key: &KeyEvent) -> bool {
        let shown = self.voice.busy() || matches!(self.voice.stage, Stage::Nothing(_) | Stage::Failed(_));
        let leaves = key.key == Key::Escape && shown && !self.covered();
        let long = matches!(self.voice.stage, Stage::Recording { since } if (self.clock)().saturating_sub(since) >= LONG);
        if leaves && long && !self.voice.asks_away {
            self.voice.asks_away = true;
        } else if leaves {
            self.leave_voice();
        }
        leaves
    }

    /// Before a message is sent. Whether it is to wait for what is being said.
    pub fn send_spoken(&mut self, delivery: Delivery) -> bool {
        if !self.dictates_here() {
            return false;
        }
        if self.voice.stage == Stage::Starting {
            self.leave_voice();
            return false;
        }
        self.stop_recording(Some(delivery));
        true
    }

    pub fn voice_heard(&mut self, number: u64, step: Step, tx: &mut Tx) {
        if let Step::Seen(seen) = step {
            self.voice.seen = seen;
            return;
        }
        if self.voice.live.awaits(number) {
            return self.voice_read(step);
        }
        if number != self.voice.number {
            return;
        }
        let voice = &mut self.voice;
        match step {
            Step::Seen(_) => {}
            Step::Came { done, total } => voice.stage = Stage::Loading { done, total },
            Step::Checking => voice.stage = Stage::Checking,
            Step::Installed => {
                voice.stage = Stage::Idle;
                // The first time takes longest, so that does not wait for the first recording.
                if let Some(works) = &voice.works {
                    works.warm();
                }
                self.look_at_voice();
                let texts = self.texts(self.language.as_deref());
                let detail = Some(texts.voice_ready_detail.to_owned());
                self.say(texts.voice_ready.to_owned(), detail, Tone::Good);
            }
            Step::NotInstalled(hitch) => {
                voice.stage = Stage::Failed(Failure::Download(hitch));
                self.look_at_voice();
            }
            Step::Began if voice.stage == Stage::Starting => {
                voice.asks_away = false;
                voice.stage = Stage::Recording { since: (self.clock)() };
            }
            Step::Began => {}
            Step::Level(level) => {
                voice.levels.push_back(voice.meter.height(level));
                while voice.levels.len() > BARS {
                    voice.levels.pop_front();
                }
                voice.live.level(level);
                let now = (self.clock)();
                voice.read(now);
            }
            // Also when it became too long to go on.
            Step::Recorded(samples) => voice.hear(samples),
            Step::Silent(trouble) => self.fail_voice(Failure::Microphone(trouble)),
            Step::NotHeard(failure) => self.fail_voice(failure),
            Step::Heard(text) => self.take_spoken(text.trim(), tx),
        }
    }

    fn tidy(&mut self, spot: Option<Spot>) {
        if let Some(Spot::Unsent(id)) = spot
            && !self.voice.is_for_unsent(id)
        {
            self.drop_if_empty(id);
        }
    }

    fn fail_voice(&mut self, failure: Failure) {
        self.voice.begin(Stage::Failed(failure));
        let spot = self.voice.spot;
        self.tidy(spot);
    }

    /// Calls `with` with the draft that is dictated into. `None` when it is gone.
    fn in_spot<T>(&mut self, spot: Option<Spot>, with: impl FnOnce(&mut TextEdit) -> T) -> Option<T> {
        let key = match spot? {
            Spot::Thread(id) if self.state.threads.contains_key(&id) => Some(id),
            Spot::Unsent(id) if self.is_writing(id) => None,
            Spot::Unsent(id) => {
                let words = self.unsent_words(id)?;
                let mut draft = TextEdit::new(words.as_str());
                draft.set_caret(words.len());
                let done = with(&mut draft);
                words.clone_from(&draft.text);
                return Some(done);
            }
            Spot::Thread(_) => return None,
        };
        Some(with(self.drafts.entry(key).or_insert_with(|| TextEdit::new(""))))
    }

    /// What was said so far, while it goes on.
    fn voice_read(&mut self, step: Step) {
        let Step::Heard(text) = step else {
            return self.voice.live.fail();
        };
        let now = (self.clock)();
        let mut live = std::mem::take(&mut self.voice.live);
        let mut wave = std::mem::take(&mut self.voice.wave);
        self.in_spot(self.voice.spot, |draft| {
            // Nothing moves under somebody who puts a letter together. The next reading brings it.
            if !live.follow(draft) || draft.is_composing() {
                live.later(now);
            } else if let Some((said, to)) = live.read(text.trim(), now) {
                put(&mut live, &mut wave, draft, &said, to);
            }
        });
        self.voice.wave = wave;
        // Also when the draft is gone.
        live.forget();
        self.voice.live = live;
    }

    fn take_spoken(&mut self, text: &str, tx: &mut Tx) {
        let mut live = std::mem::take(&mut self.voice.live);
        let spot = self.voice.spot;
        if self.in_spot(spot, |draft| live.follow(draft)) == Some(false) {
            // The user has changed what this would replace, so only what came after that is read.
            self.voice.live = live;
            return self.transcribe_again();
        }
        let (then, here) = (self.voice.then.take(), self.dictates_here());
        self.voice.stage = Stage::Idle;
        self.voice.drop_all();
        if text.is_empty() && !live.any() {
            let until = (self.clock)() + SHORTLY;
            self.voice.stage = Stage::Nothing(until);
            tx.wake_after(Duration::from_millis(SHORTLY));
            self.tidy(spot);
            return;
        }
        if !text.is_empty() {
            let said = live.with_head(text);
            let mut wave = std::mem::take(&mut self.voice.wave);
            let there = self.in_spot(spot, |draft| put(&mut live, &mut wave, draft, &said, 0)).is_some();
            self.voice.wave = wave;
            if !there {
                // What it was for is gone. The words are not.
                let all = live.all(text);
                let draft = self.drafts.entry(self.open).or_insert_with(|| TextEdit::new(""));
                live::Live::default().put(draft, &all, 0);
            }
        }
        self.save();
        // In a thread that was left, the user looks at it first.
        if let Some(delivery) = then.filter(|_| here) {
            self.send_as(delivery);
        }
    }

    pub fn look_at_voice(&self) {
        if let Some(works) = &self.voice.works {
            works.look();
        }
    }

    pub fn turn_voice(&mut self, on: bool) {
        self.voice.wanted.on = on;
        if !on {
            self.leave_voice();
        }
    }

    pub fn load_voice(&mut self) {
        if self.voice.there() && !self.voice.loads() && !self.voice.busy() {
            self.voice.download();
        }
    }

    pub fn remove_voice(&mut self) {
        self.leave_voice();
        if let Some(works) = &self.voice.works {
            works.remove();
        }
    }

    /// Whether the window has to be drawn again.
    pub fn keep_voice(&mut self, now: Time, tx: &mut Tx) -> bool {
        let Stage::Nothing(until) = self.voice.stage else { return false };
        if now < until {
            tx.wake_after(Duration::from_millis(until - now));
            return false;
        }
        self.voice.stage = Stage::Idle;
        true
    }
}

/// Puts the words into the draft, and lets those that are new come out of the wave.
fn put(live: &mut live::Live, wave: &mut wave::Wave, draft: &mut TextEdit, said: &str, to: usize) {
    let before = live.words().map(|it| it.0.to_owned()).unwrap_or_default();
    live.put(draft, said, to);
    if let Some((_, range)) = live.words() {
        wave.say(&before, draft, range);
    }
}

/// What is said with a space before and after it, where the text around it needs one.
fn spaced(before: &str, said: &str, after: &str) -> String {
    let opens =
        |it: char| it.is_whitespace() || matches!(it, '(' | '[' | '{' | '"' | '„' | '“' | '«' | '\'' | '`');
    let ahead = before.chars().next_back().is_some_and(|it| !opens(it));
    let behind = after.chars().next().is_some_and(char::is_alphanumeric);
    format!("{}{said}{}", if ahead { " " } else { "" }, if behind { " " } else { "" })
}

/// Something to show, as if a dictation had got there.
#[cfg(any(test, debug_assertions))]
pub fn still(app: &mut App, stage: Stage) {
    let spot = app.voice_spot();
    app.voice.spot = Some(spot);
    app.voice.stage = stage;
    if app.voice.busy() {
        app.voice.wave.begin(spot);
        app.voice.wave.plays = true;
    }
}

/// The same with words that were just understood.
#[cfg(any(test, debug_assertions))]
pub fn still_words(app: &mut App, words: &str) {
    let mut wave = std::mem::take(&mut app.voice.wave);
    put(&mut live::Live::default(), &mut wave, app.draft_mut(), words, 0);
    app.voice.wave = wave;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spaces_stand_where_words_would_touch() {
        for (before, after, whole) in [
            ("", "", "said"),
            ("One.", "", " said"),
            ("One ", "two", "said "),
            ("(", ")", "said"),
            ("One", ", two", " said"),
            ("Zeile\n", "", "said"),
        ] {
            assert_eq!(spaced(before, "said", after), whole);
        }
    }
}
