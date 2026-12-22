//! Newer versions of Crucible: whether there is one, how much of it is loaded, and putting it in place.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rune::Tx;
use rune_update::model::{InstallKind, LinuxPkgKind, TargetArch, TargetOs, TargetPlatform};
use rune_update::transport::{Transport, UreqTransport};
use serde::{Deserialize, Serialize};

mod install;
pub mod sign;
mod source;

use crate::app::App;
use crate::reason::own;
use install::{Refused, Way};
use source::Source;
pub use source::{Offer, page};

use crucible_proto::Time;

/// How long after the start it is looked for the first time, and how long until the next time.
const FIRST: Time = 15_000;
const AGAIN: Time = 4 * 60 * 60_000;

/// Which versions someone wants.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Track {
    #[default]
    Stable,
    Preview,
}

impl Track {
    pub const ALL: [Self; 2] = [Self::Stable, Self::Preview];
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Idle,
    Looking,
    /// Nothing newer was there.
    Current,
    Offered(Offer),
    /// With how much is there, in percent.
    Loading(Offer, u8),
    /// In this file.
    Loaded(Offer, PathBuf),
}

/// What did not work the last time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Broken {
    Loading,
    Installing,
}

/// What a thread that looks or loads has to say.
#[derive(Debug)]
pub enum Step {
    Found(Result<Option<Offer>, String>),
    Came(u8),
    Loaded(Result<PathBuf, String>),
}

/// Brings a step to the window, with the number of what it belongs to.
pub type Say = Arc<dyn Fn(u64, Step) + Send + Sync>;

pub struct Updates {
    source: Option<Arc<Source>>,
    way: Way,
    pub stage: Stage,
    pub broken: Option<Broken>,
    /// The user is asked whether the window may start anew.
    pub asked: bool,
    folder: PathBuf,
    say: Option<Say>,
    /// What came from anything started earlier does not count any more.
    number: u64,
    /// Whether the user wants to know how it ended.
    wanted: bool,
    due: Time,
}

impl Default for Updates {
    fn default() -> Self {
        Self {
            source: None,
            way: Way::ByHand,
            stage: Stage::Idle,
            broken: None,
            asked: false,
            folder: PathBuf::new(),
            say: None,
            number: 0,
            wanted: false,
            due: Time::MAX,
        }
    }
}

fn platform() -> Option<TargetPlatform> {
    let (os, arch) = (TargetOs::current()?, TargetArch::current()?);
    let install = match os {
        TargetOs::Linux => InstallKind::Linux(LinuxPkgKind::AppImage),
        TargetOs::Macos => InstallKind::MacosApp,
        TargetOs::Windows => InstallKind::WindowsBundle,
    };
    Some(TargetPlatform { os, arch, install })
}

impl Updates {
    /// Whether this build looks for newer ones at all.
    pub fn on(&self) -> bool {
        self.source.is_some()
    }

    /// Whether Crucible puts a newer version in place itself.
    pub fn by_itself(&self) -> bool {
        self.way != Way::ByHand
    }

    pub fn busy(&self) -> bool {
        matches!(self.stage, Stage::Looking | Stage::Loading(..))
    }

    /// The version that could be there soon.
    pub fn offer(&self) -> Option<&Offer> {
        match &self.stage {
            Stage::Offered(offer) | Stage::Loading(offer, _) | Stage::Loaded(offer, _) => Some(offer),
            _ => None,
        }
    }

    fn follow(&mut self, track: Track, keys: Vec<[u8; 32]>, transport: Arc<dyn Transport>) {
        if let Some(source) = &self.source {
            source.stop();
        }
        let version = env!("CARGO_PKG_VERSION");
        self.number += 1;
        (self.stage, self.broken, self.asked) = (Stage::Idle, None, false);
        self.source = Source::new(track, keys, version, self.folder.clone(), transport).map(Arc::new);
    }

    /// Does `work` beside the window.
    fn start(&mut self, work: impl FnOnce(&Source, &dyn Fn(Step)) + Send + 'static) {
        let (Some(source), Some(say)) = (self.source.clone(), self.say.clone()) else { return };
        self.number += 1;
        let number = self.number;
        std::thread::spawn(move || work(&source, &|step| say(number, step)));
    }
}

impl App {
    /// Looks for newer versions from now on, if this build can tell whose they are.
    pub fn await_updates(&mut self, data: &Path, say: Say) {
        // Whoever builds it does not want it replaced.
        if cfg!(debug_assertions) {
            return;
        }
        self.updates.folder = data.join("updates");
        self.updates.say = Some(say);
        self.updates.way = Way::of_this();
        self.updates.due = (self.clock)() + FIRST;
        let transport = Arc::new(UreqTransport::new());
        self.updates.follow(self.settings.track, source::own_keys(), transport);
    }

