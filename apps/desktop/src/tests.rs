//! The window against a real daemon with a scripted provider, without a display.

#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crucible_agent::Provider;
use crucible_agent::scripted::Scripted;
use crucible_client::{Client, Profile, Update};
use crucible_proto::*;
use crucibled::{Home, Providers, serve};
use rune::{ElementInfo, Env, Key, KeyEvent, Mods, Runtime, TextEdit};

use crate::app::{App, Connection};
use crate::link::{Link, News};
use crate::{demo, window};

const SIZE: (f32, f32) = (1280.0, 820.0);

struct Window {
    rt: Runtime<App>,
    now: f64,
}

impl Window {
    fn new(prepare: impl FnOnce(&mut App)) -> Self {
        let mut rt = window().headless_runtime(SIZE, Env::new(true, 1.0));
        prepare(&mut rt.state);
        let mut window = Self { rt, now: 0.0 };
        window.frame();
        window
    }

    /// Connected to a daemon that runs inside this test.
    fn connected(profile: &Profile) -> Self {
        let app = window();
        let handle = app.handle();
        let news = move |it| handle.update(move |app: &mut App, _| app.hear(it));
        let mut rt = app.headless_runtime(SIZE, Env::new(true, 1.0));
        rt.state.link = Some(Link::start(profile.clone(), |_| Ok(()), news).unwrap());
        let mut window = Self { rt, now: 0.0 };
        window.until(|app| app.connection == Connection::Connected && !app.accounts.is_empty());
        window
    }

    /// As after choosing a folder and trusting it.
    fn in_project(profile: &Profile, folder: &Path) -> Self {
        let mut window = Self::connected(profile);
        window.rt.state.add_project(folder);
        window.until(|app| app.untrusted().is_some());
        window.click("/trust-yes");
        window.until(|app| app.project().is_some() && app.untrusted().is_none());
        window
    }

    fn frame(&mut self) {
        self.now += 1.0 / 60.0;
        self.rt.frame(self.now);
    }

    /// Draws frames until the daemon's news make `done` true. Fails instead of hanging.
    fn until(&mut self, done: impl Fn(&App) -> bool) {
        let start = Instant::now();
        loop {
            self.frame();
            if done(&self.rt.state) {
                break;
            }
            let problem = self.rt.state.problem.as_deref();
            assert!(start.elapsed() < Duration::from_secs(20), "it took too long, problem: {problem:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
        self.frame();
    }

    fn shows(&self, text: &str) -> bool {
        self.rt
            .elements()
            .iter()
            .any(|it| !it.exiting && it.text.as_deref().is_some_and(|it| it.contains(text)))
    }

    fn rect(&self, what: &str, found: impl Fn(&ElementInfo) -> bool) -> [f32; 4] {
        let elements = self.rt.elements();
        elements.iter().find(|it| !it.exiting && found(it)).unwrap_or_else(|| panic!("no {what}")).rect
    }

    fn click(&mut self, path: &str) {
        let [x, y, width, height] = self.rect(path, |it| it.path.ends_with(path));
        let (x, y) = (x + width / 2.0, y + height / 2.0);
        self.rt.pointer_move(x, y);
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.frame();
    }

    fn command(&mut self, key: char) {
        self.rt.key(KeyEvent { key: Key::Command(key), mods: Mods { cmd: true, ..Mods::default() } });
        self.frame();
    }

    fn send(&mut self, text: &str) {
        self.click("/input");
        self.rt.key(KeyEvent::from(Key::Text(text.into())));
        self.frame();
        assert_eq!(self.rt.state.draft().text, text);
        self.rt.key(KeyEvent::from(Key::Enter));
        self.frame();
    }
}

/// Runs a daemon while `test` does its work, and ends it afterwards.
fn with_daemon(test: impl FnOnce(&Profile)) {
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::new(dir.path().join("data"));
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let scripted: Arc<dyn Provider> = Arc::new(Scripted);
    let providers = Providers::from([("scripted".to_owned(), scripted)]);
    let home = Home::claim(profile.clone()).unwrap();
    let daemon = runtime.spawn(async move { serve(home, providers).await });
    test(&profile);
    runtime.block_on(async {
        let (client, _updates) = Client::start(&profile, "test");
        let stop = async {
            while client.call(Call::Shutdown).await.is_err() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            daemon.await.unwrap().unwrap();
        };
        tokio::time::timeout(Duration::from_secs(20), stop).await.expect("the daemon did not stop");
    });
}

#[test]
fn a_message_starts_a_thread_and_shows_its_answer() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());

