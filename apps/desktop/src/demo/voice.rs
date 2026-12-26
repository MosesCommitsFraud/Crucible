//! Dictation in each of its states, without a microphone, an engine or a network.

use std::sync::Arc;

use crucible_proto::ThreadId;
use crucible_voice::microphone::Trouble;

use super::{Scene, harbor};
use crate::app::App;
use crate::settings::Page;
use crate::voice::{BARS, Failure, Hitch, Reach, Seen, Stage, Works, still, still_words};

/// Does nothing of what it is asked for.
struct Still;

const BYTES: u64 = 2_370_588_581;

impl Works for Still {
    fn installed(&self) -> bool {
        true
    }

    fn bytes(&self) -> u64 {
        BYTES
    }

    fn download(&self, _: u64) {}
    fn cancel(&self) {}
    fn warm(&self) {}
    fn record(&self, _: u64, _: Option<String>) {}
    fn stop(&self) {}
    fn discard(&self) {}
    fn hear(&self, _: u64, _: Option<&str>, _: Arc<Vec<f32>>) {}
    fn read(&self, _: u64, _: Option<&str>, _: usize) -> Option<Reach> {
        None
    }
    fn leave(&self, _: u64) {}
    fn remove(&self) {}
    fn look(&self) {}
}

pub const SCENES: &[Scene] = &[
    ("voice", |app| begun(app, Stage::Idle)),
    ("voice-loading", |app| begun(app, Stage::Loading { done: 995_000_000, total: BYTES })),
    ("voice-checking", |app| begun(app, Stage::Checking)),
    ("voice-starting", |app| begun(app, Stage::Starting)),
    ("voice-recording", recording),
    ("voice-words", |app| {
        recording(app);
        still_words(app, "and tell me which of the tests are slow, then we look at the first one together");
    }),
    ("voice-recording-discard", |app| {
        recording(app);
        app.voice.asks_away = true;
    }),
    ("voice-recording-elsewhere", |app| {
        recording(app);
        app.open(named(app, "Rewrite the quickstart"));
    }),
    ("voice-recording-working", |app| {
        recording(app);
        app.open(named(app, "Dark mode"));
    }),
    ("voice-recording-asked", |app| {
        recording(app);
        app.open(named(app, "Speed up zsh"));
    }),
    ("voice-recording-unsent", |app| {
        begun(app, Stage::Idle);
        let open = app.open;
        app.new_thread(None);
        said(app);
        app.open(open.expect("it was shown"));
    }),
    ("voice-recording-settings", |app| {
        recording(app);
        app.show_page(Page::General);
    }),
    ("voice-recording-pulls", |app| {
        recording(app);
        app.show_pulls();
    }),
    ("voice-transcribing", |app| begun(app, Stage::Transcribing)),
    ("voice-sending", |app| {
        recording(app);
        app.send();
    }),
    ("voice-nothing", |app| {
        begun(app, Stage::Idle);
        still(app, Stage::Nothing((app.clock)() + 60_000));
    }),
    ("voice-blocked", |app| begun(app, Stage::Failed(Failure::Microphone(Trouble::Blocked)))),
    ("voice-failed", |app| begun(app, Stage::Failed(Failure::Text))),
    ("voice-runtime", |app| begun(app, Stage::Failed(Failure::Runtime))),
    ("voice-full", |app| begun(app, Stage::Failed(Failure::Download(Hitch::Space(1_300_000_000))))),
    ("voice-page", |app| page(app, true, BYTES)),
    ("voice-page-missing", |app| page(app, false, 0)),
    ("voice-page-half", |app| page(app, false, 995_000_000)),
    ("voice-page-loading", |app| {
        page(app, false, 995_000_000);
        app.voice.stage = Stage::Loading { done: 995_000_000, total: BYTES };
    }),
    ("voice-page-failed", |app| {
        page(app, false, 995_000_000);
        app.voice.stage = Stage::Failed(Failure::Download(Hitch::Network));
    }),
    ("voice-page-none", |app| {
        harbor::show(app, "Dark mode for the notes editor");
        app.page = Some(Page::Voice);
    }),
];

fn begun(app: &mut App, stage: Stage) {
    harbor::show(app, "Sync offline edits on reconnect");
    give(app);
    app.draft_mut().insert("Go on with the next step");
    still(app, stage);
}

fn recording(app: &mut App) {
    begun(app, Stage::Idle);
    said(app);
}

/// Somebody has been speaking for a while.
fn said(app: &mut App) {
    let since = (app.clock)().saturating_sub(17_200);
    still(app, Stage::Recording { since });
    let loud = |at: usize| {
        let at = at as f32;
        ((at * 0.9).sin() * (at * 0.31).cos()).abs() * 0.7 * (0.4 + (at * 0.13).sin().abs())
    };
    app.voice.levels = (0..BARS).map(loud).collect();
}

fn page(app: &mut App, installed: bool, bytes: u64) {
    begun(app, Stage::Idle);
    app.voice.seen = Seen {
        microphones: vec!["Headset (Studio 2)".into(), "Microphone Array".into()],
        usual: Some("Microphone Array".into()),
        installed,
        bytes,
    };
    app.page = Some(Page::Voice);
}

fn named(app: &App, title: &str) -> ThreadId {
    let mut threads = app.state.threads.values();
    threads.find(|it| it.title.starts_with(title)).expect("it is one of the threads").id
}

/// As if this computer could do it.
pub fn give(app: &mut App) {
    app.await_voice(Arc::new(Still));
}

/// A thread of the made-up state, for tests.
#[cfg(test)]
pub fn other(app: &App) -> ThreadId {
    app.state.threads.values().find(|it| Some(it.id) != app.open).expect("there is another one").id
}