    pub fn follow_track(&mut self, track: Track) {
        if track == self.settings.track {
            return;
        }
        self.settings.track = track;
        if self.updates.on() {
            let transport = Arc::new(UreqTransport::new());
            self.updates.follow(track, source::own_keys(), transport);
            self.look_for_update(false);
        }
    }

    /// Looks again once in a while, but not for something that is already known.
    pub fn keep_updated(&mut self, now: Time) {
        if self.updates.on() && now >= self.updates.due && !self.updates.busy() {
            self.updates.due = now + AGAIN;
            if self.updates.offer().is_none() {
                self.look_for_update(false);
            }
        }
    }

    fn look_for_update(&mut self, wanted: bool) {
        let Some(platform) = platform().filter(|_| self.updates.on()) else { return };
        self.updates.wanted = wanted;
        self.updates.stage = Stage::Looking;
        self.updates.start(move |source, say| say(Step::Found(source.look(platform))));
    }

    /// The one thing there is to do about updates right now: look, load, or put in place after a question.
    pub fn go_on_updating(&mut self, tx: &mut Tx) {
        match self.updates.stage.clone() {
            Stage::Looking | Stage::Loading(..) => {}
            Stage::Idle | Stage::Current => {
                self.look_for_update(true);
                self.look_for_programs();
            }
            Stage::Offered(offer) if !self.updates.by_itself() => drop(tx.open_url(&page(&offer.version))),
            Stage::Offered(_) => self.load_update(),
            Stage::Loaded(..) => self.updates.asked = true,
        }
    }

    pub fn load_update(&mut self) {
        let Stage::Offered(offer) = self.updates.stage.clone() else { return };
        self.updates.broken = None;
        self.updates.stage = Stage::Loading(offer.clone(), 0);
        self.updates.start(move |source, say| {
            say(Step::Loaded(source.fetch(&offer, |percent| say(Step::Came(percent)))));
        });
    }

    /// Ends this window, and the new version goes on where it was.
    pub fn install_update(&mut self, tx: &mut Tx) {
        self.updates.asked = false;
        let Stage::Loaded(offer, file) = &self.updates.stage else { return };
        match self.updates.way.install(offer, file) {
            Ok(()) => {
                self.save();
                tx.quit();
            }
            Err(refused) => {
                let texts = self.texts(self.language.as_deref());
                let why = match refused {
                    Refused::Busy => texts.newer_busy.to_owned(),
                    Refused::Failed(said) => said,
                };
                self.updates.broken = Some(Broken::Installing);
                self.problem = Some(own(&format!("{}: {why}", texts.newer_not_installed)));
            }
        }
    }

    pub fn update_heard(&mut self, number: u64, step: Step) {
        if number != self.updates.number {
            return;
        }
        let texts = self.texts(self.language.as_deref());
        let updates = &mut self.updates;
        let mut problem = None;
        updates.stage = match (std::mem::take(&mut updates.stage), step) {
            (Stage::Looking, Step::Found(Ok(offer))) => offer.map_or(Stage::Current, Stage::Offered),
            (Stage::Looking, Step::Found(Err(said))) => {
                // Without a network nobody wants to hear of it every few hours.
                problem = updates.wanted.then(|| format!("{}: {said}", texts.newer_not_looked));
                Stage::Idle
            }
            (Stage::Loading(offer, _), Step::Came(percent)) => Stage::Loading(offer, percent),
            (Stage::Loading(offer, _), Step::Loaded(Ok(file))) => Stage::Loaded(offer, file),
            (Stage::Loading(offer, _), Step::Loaded(Err(said))) => {
                updates.broken = Some(Broken::Loading);
                problem = Some(format!("{}: {said}", texts.newer_not_loaded));
                Stage::Offered(offer)
            }
            (stage, _) => stage,
        };
        if let Some(said) = problem {
            self.problem = Some(own(&said));
        }
    }
}

/// How far an update is in a picture.
#[derive(Clone, Copy)]
pub enum Shown {
    Offered,
    Loading,
    Loaded,
}

impl Updates {
    /// For pictures: nothing is looked for.
    pub fn still(shown: Shown) -> Self {
        let offer = Offer::still("0.2.0");
        let stage = match shown {
            Shown::Offered => Stage::Offered(offer),
            Shown::Loading => Stage::Loading(offer, 62),
            Shown::Loaded => Stage::Loaded(offer, PathBuf::new()),
        };
        Self {
            source: Some(Arc::new(Source::still())),
            way: Way::Setup(PathBuf::new()),
            stage,
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests;