        window.send("say Hello from the agent");
        window.until(|app| {
            app.open.is_some_and(|it| app.state.threads.contains_key(&it)) && !app.chat.working()
        });
        window.until(|app| {
            app.open.and_then(|it| app.state.turns.get(&it)).is_some_and(|it| !it.state.is_active())
        });
        assert!(window.shows("Hello from the agent"));
        assert_eq!(window.rt.state.draft().text, "");
        assert_eq!(window.rt.state.problem, None);

        // A second window, opened later, loads the same conversation.
        let thread = window.rt.state.open.unwrap();
        let mut second = Window::connected(profile);
        second.click(&format!("/{thread}"));
        second.until(|app| app.chat.thread() == Some(thread));
        assert!(second.shows("Hello from the agent"));
    });
}

#[test]
fn a_permission_is_asked_for_and_answered() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());

        window.send("ask make the thing");
        window.until(|app| !app.state.requests.is_empty());
        assert!(window.shows("make the thing"));
        window.click("/yes");
        window.until(|app| app.state.requests.is_empty() && !app.chat.working());
        assert_eq!(window.rt.state.problem, None);
    });
}

#[test]
fn stopping_ends_the_turn() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());

        window.send("wait");
        window.until(|app| {
            app.open.is_some_and(|it| app.state.active_turn(it).is_some()) && app.chat.working()
        });
        window.click("/stop");
        window.until(|app| !app.chat.working());
        assert_eq!(window.rt.state.problem, None);
    });
}

#[test]
fn every_scene_fits_the_smallest_window() {
    for (name, prepare) in demo::SCENES {
        let mut rt = window().headless_runtime((720.0, 480.0), Env::new(true, 1.0));
        prepare(&mut rt.state);
        rt.frame(0.0);
        rt.settle_all();
        rt.frame(1.0);
        let elements = rt.elements();
        for key in ["/composer/box", "/actions/send", "/actions/stop", "/yes", "/trust-yes"] {
            for element in elements.iter().filter(|it| it.path.ends_with(key)) {
                let [x, y, width, height] = element.rect;
                assert!(
                    x >= 0.0 && y >= 0.0 && x + width <= 720.5 && y + height <= 480.5,
                    "{name}: {key} reaches out of the window: {:?}",
                    element.rect
                );
            }
        }
    }
}

#[test]
fn the_sidebar_collapses_to_icons() {
    let mut window = Window::new(|app| demo::SCENES.iter().find(|it| it.0 == "new").unwrap().1(app));
    let width = |window: &Window| {
        window.rect("sidebar", |it| it.path.ends_with("/window/sidebar")).map(f32::round)[2]
    };
    assert_eq!(width(&window), 260.0);
    window.command('b');
    window.rt.settle_all();
    window.frame();
    assert_eq!(width(&window), 52.0);
}

#[test]
fn drafts_stay_with_their_thread() {
    let mut app = App::new();
    demo::SCENES.iter().find(|it| it.0 == "new").unwrap().1(&mut app);
    let threads: Vec<_> = app.state.threads.keys().copied().take(2).collect();
    *app.draft_mut() = TextEdit::new("for a new thread");
    app.open(threads[0]);
    assert_eq!(app.draft().text, "");
    *app.draft_mut() = TextEdit::new("for the first");
    app.open(threads[1]);
    assert_eq!(app.draft().text, "");
    app.open(threads[0]);
    assert_eq!(app.draft().text, "for the first");
    app.new_thread(None);
    assert_eq!(app.draft().text, "for a new thread");
}

#[test]
fn events_that_arrive_while_a_conversation_loads_are_kept() {
    let mut app = App::new();
    demo::SCENES.iter().find(|it| it.0 == "new").unwrap().1(&mut app);
    let thread = *app.state.threads.keys().next().unwrap();
    let turn =
        |state| Turn { id: TurnId::new(), thread, state, started: 0, ended: None, usage: None, error: None };
    let event = |seq, turn: &Turn| News::from(Update::Event { seq, event: Event::Turn(turn.clone()) });
    app.open(thread);
    let (old, new) = (turn(TurnState::Finished), turn(TurnState::Running));
    app.hear(event(5, &old));
    app.hear(event(7, &new));
    assert!(!app.chat.working());
    app.hear(News::Conversation(thread, Conversation { seq: 6, turns: vec![old], items: Vec::new() }));
    assert!(app.chat.working());
}
