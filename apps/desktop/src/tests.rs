//! The window against a real daemon with a scripted provider, without a display.

#![allow(clippy::unwrap_used)]

mod adding;
mod afar;
mod alike;
mod archive;
mod areas;
mod arranging;
mod aside;
mod begun;
mod beneath;
mod bookmarks;
mod browser;
mod card;
mod carry;
mod chat;
mod checkout;
mod chores;
mod cite;
mod clear;
mod commands;
mod compact;
mod context;
mod defaults;
mod details;
mod eager;
mod ending;
mod enlarged;
mod environments;
mod field;
mod floating;
mod forges;
mod frame;
mod generators;
mod glance;
mod graph;
mod guides;
mod handing;
mod held;
mod hosts;
mod html;
mod issues;
mod keys;
mod linking;
mod links;
mod list_drag;
mod list_keys;
mod list_quiet;
mod lists;
mod long;
mod lost;
mod merge_queue;
mod named;
mod narrow;
mod needs;
mod notices;
mod outputs;
mod outside;
mod panel;
mod panes;
mod parts;
mod pasted;
mod peek;
mod pill;
mod plan;
mod projects;
mod providers;
mod pull;
mod pull_code;
mod pulls;
mod queue;
mod rail;
mod reading;
mod repos;
mod resuming;
mod reviews;
mod rows;
mod scenes;

mod placing;
mod ports;
mod searching;
mod secrets;
mod senders;
mod sending;
mod sliding;
mod speed;
mod start;
mod starting;
mod stash;
mod steps;
mod still;
mod stirs;
mod subagents;
mod tabs_of_things;
mod taking_back;
mod terminals;
mod theme_adding;
mod theme_collections;
mod theme_editor;
mod theme_search;
mod themes;
mod timeline;
mod tools;
mod trees;
mod typing;
mod unsent;
mod usage;
mod voice;
mod writing;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crucible_agent::Provider;
use crucible_agent::scripted::Scripted;
use crucible_chat::Part;
use crucible_client::{Client, Profile, Route, Update};
use crucible_diff::{Comment, Source};
use crucible_kit::Texts;
use crucible_proto::*;
use crucibled::{Home, Providers, serve};
use rune::{
    ClipboardContent, ClipboardImage, ElementInfo, Env, Key, KeyEvent, Mods, PhysicalInput, Runtime, TextEdit,
};

use crate::app::{App, Connection, Notice, clock};
use crate::attach::plain;
use crate::commit::{Act, Did, Onward};
use crate::files::EditorKind;
use crate::info::items::Item as Detail;
use crate::link::{Link, News};
use crate::making::{Copying, Ended};
use crate::others::Thing;
use crate::overview::{self, Grouping, Only, Shelf, Status};
use crate::picker::Place;
use crate::project::Listed;
use crate::settings::{Brightness, ChatWidth, Language, Page, Settings};
use crate::shortcuts::Shortcut;
use crate::sidebar::{Below, Layout};
use crate::sorting::Row;
use crate::tabs::Tab;
use crate::{demo, window};
use crucible_theme::{Both, Named, size};

const SIZE: (f32, f32) = (1340.0, 820.0);

struct Window {
    rt: Runtime<App>,
}

impl Window {
    fn new(prepare: impl FnOnce(&mut App)) -> Self {
        Self::sized(SIZE, prepare)
    }

    fn sized(size: (f32, f32), prepare: impl FnOnce(&mut App)) -> Self {
        let mut rt = window().headless_runtime(size, Env::new(true, 1.0));
        prepare(&mut rt.state);
        speak(&mut rt.state);
        let mut window = Self { rt };
        window.frame();
        window
    }

    /// Connected to a daemon that runs inside this test.
    fn connected(profile: &Profile) -> Self {
        let mut window = Self::linked(profile);
        window.until(|app| app.connection == Connection::Connected && !app.accounts.is_empty());
        window
    }

    fn linked(profile: &Profile) -> Self {
        let app = window();
        let handle = app.handle();
        let news = move |it| handle.update(move |app: &mut App, tx| app.hear_in(it, tx));
        let mut rt = app.headless_runtime(SIZE, Env::new(true, 1.0));
        speak(&mut rt.state);
        rt.state.connect(Link::start(profile.clone(), |_| Ok(()), news).unwrap());
        Self { rt }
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

    /// One frame of a screen that shows sixty of them in a second. Nobody sees it, so nothing is painted.
    fn frame(&mut self) {
        self.rt.step_headless(1.0 / 60.0);
    }

    /// Draws frames until the daemon's news make `done` true. Fails instead of hanging.
    #[track_caller]
    fn until(&mut self, done: impl Fn(&App) -> bool) {
        let start = Instant::now();
        loop {
            self.frame();
            if done(&self.rt.state) {
                break;
            }
            let problem = self.rt.state.problem.as_ref();
            let terminal = || {
                let app = &self.rt.state;
                app.shown_terminal().and_then(|it| app.seen.pane(it.id)).map(|it| it.text())
            };
            // A busy machine needs long to start a shell.
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "it took too long, problem: {problem:?}, terminal: {:?}",
                terminal()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        self.frame();
    }

    /// Draws frames until `done` finds what it looks for. Fails instead of hanging.
    fn wait(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !done(self) {
            let shown = || {
                self.rt
                    .elements()
                    .iter()
                    .filter_map(|it| it.text.as_deref().map(str::to_owned))
                    .collect::<Vec<_>>()
            };
            assert!(start.elapsed() < Duration::from_secs(60), "no {what} in {:?}", shown());
            std::thread::sleep(Duration::from_millis(5));
            self.frame();
        }
    }

    fn until_shown(&mut self, text: &str) {
        self.wait(text, |window| window.shows(text));
    }

    fn shows(&self, text: &str) -> bool {
        self.rt
            .elements()
            .iter()
            .any(|it| !it.exiting && it.text.as_deref().is_some_and(|it| it.contains(text)))
    }

    /// Whether there is something with this name. A sign has no other words.
    fn names(&self, label: &str) -> bool {
        let names = |it: &ElementInfo| it.label.as_deref().is_some_and(|it| it.contains(label));
        self.rt.elements().iter().any(|it| !it.exiting && names(it))
    }

    fn rect(&self, what: &str, found: impl Fn(&ElementInfo) -> bool) -> [f32; 4] {
        let elements = self.rt.elements();
        elements.iter().find(|it| !it.exiting && found(it)).unwrap_or_else(|| panic!("no {what}")).rect
    }

    fn click(&mut self, path: &str) {
        self.press_on(path, |it| it.path.ends_with(path));
    }

    /// Presses the middle of something. A page of the settings may be longer than the window, so it is scrolled
    /// there first.
    fn press_on(&mut self, what: &str, found: impl Fn(&ElementInfo) -> bool) {
        self.until_rows_rest();
        let place = |window: &Self| {
            let elements = window.rt.elements();
            let it = elements.into_iter().find(|it| !it.exiting && found(it));
            let it = it.unwrap_or_else(|| panic!("no {what}"));
            let [x, y, width, height] = it.rect;
            let (x, y) = (x + width / 2.0, y + height / 2.0);
            let [_, top, _, high] = it.visible;
            (it.path, x, y, !(top..top + high).contains(&y))
        };
        let (path, mut x, mut y, out) = place(self);
        let page = self.rt.elements().into_iter().find(|it| {
            !it.exiting && it.path.ends_with("/page") && path.starts_with(&format!("{}/place/", it.path))
        });
        let page = page.map(|it| it.rect);
        let hidden = |y: f32| page.is_some_and(|[_, top, _, high]| !(top..top + high).contains(&y));
        // What scrolls inside the page may hide it as well.
        if hidden(y) || page.is_some() && out {
            self.rt.update(move |_, tx| tx.scroll_into_view(path));
            self.settle();
            (_, x, y, _) = place(self);
        }
        // It stands in a list of its own, and the page has to go on, too.
        if let Some([left, top, _, high]) = page.filter(|_| hidden(y)) {
            self.rt.wheel(left + 4.0, top + 4.0, top + high / 2.0 - y);
            self.settle();
            (_, x, y, _) = place(self);
        }
        self.press_at(x, y);
    }

    /// A thread that has just moved in the list takes no press for a moment, which is over by itself unless the test
    /// stops the clock.
    fn until_rows_rest(&mut self) {
        let start = Instant::now();
        let moved = |it: &ElementInfo| !it.exiting && it.path.ends_with("/moved");
        while self.rt.elements().iter().any(moved) && start.elapsed() < Duration::from_millis(700) {
            std::thread::sleep(Duration::from_millis(5));
            self.frame();
        }
    }

    /// Opens a list of choices of the settings and takes the one at the given place.
    fn choose(&mut self, setting: &str, at: usize) {
        self.click(&format!("/{setting}-choice-trigger"));
        self.settle();
        self.click(&format!("/{setting}-choice-option-{at}"));
        self.settle();
    }

    fn click_secondary(&mut self, path: &str) {
        self.until_rows_rest();
        let [x, y, width, height] = self.rect(path, |it| it.path.ends_with(path));
        self.rt.pointer_move(x + width / 2.0, y + height / 2.0);
        self.rt.secondary_down(x + width / 2.0, y + height / 2.0);
        self.rt.secondary_up(x + width / 2.0, y + height / 2.0);
        self.settle();
    }

    /// Where a project is set up.
    fn show_project(&mut self, project: ProjectId) {
        self.rt.update(|app, _| {
            app.show_scope(Some(project));
            app.show_page(Page::Projects);
        });
        self.settle();
    }

    /// An entry of a list that opened.
    fn click_named(&mut self, name: &str) {
        let found = |it: &ElementInfo| it.role == "option" && it.label.as_deref() == Some(name);
        let [x, y, width, height] = self.rect(name, found);
        self.press_at(x + width / 2.0, y + height / 2.0);
    }

    /// Presses an entry of an open menu.
    fn click_entry(&mut self, name: &str) {
        self.press_on(name, |it| it.role.starts_with("menuitem") && it.label.as_deref() == Some(name));
        self.settle();
    }

    fn click_text(&mut self, text: &str) {
        let found = |it: &ElementInfo| it.text.as_deref().is_some_and(|it| it.contains(text));
        self.press_on(text, found);
    }

    /// Takes the middle of one to the given part of the other one's height.
    fn drag(&mut self, from: &str, to: &str, part: f32) {
        self.drag_and(from, to, part, |_| {});
    }

    /// The same, and looks at the window while it is held there.
    fn drag_and(&mut self, from: &str, to: &str, part: f32, held: impl FnOnce(&Self)) {
        self.hold(from);
        self.drop_and(to, part, held);
    }

    /// Takes something and moves it just so far that it is being dragged.
    fn hold(&mut self, path: &str) {
        self.settle();
        self.until_rows_rest();
        let [x, y, width, height] = self.rect(path, |it| it.path.ends_with(path));
        self.rt.pointer_move(x + width / 2.0, y + height / 2.0);
        self.rt.pointer_down(x + width / 2.0, y + height / 2.0);
        self.frame();
        self.rt.pointer_move(x + width / 2.0 + 12.0, y + height / 2.0);
        self.frame();
        self.frame();
    }

    /// Lets go of what is held.
    fn drop_and(&mut self, path: &str, part: f32, held: impl FnOnce(&Self)) {
        let [left, top, wide, high] = self.rect(path, |it| it.path.ends_with(path));
        self.rt.pointer_move(left + wide / 2.0, top + high * part);
        self.frame();
        self.frame();
        held(self);
        self.rt.pointer_up(left + wide / 2.0, top + high * part);
        self.settle();
    }

    /// Until nothing moves any more.
    fn settle(&mut self) {
        for _ in 0..60 {
            self.frame();
        }
    }

    fn press_at(&mut self, x: f32, y: f32) {
        self.rt.pointer_move(x, y);
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.frame();
    }

    fn click_holding(&mut self, path: &str, mods: Mods) {
        self.rt.physical_input(PhysicalInput::Modifiers(mods));
        self.click(path);
        self.rt.physical_input(PhysicalInput::Modifiers(Mods::NONE));
    }

    fn press(&mut self, key: Key) {
        self.rt.key(KeyEvent::from(key));
        self.frame();
    }

    fn command(&mut self, key: char) {
        self.rt.key(KeyEvent { key: Key::Command(key), mods: Mods { cmd: true, ..Mods::default() } });
        self.frame();
    }

    /// The keys of one of the project's actions.
    fn act(&mut self, number: usize) {
        let mac = cfg!(target_os = "macos");
        let mods = Mods { ctrl: mac, alt: !mac, ..Mods::default() };
        self.rt.key(KeyEvent { key: Key::Text(number.to_string()), mods });
        self.frame();
    }

    /// With its keys, because only what the user does is drawn at once. Otherwise the next click would go to where
    /// the composer was before.
    fn new_thread(&mut self) {
        self.command('n');
        self.where_it_is();
        assert_eq!(self.rt.state.open, None);
        self.settle();
    }

    /// Answers where the new thread works with the project in front, if that is asked.
    fn where_it_is(&mut self) {
        self.settle();
        if self.rt.state.palette.is_some() {
            self.press(Key::Enter);
        }
    }

    fn send(&mut self, text: &str) {
        self.click("/line/text/input");
        self.rt.key(KeyEvent::from(Key::Text(text.into())));
        self.frame();
        assert_eq!(self.rt.state.draft().text, text);
        self.rt.key(KeyEvent::from(Key::Enter));
        self.frame();
    }
}

/// What the windows are written in here: the language of the system, which is not the same everywhere.
/// Unless a test chose the language itself.
fn speak(app: &mut App) {
    // What is said in a toast is written before anything is drawn.
    app.language = rune::system_languages().into_iter().next();
    if let (Language::System, Some(language)) = (app.settings.language, demo::language()) {
        app.settings.language = language;
    }
}

/// In the language of the system, as that is what a window speaks. `CRUCIBLE_DEMO_LANGUAGE` chooses another one,
/// because CI speaks English and much of what is measured depends on it.
fn texts() -> &'static Texts {
    let system = rune::system_languages();
    match demo::language() {
        Some(language) => language.texts(None),
        None => Texts::of(system.first().map(String::as_str)),
    }
}

/// The state of a scene, without a window.
pub fn scene(name: &str) -> App {
    let mut app = App::new();
    demo::SCENES.iter().find(|it| it.0 == name).unwrap().1(&mut app);
    app
}

fn titled<'a>(app: &'a App, title: &str) -> &'a Thread {
    app.state.threads.values().find(|it| it.title.starts_with(title)).unwrap()
}

/// Runs a daemon while `test` does its work, and ends it afterwards.
fn with_daemon(test: impl FnOnce(&Profile)) {
    let dir = tempfile::tempdir().unwrap();
    with_daemon_of(Profile::new(dir.path().join("data")), test);
}

fn with_daemon_of(profile: Profile, test: impl FnOnce(&Profile)) {
    with_agent(profile, Arc::new(Scripted), test);
}

fn with_agent(profile: Profile, scripted: Arc<dyn Provider>, test: impl FnOnce(&Profile)) {
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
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
fn a_backup_is_chosen_when_the_database_is_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::new(dir.path().join("data"));
    std::fs::create_dir_all(profile.backups()).unwrap();
    with_daemon_of(profile.clone(), |_| {});
    std::fs::rename(profile.database(), profile.backups().join("daily-5.db")).unwrap();
    std::fs::write(profile.database(), "this is not a database".repeat(100)).unwrap();
    with_daemon_of(profile, |profile| {
        let mut window = Window::linked(profile);
        window.until(|app| app.breakage.is_some() && app.connection == Connection::Broken);
        window.click("/backup-5/restore");
        window.until(|app| app.breakage.is_none() && app.connection == Connection::Connected);
        // An answer from before may still be on its way.
        let late = News::Problem(crucible_proto::Reason::Broken.into());
        window.rt.update(|app, _| app.hear(late));
        assert_eq!(window.rt.state.problem, None);
        assert!(window.rt.state.state.threads.is_empty());
    });
}

/// Takes over from the one of [`with_daemon`], which also ends it together with the test.
fn next_daemon(profile: &Profile) {
    let next = profile.clone();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let home = loop {
            match Home::claim(next.clone()) {
                Ok(home) => break home,
                Err(_) => std::thread::sleep(Duration::from_millis(10)),
            }
        };
        runtime.block_on(serve(home, Providers::default())).unwrap();
    });
}

#[test]
fn a_new_daemon_takes_over_once_nobody_works() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("wait");
        window.until(|app| app.thread().is_some() && app.chat.working());
        assert!(!window.rt.elements().iter().any(|it| it.path.ends_with("/outdated")), "it is as new");

        window.rt.state.daemon.version = Some("0.0.0".into());
        window
            .wait("the hint", |window| window.rt.elements().iter().any(|it| it.path.ends_with("/outdated")));
        window.click("/outdated");
        assert!(window.rt.state.daemon.leaving, "an agent works");
        assert!(window.rt.state.connection == Connection::Connected);
        window.click("/controls/stop");
        window.until(|app| app.connection == Connection::Lost);

        next_daemon(profile);
        window.until(|app| app.connection == Connection::Connected);
        assert!(window.rt.state.daemon.version.as_deref() == Some(env!("CARGO_PKG_VERSION")));
        assert!(window.rt.state.thread().is_some());
    });
}

#[test]
fn an_older_build_is_replaced_by_itself_only_while_nothing_runs() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("wait");
        window.until(|app| app.thread().is_some() && app.chat.working() && app.daemon.counted);
        window.rt.state.daemon.ours = Some(Time::MAX);
        window
            .wait("the hint", |window| window.rt.elements().iter().any(|it| it.path.ends_with("/outdated")));
        assert!(window.rt.state.connection == Connection::Connected, "an agent works");
        assert!(!window.rt.state.daemon.replaced);
        window.click("/controls/stop");
        window.until(|app| app.connection == Connection::Lost);
        next_daemon(profile);
        window.until(|app| app.connection == Connection::Connected && app.daemon.counted);
        // Still older than what it would start, but it does not go round in circles.
        (0..30).for_each(|_| window.frame());
        assert!(window.rt.state.daemon.replaced && window.rt.state.connection == Connection::Connected);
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
        // The pill grows until all of it is there.
        window.settle();
        window.click("/yes");
        window.until(|app| app.state.requests.is_empty() && !app.chat.working());
        assert_eq!(window.rt.state.problem, None);

        // Allowed for the session, from the menu beside the buttons.
        window.send("ask make it always");
        window.until(|app| !app.state.requests.is_empty());
        let id = window.rt.state.asked().unwrap().id;
        window.settle();
        window.click(&format!("/more-{id}-trigger"));
        window.settle();
        window.click("/always");
        window.until(|app| app.state.requests.is_empty() && !app.chat.working());
        assert_eq!(window.rt.state.problem, None);

        // Words refuse it and say what to do instead.
        window.send("ask make another thing");
        window.until(|app| !app.state.requests.is_empty());
        window.send("rather not");
        window.until(|app| app.state.requests.is_empty() && !app.chat.working());
        assert!(window.rt.state.draft().text.is_empty());
        assert_eq!(window.rt.state.problem, None);

        // Keys do the same from where the user writes: one allows, the other refuses.
        let mods = |shift: bool| Mods { cmd: true, shift, ..Mods::default() };
        // How the last call of a tool ended says what the answer was.
        let ended = |window: &Window| {
            let mut tools = window.rt.state.chat.items().iter().filter_map(|it| match &it.kind {
                ItemKind::Tool(it) => Some(it.state),
                _ => None,
            });
            tools.next_back()
        };
        window.send("ask make a third thing");
        window.until(|app| !app.state.requests.is_empty());
        window.click("/line/text/input");
        // While something is written the keys are not theirs: it is sent as a refusal that says what instead.
        assert!(window.rt.state.decides().is_some());
        window.press(Key::Text("x".into()));
        assert!(window.rt.state.decides().is_none());
        window.press(Key::Backspace);
        // With the infos above the chat this key only closes them, and does not stop the agent.
        window.rt.state.info = true;
        window.press(Key::Escape);
        assert!(!window.rt.state.info);
        window.rt.key(KeyEvent { key: Key::Enter, mods: mods(false) });
        window.until(|app| app.state.requests.is_empty() && !app.chat.working());
        assert_eq!((ended(&window), window.rt.state.problem.clone()), (Some(ToolState::Done), None));

        window.send("ask make a fourth thing");
        window.until(|app| !app.state.requests.is_empty());
        window.rt.key(KeyEvent { key: Key::Backspace, mods: mods(true) });
        window.until(|app| app.state.requests.is_empty() && !app.chat.working());
        assert_eq!((ended(&window), window.rt.state.problem.clone()), (Some(ToolState::Cancelled), None));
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
fn the_list_hides_and_its_button_stays() {
    let mut window = Window::new(|app| *app = scene("new"));
    let spread = |window: &Window| {
        window.rt.elements().iter().find(|it| it.path.ends_with("/window/sidebar")).map(|it| it.rect[2])
    };
    let toggle = |window: &Window| window.rect("toggle", |it| it.path.ends_with("/toggle-place/toggle"));
    assert_eq!(spread(&window), Some(size::SIDEBAR));
    let before = toggle(&window);
    window.click("/toggle-place/toggle");
    window.settle();
    assert_eq!((spread(&window), toggle(&window)), (None, before));
    // The title makes room for it.
    let title = window.rect("header", |it| it.path.ends_with("/header/title"));
    assert!(title[0] >= before[0] + before[2], "{title:?} under {before:?}");
    window.command('b');
    window.settle();
    assert_eq!(spread(&window), Some(size::SIDEBAR));
}

#[test]
fn a_hidden_list_says_how_many_threads_wait() {
    let mut window = Window::new(|app| *app = scene("harbor"));
    window.settle();
    let count = |window: &Window| {
        let elements = window.rt.elements();
        elements.iter().any(|it| !it.exiting && it.path.ends_with("/toggle-place/count"))
    };
    assert!(!count(&window), "the list says it itself");
    window.rt.update(|app, _| app.toggle_sidebar());
    window.settle();
    assert!(count(&window) && window.names(&(texts().threads_want_you)(5)));
}

#[test]
fn the_list_is_limited_to_projects_that_are_chosen() {
    // Without the bar of the projects, which does this otherwise.
    let mut window = Window::new(|app| {
        *app = scene("permission");
        app.settings.rail = false;
    });
    let id = |window: &Window, name: &str| {
        overview::projects(&window.rt.state).iter().find(|it| it.name == name).unwrap().id
    };
    let (crucible, website) = (id(&window, "crucible"), id(&window, "website"));
    let has = |window: &Window, path: String| {
        window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(&path))
    };
    let asking = window.rt.state.open;
    assert!(has(&window, format!("/{crucible}/heading")) && has(&window, format!("/{website}/heading")));

    // With the pointer. What is open stays open.
    window.click("/tools/scope-trigger/scope");
    window.settle();
    window.click_named("website");
    window.settle();
    let app = &window.rt.state;
    assert!(app.list.scope.is_none());
    assert_eq!((app.place(), app.open), (Some(website), asking));
    assert!(overview::listed(app).iter().all(|it| it.pinned || it.project == Some(website)));
    assert!(!has(&window, format!("/{crucible}/heading")) && has(&window, format!("/{website}/heading")));
    // A new thread begins in the only project there is.
    window.click("/tools/new");
    assert_eq!((window.rt.state.open, window.rt.state.project()), (None, Some(website)));

    // With the keyboard, and a second one beside the first.
    window.settle();
    window.click("/tools/scope-trigger/scope");
    window.settle();
    window.press(Key::Text("cruc".into()));
    window.settle();
    window.rt.key(KeyEvent { key: Key::Enter, mods: Mods { shift: true, ..Mods::default() } });
    window.settle();
    assert!(window.rt.state.list.scope.is_some());
    assert_eq!((window.rt.state.place(), window.rt.state.scoped().len()), (None, 2));
    assert!(has(&window, format!("/{crucible}/heading")) && has(&window, format!("/{website}/heading")));
    window.press(Key::Escape);
    window.settle();
    assert!(window.rt.state.list.scope.is_none());

    // A thread that is opened from elsewhere is never hidden by the limits.
    window.rt.update(|app, _| app.limit_to(vec![website]));
    window.rt.update(|app, _| app.open(asking.unwrap()));
    window.settle();
    assert_eq!(window.rt.state.scoped().len(), 0);
}

#[test]
fn the_way_leads_back_and_on_again() {
    let mut window = Window::new(|app| *app = scene("windows"));
    window.settle();
    let first = window.rt.state.open;
    let others: Vec<_> =
        overview::listed(&window.rt.state).iter().map(|it| it.id).filter(|it| Some(*it) != first).collect();
    let can = |window: &Window| (window.rt.state.can_go_to_last(), window.rt.state.can_go_to_next());
    window.rt.update(|app, _| app.way = crate::way::Way::default());
    window.settle();
    assert_eq!(can(&window), (false, false));
    window.click(&format!("/{}", others[0]));
    window.settle();
    window.click("/tools/new");
    window.where_it_is();
    window.settle();
    window.click("/head/back");
    window.settle();
    assert_eq!(window.rt.state.open, Some(others[0]));
    window.click("/head/back");
    window.settle();
    assert_eq!((window.rt.state.open, can(&window)), (first, (false, true)));
    window.click("/head/on");
    window.settle();
    assert_eq!((window.rt.state.open, can(&window)), (Some(others[0]), (true, true)));
    // A thread that is gone is passed by.
    window.rt.update(|app, _| _ = app.state.threads.remove(&first.unwrap()));
    window.settle();
    assert_eq!(can(&window), (false, true));
    // Going somewhere else ends the way ahead.
    window.rt.update(|app, _| app.open(others[1]));
    window.settle();
    assert_eq!(can(&window), (true, false));
}

#[test]
fn a_skill_is_switched_off_for_a_claude_account() {
    let texts = texts();
    // Tall enough that the skills are in sight.
    let mut window = Window::sized((1700.0, 2000.0), |app| *app = scene("agents"));
    window.settle();
    assert_eq!(window.rt.state.accounts[0].provider, "claude");
    let review = |window: &Window| {
        window.rt.state.skills.values().flatten().find(|it| it.name == "review").map(|it| it.switched_off)
    };
    assert_eq!(review(&window), Some(false));
    let label = format!("{}: review", texts.skill_use);
    window.press_on("the switch of the skill", |it| it.label.as_deref() == Some(label.as_str()));
    window.settle();
    assert_eq!(review(&window), Some(true));
    assert!(window.shows(texts.skill_switched_off) && !window.shows(texts.skills_only_claude));
}

#[test]
fn an_mcp_server_that_wants_a_sign_in_offers_one() {
    let texts = texts();
    let mut window = Window::sized((1700.0, 2000.0), |app| *app = scene("agents"));
    window.settle();
    // Only linear waits for a sign-in.
    let of_servers = |it: &ElementInfo| it.path.contains("/servers/") && it.path.ends_with("/sign-in");
    assert_eq!(window.rt.elements().iter().filter(|it| of_servers(it)).count(), 1);
    window.press_on("the sign-in", of_servers);
    window.settle();
    let signing = window.rt.state.agents.signing.as_ref().expect("a terminal for signing in");
    assert_eq!((signing.server.as_deref(), signing.claude), (Some("linear"), true));
    assert!(window.shows(texts.server_sign_in_claude));
}

#[test]
fn a_plugin_of_claude_code_is_switched_off_and_on() {
    let texts = texts();
    let mut window = Window::sized((1700.0, 2000.0), |app| *app = scene("agents"));
    window.settle();
    let helper = |window: &Window| {
        window
            .rt
            .state
            .plugins
            .values()
            .flatten()
            .find(|it| it.name == "commit-helper")
            .map(|it| it.switched_off)
    };
    assert_eq!(helper(&window), Some(false));
    assert!(window.shows("frontend-design@claude-plugins"));
    let label = format!("{}: commit-helper", texts.plugin_use);
    window.press_on("the switch of the plugin", |it| it.label.as_deref() == Some(label.as_str()));
    window.settle();
    assert_eq!(helper(&window), Some(true));
}

#[test]
fn a_group_of_crucibles_tools_is_switched_off_and_on() {
    let mut window = Window::sized((1100.0, 2000.0), |app| {
        *app = scene("environments");
        app.page = Some(Page::Mcp);
    });
    assert_eq!(window.rt.state.machine.groups_off.as_deref(), Some(&["models".to_owned()][..]));
    window.click("/own-tools/rows/agents/switch");
    window.settle();
    window.click("/own-tools/rows/models/switch");
    window.settle();
    assert_eq!(window.rt.state.machine.groups_off.as_deref(), Some(&["agents".to_owned()][..]));
}

#[test]
fn llama_server_shows_what_it_runs_or_how_to_start_it() {
    let texts = texts();
    let mut window = Window::sized((1100.0, 2600.0), |app| *app = scene("local-models"));
    window.settle();
    assert!(window.shows("qwen2.5-coder-14b-q4_k_m.gguf"));
    assert!(window.shows("main: server is listening on http://127.0.0.1:8080"));
    assert!(window.rt.elements().iter().any(|it| it.path.ends_with("/llama-running/stop")));
    // Once it ended, a model can be started again, with a context of its own and on the processor.
    window.rt.update(|app, _| {
        if let Some(Ok(local)) = &mut app.machine.local
            && let Some(running) = &mut local.llama_running
        {
            running.ended = Some("ended with code 1".into());
        }
    });
    window.settle();
    assert!(window.shows(&format!("{} · ended with code 1", texts.llama_ended)));
    window.click_text("16k");
    window.settle();
    assert_eq!(window.rt.state.machine.llama_context, 2);
    window.click_text("30 min");
    window.settle();
    assert_eq!(window.rt.state.machine.llama_idle, 2);
    // On the graphics card, Ollama's models leave it first unless the user keeps them.
    let freeing =
        |window: &Window| window.rt.elements().iter().any(|it| it.path.ends_with("/llama-free/switch"));
    assert!(freeing(&window));
    window.click("/llama-free/switch");
    window.settle();
    assert!(window.rt.state.machine.llama_keep_ollama);

    window.press_on("none", |it| {
        it.path.contains("/llama-gpu/") && it.text.as_deref() == Some(texts.no_layers)
    });
    window.settle();
    assert_eq!(window.rt.state.machine.llama_layers, 4);
    assert!(!freeing(&window));
}

/// A link with nobody at the other end, so what is asked stays without an answer. It needs the folder.
fn unanswered(window: &mut Window) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    let link = Link::start(Profile::new(folder.path().to_owned()), |_| Ok(()), |_| {}).unwrap();
    window.rt.state.link = Some(link);
    folder
}

#[test]
fn a_model_is_downloaded_by_its_name() {
    let mut window = Window::sized((1100.0, 2000.0), |app| *app = scene("local-models"));
    window.settle();
    // While one is downloaded, it shows how far it is, and no other starts.
    assert!(window.shows("phi4:14b · pulling 6a0746a1ec1a · 43 %"));
    window.rt.update(|app, _| {
        if let Some(Ok(local)) = &mut app.machine.local {
            local.pulling = None;
        }
    });
    window.settle();
    window.rt.update(|app, _| app.machine.pull = rune::TextEdit::new("phi4:14b"));
    window.settle();
    let _folder = unanswered(&mut window);
    window.click("/rows/pull/controls/pull");
    window.settle();
    let machine = &window.rt.state.machine;
    assert_eq!((&*machine.pull.text, machine.acting.as_deref()), ("", Some("phi4:14b")));
}

#[test]
fn a_model_is_deleted_only_after_a_yes() {
    let mut window = Window::sized((1100.0, 1900.0), |app| *app = scene("local-models"));
    window.settle();
    window.click("/model-1/line/delete");
    window.settle();
    assert_eq!(window.rt.state.machine.deleting.as_deref(), Some("llama3.2:latest"));
    window.click("/buttons/cancel");
    window.settle();
    assert_eq!(window.rt.state.machine.deleting, None);
    // The loaded one offers to unload, the other one to load.
    let texts = texts();
    let says = |window: &Window, path: &str, said: &str| {
        window.rt.elements().iter().any(|it| it.path.contains(path) && it.text.as_deref() == Some(said))
    };
    assert!(says(&window, "/model-0/line/toggle", texts.model_unload), "unload");
    assert!(says(&window, "/model-1/line/toggle", texts.model_load), "load");

    let _folder = unanswered(&mut window);
    window.click("/model-1/line/delete");
    window.settle();
    assert_eq!(window.rt.state.machine.acting, None);
    window.click("/buttons/act");
    window.settle();
    let machine = &window.rt.state.machine;
    assert_eq!((machine.deleting.as_deref(), machine.acting.as_deref()), (None, Some("llama3.2:latest")));
}

#[test]
fn messages_between_agents_are_paused_and_go_on() {
    let texts = texts();
    let mut window = Window::sized((1100.0, 1700.0), |app| {
        *app = scene("environments");
        app.page = Some(Page::Threads);
    });
    assert!(window.shows(texts.agents_talk_detail));
    window.click("/talk/switch");
    window.settle();
    assert!(window.rt.state.machine.known.as_ref().unwrap().agents_paused);
    assert!(window.shows(texts.agents_paused_detail));
    window.click("/talk/switch");
    window.settle();
    assert!(!window.rt.state.machine.known.as_ref().unwrap().agents_paused);
}

#[test]
fn the_machine_shows_its_graphics_cards_and_local_models() {
    let texts = texts();
    let window = Window::sized((1100.0, 1700.0), |app| *app = scene("local-models"));
    assert!(window.shows("NVIDIA GeForce RTX 4090") && window.shows("ollama.exe"));
    let tenths = |it: &str| it.replace('.', texts.decimal_point);
    assert!(window.shows(&texts.gpu_memory.replacen("{}", &tenths("7.2"), 1).replacen(
        "{}",
        &tenths("24.0"),
        1
    )));
    assert!(window.shows("qwen2.5-coder:7b") && window.shows(&format!("{} · 100% GPU", texts.model_loaded)));
    // llama-server is installed, in its version.
    let version = window.rt.elements().into_iter().any(|it| it.path.ends_with("llama-server/version"));
    assert!(version && window.shows("b7120"));
}

#[test]
fn an_account_limits_how_many_of_its_subagents_work_at_once() {
    let texts = texts();
    let mut window = Window::sized((1700.0, 2100.0), |app| *app = scene("agents"));
    window.settle();
    let account = window.rt.state.accounts[0].id.clone();
    let limit = |window: &Window| window.rt.state.agents.task_limits.as_ref().unwrap().get(&account).copied();
    assert_eq!(limit(&window), Some(2));
    assert!(window.shows(texts.account_tasks));
    window
        .press_on("a choice", |it| it.path.contains("/tasks/") && it.text.as_deref() == Some(texts.as_many));
    window.settle();
    assert_eq!(limit(&window), None);
    window.press_on("a choice", |it| it.path.contains("/tasks/") && it.text.as_deref() == Some("4"));
    window.settle();
    assert_eq!(limit(&window), Some(4));
}

#[test]
fn a_team_template_is_saved_and_removed() {
    let texts = texts();
    let mut window = Window::sized((1100.0, 1600.0), |app| *app = scene("team-templates"));
    window.settle();
    assert!(window.shows(texts.team_templates) && window.shows("Nachts lokal"));
    let names = |window: &Window| {
        window.rt.state.templates.list.as_ref().unwrap().iter().map(|it| it.name.clone()).collect::<Vec<_>>()
    };
    window.rt.update(|app, _| app.templates.name = rune::TextEdit::new(" Schnell "));
    window.settle();
    window.click("/add/rows/base/choice/segment0");
    window.click("/add/rows/hard/choice/segment0");
    window.click("/add/rows/advisor/choice/segment1");
    window.settle();
    window.click("/add/rows/go/save");
    window.settle();
    let saved = window.rt.state.templates.list.as_ref().unwrap().last().unwrap().clone();
    assert_eq!((saved.name.as_str(), saved.base), ("Schnell", crucible_proto::Team::Frugal));
    assert_eq!(saved.workers[3], crucible_proto::ModelClass::Strong);
    assert!(saved.advisor_elsewhere && saved.project.is_none());
    let first = window.rect("remove", |it| {
        it.path.contains("/templates/rows/Nachts lokal-/") && it.path.ends_with("/remove")
    });
    window.press_at(first[0] + first[2] / 2.0, first[1] + first[3] / 2.0);
    window.settle();
    assert_eq!(names(&window), ["Sorgfältig", "Schnell"]);
}

#[test]
fn a_model_is_put_into_a_class() {
    let texts = texts();
    let mut window = Window::sized((1700.0, 2000.0), |app| *app = scene("agents"));
    window.settle();
    let account = window.rt.state.accounts[0].clone();
    let (first, second) = (account.models[0].id.clone(), account.models[1].id.clone());
    let class_of = |window: &Window, model: &str| {
        let classes = window.rt.state.agents.classes.as_ref().unwrap();
        classes.iter().find(|it| it.account == account.id && it.model == model).map(|it| it.class)
    };
    assert_eq!(class_of(&window, &first), Some(crucible_proto::ModelClass::Strong));
    let put = |window: &mut Window, model: &str, class: &str| {
        window.click(&format!("/class-{}-{model}-trigger", account.id));
        window.settle();
        window.press_on(class, |it| it.role == "menuitemradio" && it.label.as_deref() == Some(class));
        window.settle();
    };
    put(&mut window, &second, texts.class_cheap);
    assert_eq!(class_of(&window, &second), Some(crucible_proto::ModelClass::Cheap));
    put(&mut window, &first, texts.no_class);
    assert_eq!(class_of(&window, &first), None);
}

#[test]
fn an_mcp_server_is_switched_off_for_an_account() {
    let texts = texts();
    let mut window = Window::sized((1700.0, 820.0), |app| *app = scene("agents"));
    window.settle();
    assert!(window.shows(texts.server_switched_off));
    let docs = |window: &Window| {
        window.rt.state.mcp.values().flatten().find(|it| it.name == "docs").map(|it| it.switched_off)
    };
    assert_eq!(docs(&window), Some(false));
    let label = format!("{}: docs", texts.server_use);
    window.press_on("the switch of docs", |it| it.label.as_deref() == Some(label.as_str()));
    assert_eq!(docs(&window), Some(true));
}

#[test]
fn earlier_messages_come_back_with_the_arrows() {
    let mut window = Window::new(|app| *app = scene("older"));
    window.settle();
    let mine: Vec<String> = window
        .rt
        .state
        .chat
        .items()
        .iter()
        .rev()
        .filter_map(|it| match &it.kind {
            ItemKind::User { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert!(mine.len() >= 2, "{mine:?}");
    let press = |window: &mut Window, key: Key| {
        window.rt.update(|app, _| {
            app.recall_key(&KeyEvent { key, mods: Mods::default() });
        });
        window.rt.state.draft().text.clone()
    };
    assert_eq!(press(&mut window, Key::Up), mine[0]);
    assert_eq!(press(&mut window, Key::Up), mine[1]);
    assert_eq!(press(&mut window, Key::Down), mine[0]);
    assert_eq!(press(&mut window, Key::Down), "");
    // What is typed stays, and the arrows move in it as always.
    window.rt.update(|app, _| *app.draft_mut() = rune::TextEdit::new("Neu"));
    assert_eq!(press(&mut window, Key::Up), "Neu");
}

#[test]
fn the_tabs_of_a_project_say_how_many_there_are() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("project"));
    window.rt.update(|app, _| app.list_on_page(Listed::Actions));
    window.settle();
    let tabs: Vec<String> = window
        .rt
        .elements()
        .into_iter()
        .filter(|it| it.path.ends_with("-tab"))
        .filter_map(|it| it.label)
        .collect();
    let said = |name: &str| tabs.iter().find(|it| it.starts_with(name)).cloned();
    let app = &window.rt.state;
    let actions =
        app.project().and_then(|it| app.state.projects.get(&it)).map(|it| it.actions.len()).unwrap();
    assert_eq!(said(texts.actions), Some(format!("{}, {actions}", texts.actions)));
    // Not known yet, so no number.
    assert_eq!(said(texts.pull_requests).as_deref(), Some(texts.pull_requests));
}

#[test]
fn the_list_of_files_says_what_happened_to_each() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("changes-files"));
    window.settle();
    let found = window.rt.elements().into_iter().filter(|it| it.role == "treeitem");
    let said: Vec<_> = found.filter_map(|it| Some((it.label?, it.description?))).collect();
    let expected =
        [("writer.rs", texts.file_modified), ("main.rs", texts.file_modified), ("log.rs", texts.file_added)];
    let expected = expected.map(|(name, what)| (name.to_owned(), what.to_owned()));
    assert_eq!(said, expected);
}

#[test]
fn a_commit_is_compared_to_any_other() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("history-commit"));
    window.settle();
    assert!(window.shows(texts.compared_to) && window.shows(texts.the_one_before));
    let older = demo::HISTORY[2];
    window.click_text(texts.the_one_before);
    window.settle();
    window.click_text(older.1);
    window.settle();
    assert_eq!(window.rt.state.history.since.as_deref(), Some(older.0));
    // The changes are asked for anew, and the choice is shown.
    assert!(window.rt.state.history.files.totals().is_none());
    assert!(window.shows(&format!("{} · {}", &older.0[..7], older.1)));
    window.rt.update(|app, _| {
        let project = app.project().unwrap();
        let id = app.history.viewing.clone().unwrap();
        // A late answer for the one before is not taken for this one.
        app.commit_diff_known(project, &id, None, Ok(Changes { patch: "x".into(), ..Changes::default() }));
    });
    assert!(window.rt.state.history.files.totals().is_none());
}

#[test]
fn the_steps_of_the_branch_can_be_undone_from_the_history() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("history"));
    window.settle();
    window.click_text(texts.undo_steps);
    window.settle();
    assert!(window.shows("commit: Logger beim Beenden leeren") && window.shows("pull: Fast-forward"));
    window.click_text("pull: Fast-forward");
    window.settle();
    assert!(!window.shows("pull: Fast-forward"), "the list closes");
    // Afterwards the history and the steps are asked for anew, and a refusal is shown.
    window.rt.update(|app, _| {
        let project = app.project().unwrap();
        app.went_back(project, Err(Failure::new(FailureKind::Conflict, "local changes would be lost")));
    });
    assert!(window.rt.state.problem.is_some());
    let project = window.rt.state.project().unwrap();
    window.rt.update(|app, _| app.steps_known(project, Ok(Vec::new())));
    window.click_text(texts.undo_steps);
    window.settle();
    assert!(window.shows(texts.no_steps));
}

#[test]
fn the_lines_of_a_file_say_which_commit_wrote_them() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("history-file"));
    window.settle();
    window.click_text(texts.who_wrote_what);
    window.settle();
    assert!(window.rt.state.history.blaming && window.shows(texts.commits));
    let project = window.rt.state.history_project().unwrap();
    let chunk = crucible_proto::Blamed {
        commit: demo::HISTORY[2].0.into(),
        title: demo::HISTORY[2].1.into(),
        author: "Moritz".into(),
        at: 0,
        first: 1,
        lines: vec!["fn log() {}".into()],
    };
    // An answer for another file is not taken.
    window.rt.update(|app, _| app.blame_known(project, "src/other.rs", Ok((vec![chunk.clone()], false))));
    assert!(!window.shows("fn log() {}"));
    window.rt.update(|app, _| app.blame_known(project, "tests/log.rs", Ok((vec![chunk], true))));
    window.settle();
    assert!(window.shows("fn log() {}") && window.shows(texts.blame_cut));
    // The commit beside the lines opens on its page.
    window.click_text(demo::HISTORY[2].1);
    window.settle();
    assert_eq!(window.rt.state.history.viewing.as_deref(), Some(demo::HISTORY[2].0));
    window.rt.update(|app, _| app.history.viewing = None);
    window.settle();
    // So does one that is older than all that the list goes back to.
    let old = crucible_proto::Blamed {
        commit: "0".repeat(40),
        title: "Begin it all".into(),
        author: "Anna".into(),
        at: 0,
        first: 1,
        lines: vec!["// the first line".into()],
    };
    window.rt.update(|app, _| app.blame_known(project, "tests/log.rs", Ok((vec![old], false))));
    window.settle();
    window.click_text("Begin it all");
    window.settle();
    assert!(window.rt.elements().iter().any(|it| it.path.contains("/commit-page/")));
    // Once something changed, who wrote what is asked for anew.
    window.rt.update(|app, _| app.went_back(project, Ok(())));
    window.settle();
    assert!(window.rt.state.history.blaming && !window.shows("// the first line"));
    window.rt.update(|app, _| app.history.viewing = None);
    window.settle();
    window.click_text(texts.commits);
    window.settle();
    assert!(!window.rt.state.history.blaming && window.shows(demo::HISTORY[0].1));
}

#[test]
fn the_history_is_limited_to_one_file_and_back() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("history-commit"));
    window.settle();
    let titles: Vec<_> =
        window.rt.elements().into_iter().filter(|it| it.path.ends_with("/file-title")).collect();
    assert_eq!(titles.len(), 3, "one for each file of the commit");
    window.click_secondary(&titles[2].path);
    window.click("/file-history");
    window.settle();
    assert_eq!(window.rt.state.history.file.as_deref(), Some("tests/log.rs"));
    assert_eq!(window.rt.state.history.viewing, None);
    assert!(window.shows("tests/log.rs") && window.shows(texts.whole_history));
    window.click_text(texts.whole_history);
    window.settle();
    assert_eq!(window.rt.state.history.file, None);
    assert!(!window.shows(texts.whole_history));
}

#[test]
fn the_graph_of_the_history_follows_each_line() {
    use crate::history::{Lanes, graph};
    let commit = |id: &str, parents: &[&str]| Logged {
        id: id.into(),
        title: id.into(),
        author: String::new(),
        at: 0,
        refs: Vec::new(),
        tags: Vec::new(),
        parents: parents.iter().map(|it| (*it).to_owned()).collect(),
    };
    let lanes =
        |at, above: &[bool], below: &[bool]| Lanes { at, above: above.to_vec(), below: below.to_vec() };
    // A straight line stays in the first lane.
    let straight = graph(&[commit("c", &["b"]), commit("b", &["a"]), commit("a", &[])]);
    assert_eq!(straight, [lanes(0, &[], &[true]), lanes(0, &[true], &[true]), lanes(0, &[true], &[])]);
    // A merge opens a second lane, which ends where the branch began.
    let merged =
        graph(&[commit("m", &["b", "x"]), commit("b", &["a"]), commit("x", &["a"]), commit("a", &[])]);
    assert_eq!(
        merged,
        [
            lanes(0, &[], &[true, true]),
            lanes(0, &[true, true], &[true, true]),
            lanes(1, &[true, true], &[true, true]),
            lanes(0, &[true, true], &[]),
        ]
    );
}

#[test]
fn a_project_shows_its_history_and_what_a_commit_changed() {
    let texts = texts();
    let has = |window: &Window, part: &str| window.rt.elements().iter().any(|it| it.path.contains(part));
    let mut window = Window::new(|app| *app = scene("history"));
    window.settle();
    assert!(window.shows(texts.history) && window.shows(demo::HISTORY[0].1));
    assert!(window.shows("v0.4.0") && window.shows("9f3c2a1 · Moritz"));
    // Words find commits by title, id or tag, whatever the case.
    for (words, left) in [("windows PFADE", 1), ("v0.1", 1), ("4b1e8", 1), ("nothing like it", 0), ("", 5)] {
        window.rt.update(|app, _| app.history.search = rune::TextEdit::new(words));
        window.settle();
        let shown = demo::HISTORY.iter().filter(|it| window.shows(it.1)).count();
        assert_eq!(shown, left, "{words}");
    }
    // A commit opens on a page of its own and asks for what it changed.
    window.click_text(demo::HISTORY[1].1);
    window.settle();
    assert_eq!(window.rt.state.history.viewing.as_deref(), Some(demo::HISTORY[1].0));
    assert!(has(&window, "/commit-page/") && window.rt.state.history.files.totals().is_none());
    let window = Window::new(|app| *app = scene("history-commit"));
    assert!(has(&window, "/commit-page/") && window.rt.state.history.files.totals().is_some());
    assert!(window.shows(demo::HISTORY[0].1) && has(&window, "/meta/copy"));
}

#[test]
fn files_that_github_refuses_are_named_before_the_commit() {
    let texts = texts();
    let has = |window: &Window, part: &str| window.rt.elements().iter().any(|it| it.path.contains(part));
    let window = Window::new(|app| *app = scene("commit-large"));
    assert!(has(&window, "/refused") && has(&window, "/warned"));
    assert!(window.shows(&format!("{} assets/intro.mp4 (182 MB)", texts.large_refused)));
    // In commits only what GitHub refuses, which keeps the push from starting.
    let kept = crate::commit::kept(window.rt.state.leaving.as_ref().unwrap(), texts);
    assert_eq!(kept, Some(format!("{} assets/intro.mp4 (182 MB)", texts.large_in_commits)));
    // Without such files, nothing is said.
    let window = Window::new(|app| *app = scene("commit-message"));
    assert!(!has(&window, "/refused") && !has(&window, "/warned"));
}

#[test]
fn the_messages_of_a_conversation_are_walked_with_the_keyboard() {
    let mut window = Window::sized((1100.0, 900.0), |app| *app = scene("older"));
    window.settle();
    let mine: Vec<_> = window
        .rt
        .state
        .chat
        .items()
        .iter()
        .filter(|it| matches!(it.kind, ItemKind::User { .. }))
        .map(|it| it.id)
        .collect();
    assert!(mine.len() >= 2, "{mine:?}");
    let step = |window: &mut Window, key: Key| {
        window.rt.key(KeyEvent { key, mods: Mods { alt: true, ..Mods::default() } });
        window.settle();
        window.rt.state.chat.sought()
    };
    // From the end upwards, and no further than the first.
    let last = *mine.last().unwrap();
    assert_eq!(step(&mut window, Key::Up), Some(last));
    let mut at = mine.len() - 1;
    while at > 0 {
        at -= 1;
        assert_eq!(step(&mut window, Key::Up), Some(mine[at]));
    }
    assert_eq!(step(&mut window, Key::Up), Some(mine[0]));
    assert_eq!(step(&mut window, Key::Down), Some(mine[1]));
    let texts = texts();
    window.rt.update(|app, _| app.show_page(Page::Shortcuts));
    window.settle();
    assert!(window.shows(texts.key_next_message) && window.shows(texts.key_previous_message));
}

#[test]
fn the_projects_are_walked_with_the_keyboard() {
    let mut window = Window::new(|app| {
        *app = scene("new");
        app.settings.rail = false;
    });
    window.settle();
    let projects: Vec<_> = overview::projects(&window.rt.state).iter().map(|it| it.id).collect();
    window.rt.update(|app, _| app.new_thread(Some(overview::projects(app)[0].id)));
    let step = |window: &mut Window, key: Key| {
        window.rt.key(KeyEvent { key, mods: Mods { cmd: true, alt: true, ..Mods::default() } });
        window.frame();
        let app = &window.rt.state;
        app.in_front().expect("one is in front")
    };
    // After the last it starts again.
    assert_eq!(step(&mut window, Key::Up), projects[projects.len() - 1]);
    for project in &projects {
        assert_eq!(step(&mut window, Key::Down), *project);
    }
    // The settings name both, so that they can be changed.
    let texts = texts();
    window.rt.update(|app, _| app.show_page(Page::Shortcuts));
    window.settle();
    assert!(window.shows(texts.key_next_project) && window.shows(texts.key_previous_project));
    // Where keys have words, they are those of the user's language.
    if !cfg!(target_os = "macos") {
        assert!(window.shows(texts.key_ctrl) && window.shows("↓"));
        let keys = window.rt.state.shortcuts.said(Shortcut::Settle, &crucible_kit::GERMAN);
        assert_eq!(keys.as_deref(), Some("Strg+Umschalt+S"));
    }
}

#[test]
fn the_list_shows_the_project_the_keyboard_goes_to() {
    let mut window = Window::sized(crate::settings::SMALLEST, |app| {
        *app = scene("new");
        app.settings.rail = false;
        let project = app.state.projects.values().next().expect("the scene has projects").clone();
        let thread = app.state.threads.values().find(|it| !it.pinned).expect("and threads").clone();
        for number in 0..24 {
            let (id, of) = (ThreadId::new(), ProjectId::new());
            let name = format!("project {number}");
            app.state.projects.insert(of, crucible_proto::Project { id: of, name, ..project.clone() });
            let state = ThreadState::Active;
            let project = Some(of);
            app.state
                .threads
                .insert(id, Thread { id, project, state, snoozed_until: None, ..thread.clone() });
        }
    });
    window.settle();
    let projects: Vec<_> = overview::projects(&window.rt.state).iter().map(|it| it.id).collect();
    let mut seen = std::collections::HashSet::new();
    // More projects than the list is high: once through all of them, and on from the last to the first.
    for _ in 0..=projects.len() {
        window.rt.key(KeyEvent { key: Key::Down, mods: Mods { cmd: true, alt: true, ..Mods::default() } });
        window.settle();
        let app = &window.rt.state;
        let to = app.in_front().expect("one is in front");
        let room = window.rect("list", |it| it.path.ends_with("/column/full/threads"));
        let heading = window.rect("heading", |it| it.path.ends_with(&format!("/{to}/heading")));
        let inside = heading[1] >= room[1] - 0.5 && heading[1] + heading[3] <= room[1] + room[3] + 0.5;
        assert!(inside, "{heading:?} in {room:?}");
        seen.insert(to);
    }
    assert_eq!(seen.len(), projects.len());
}

#[test]
fn the_list_shows_the_thread_that_is_opened_from_elsewhere() {
    let mut window = Window::sized(crate::settings::SMALLEST, |app| {
        *app = scene("windows");
        // More threads than the list is high.
        let one = app.thread().expect("a thread is open").clone();
        app.list.whole_folders.extend(one.project);
        for number in 0..40 {
            let id = ThreadId::new();
            let title = format!("thread {number}");
            app.state.threads.insert(id, Thread { id, title, pinned: false, ..one.clone() });
        }
    });
    window.settle();
    let in_sight = |window: &Window| {
        let open = window.rt.state.open.expect("a thread is open").to_string();
        let room = window.rect("list", |it| it.path.ends_with("/column/full/threads"));
        let row = window.rect("row", |it| it.path.contains("/full/threads/") && it.path.ends_with(&open));
        assert!(row[1] >= room[1] && row[1] + row[3] <= room[1] + room[3], "{row:?} in {room:?}");
    };
    // The palette, a notification and the usage open a thread without a press in the list.
    let last = titled(&window.rt.state, "thread 39").id;
    window.rt.update(|app, _| app.open(last));
    window.settle();
    in_sight(&window);
    let first = titled(&window.rt.state, "thread 0").id;
    window.rt.update(|app, _| app.open(first));
    window.settle();
    in_sight(&window);
}

#[test]
fn a_thread_gone_to_from_elsewhere_is_unfolded_in_the_list() {
    let mut window = Window::new(|app| *app = scene("windows"));
    window.settle();
    let shown = |window: &Window, id: ThreadId| {
        let id = id.to_string();
        window.rt.elements().iter().any(|it| it.path.contains("/column/") && it.path.ends_with(&id))
    };
    // A project that is folded away, and a thread in it that is not the open one.
    let app = &window.rt.state;
    let thread = app.state.threads.values().find(|it| Some(it.id) != app.open && it.project != app.project());
    let (thread, project) =
        thread.map(|it| (it.id, it.project.expect("it has a project"))).expect("one more");
    window.rt.update(|app, _| _ = app.list.closed.insert(project));
    window.settle();
    assert!(!shown(&window, thread));
    window.rt.update(|app, _| app.go_to(thread));
    window.settle();
    assert_eq!(window.rt.state.open, Some(thread));
    assert!(shown(&window, thread) && !window.rt.state.list.closed.contains(&project));

    // The same for what lies on a shelf that shows only how much it holds.
    let done = titled(&window.rt.state, "License check in CI").id;
    assert!(!window.rt.state.list.settled && !shown(&window, done));
    window.rt.update(|app, _| app.go_to(done));
    window.settle();
    assert!(window.rt.state.list.settled && shown(&window, done));

    // Opening alone unfolds nothing: what was open when the program ended comes back without undoing the
    // user's folding. The open thread is there all the same.
    window.rt.update(|app, _| {
        app.list.closed.insert(project);
        app.open(thread);
    });
    window.settle();
    assert_eq!(window.rt.state.open, Some(thread));
    assert!(window.rt.state.list.closed.contains(&project) && shown(&window, thread));
}

#[test]
fn a_click_on_a_button_leaves_the_keyboard_in_the_field() {
    let mut window = Window::new(|app| *app = scene("windows-project"));
    window.settle();
    let focused = |window: &Window| {
        window.rt.elements().iter().find(|it| it.focused).map(|it| it.path.clone()).unwrap_or_default()
    };
    window.click("/composer-field/write");
    window.frame();
    let field = focused(&window);
    assert!(field.contains("/composer/"), "{field}");
    window.click("/attach-what-trigger/attach");
    window.settle();
    window.press(Key::Escape);
    window.settle();
    assert_eq!(focused(&window), field);
    // The keyboard still reaches the button.
    window.rt.key(KeyEvent { key: Key::Tab, mods: Mods { shift: true, ..Mods::default() } });
    window.frame();
    let mut seen = Vec::new();
    for _ in 0..8 {
        seen.push(focused(&window));
        if seen.last().is_some_and(|it| it.ends_with("/attach")) {
            break;
        }
        window.rt.key(KeyEvent { key: Key::Tab, mods: Mods::default() });
        window.frame();
    }
    assert!(seen.iter().any(|it| it.ends_with("/attach")), "{seen:?}");
}

#[test]
fn the_pages_of_the_settings_are_one_stop_for_tab() {
    let mut window = Window::new(|app| {
        *app = scene("windows-settings");
        app.page_list = true;
    });
    window.settle();
    let focused =
        |window: &Window| window.rt.elements().iter().find(|it| it.focused).map(|it| it.path.clone());
    let press = |window: &mut Window, key: Key| {
        window.rt.key(KeyEvent { key, mods: Mods::default() });
        window.frame();
        focused(window).unwrap_or_default()
    };
    let shown = window.rt.state.page.expect("the settings are open");
    let mut stops = Vec::new();
    for _ in 0..60 {
        let at = press(&mut window, Key::Tab);
        if at.contains("/pages/") {
            stops.push(at);
        } else if !stops.is_empty() {
            break;
        }
    }
    // The path begins differently where the window draws its own frame.
    assert_eq!(stops.len(), 1, "{stops:?}");
    assert!(stops[0].ends_with(&format!("/pages/group-General/{shown:?}")), "{stops:?}");

    // Back in it, the arrows go from page to page, and only Enter shows the one they are on.
    window.rt.key(KeyEvent { key: Key::Tab, mods: Mods { shift: true, ..Mods::default() } });
    window.frame();
    let last = press(&mut window, Key::End);
    assert!(last.ends_with(&format!("/{:?}", Page::ALL[Page::ALL.len() - 1])), "{last}");
    assert_eq!(press(&mut window, Key::Down), last, "the list ends there");
    assert_eq!(window.rt.state.page, Some(shown));
    press(&mut window, Key::Enter);
    window.settle();
    assert_eq!(window.rt.state.page, Some(Page::ALL[Page::ALL.len() - 1]));
}

#[test]
fn a_low_window_keeps_what_a_popup_holds_inside_it() {
    let cases: [(&str, &str, &[&str]); 6] = [
        ("picker", "picker-content", &["/model-list", "/search"]),
        ("modes", "modes-content", &["/all", "/detail"]),
        ("info-menu", "info-menu-content", &["/info"]),
        ("palette", "palette-dialog", &["/entries"]),
        // The fields scroll, and what saves them stays in sight.
        ("setup-found", "setup-dialog-dialog", &["/scrolls", "/buttons"]),
        ("sign-in", "sign-in-dialog-dialog", &["/screen-place"]),
    ];
    let (wide, high) = crate::settings::SMALLEST;
    for (name, content, parts) in cases {
        let mut window = Window::sized((wide, high), |app| *app = scene(name));
        window.settle();
        let [left, top, width, height] = window.rect("the popup", |it| it.path.ends_with(content));
        // Where the window draws its own buttons, they lie above everything. A scene may imitate them.
        let own = window.rt.elements().into_iter().find(|it| it.path.ends_with("rune-caption"));
        let buttons =
            own.map(|it| it.rect[0]).or(window.rt.state.buttons.map(|it| wide - it)).unwrap_or(wide);
        assert!(top >= 0.0 && top + height <= high, "{name}: {top} {height}");
        assert!(top >= size::BAR_WINDOWS - 0.5 || left + width <= buttons, "{name}: {left} {top} {width}");
        for part in parts {
            let found = |it: &ElementInfo| it.path.contains(content) && it.path.ends_with(part);
            let [_, y, _, h] = window.rect(part, found);
            // What is longer scrolls inside it.
            assert!(y >= top - 0.5 && y + h <= top + height + 0.5, "{name}{part}: {y} {h} in {top} {height}");
        }
    }
}

#[test]
fn what_the_old_daemon_waits_for_is_said_in_full() {
    for language in [Language::German, Language::English] {
        let mut window = Window::new(|app| {
            *app = scene("outdated");
            app.settings.language = language;
        });
        window.settle();
        let said =
            window.rt.elements().into_iter().find(|it| it.text.is_some() && it.path.contains("/outdated/"));
        let said = said.expect("it says what it waits for");
        assert!(!said.text_cut && said.visible[2] >= said.rect[2] - 0.5, "{language:?}: {:?}", said.text);
    }
}

#[test]
fn the_window_follows_a_system_that_asks_for_more_contrast() {
    let mut window = Window::new(|app| *app = scene("windows-project"));
    window.settle();
    let tokens = window.rt.state.tokens(true);
    let (plain, clear) = (tokens.muted_foreground, tokens.clearer().muted_foreground);
    let written = |window: &Window, color: rune::Color| {
        window.rt.elements().iter().filter(|it| it.text.is_some() && it.text_color == Some(color)).count()
    };
    assert!(written(&window, plain) > 3 && written(&window, clear) == 0);
    // "Increase contrast" on macOS, a contrast theme on Windows, "High contrast" on GNOME.
    window.rt.set_system_increased_contrast(true);
    window.settle();
    assert!(written(&window, clear) > 3 && written(&window, plain) == 0);
    window.rt.set_system_increased_contrast(false);
    window.settle();
    assert!(written(&window, plain) > 3 && written(&window, clear) == 0);
}

#[test]
fn the_window_takes_the_colours_of_a_contrast_theme_of_the_system() {
    let mut window = Window::new(|app| *app = scene("conversation"));
    window.settle();
    let own = window.rt.state.tokens(true);
    // "Night sky" of Windows 11.
    let asks = demo::contrast(0x000000, 0xffffff, 0xd6b4fd, 0x2b2b2b, 0xffee32);
    let written = |window: &Window, color: rune::Color| {
        window.rt.elements().iter().filter(|it| it.text.is_some() && it.text_color == Some(color)).count()
    };
    let own_text = |window: &Window| written(window, own.foreground) + written(window, own.muted_foreground);
    assert!(own_text(&window) > 10 && written(&window, asks.text) == 0);
    window.rt.set_system_contrast(Some(asks));
    window.settle();
    // Everything is written in the colour of the system, second lines too.
    assert!(written(&window, asks.text) > 10 && own_text(&window) == 0);
    let card = window.rt.elements().into_iter().find(|it| it.path.ends_with("window/card")).map(|it| it.fill);
    assert_eq!(card, Some(asks.window), "the card is the window of the system");
    window.rt.set_system_contrast(None);
    window.settle();
    assert!(own_text(&window) > 10 && written(&window, asks.text) == 0);
}

#[test]
fn the_window_follows_the_size_of_text_of_the_system_as_far_as_it_has_room() {
    let wide = |window: &Window| window.rect("the window", |it| it.path.ends_with("window"))[2];
    let mut window = Window::new(|app| *app = scene("windows-project"));
    window.settle();
    assert_eq!((window.rt.state.drawn.get(), wide(&window)), (1.0, SIZE.0));
    // Windows: Settings, Accessibility, Text size.
    window.rt.set_system_text_scale(1.5);
    window.settle();
    assert_eq!(window.rt.state.drawn.get(), 1.5);
    assert!((wide(&window) - SIZE.0 / 1.5).abs() < 0.5, "{}", wide(&window));
    // More than the window has room for: as large as still holds what the smallest window holds.
    window.rt.set_system_text_scale(2.25);
    window.settle();
    let drawn = window.rt.state.drawn.get();
    assert_eq!(drawn, 1.7);
    let [.., width, height] = window.rect("the window", |it| it.path.ends_with("window"));
    assert!(
        width >= crate::settings::SMALLEST.0 && height >= crate::settings::SMALLEST.1,
        "{width} {height}"
    );
    // It rests while the window does.
    window.settle();
    assert_eq!(window.rt.state.drawn.get(), drawn);
    // A window at its smallest has no room for larger text, and a larger one has.
    window.rt.set_viewport(crate::settings::SMALLEST, 1.0);
    window.settle();
    assert_eq!((window.rt.state.drawn.get(), wide(&window)), (1.0, crate::settings::SMALLEST.0));
    window.rt.set_viewport((1760.0, 1080.0), 1.0);
    window.settle();
    assert_eq!(window.rt.state.drawn.get(), 2.25);
    window.rt.set_system_text_scale(1.0);
    window.settle();
    assert_eq!((window.rt.state.drawn.get(), wide(&window)), (1.0, 1760.0));
}

#[test]
fn the_size_that_is_set_and_the_size_of_the_system_multiply() {
    let large = Settings { size: 125, ..Settings::default() };
    let plenty = (4000.0, 3000.0);
    assert_eq!(large.zoom_in(1.0, plenty), 1.25);
    assert_eq!(large.zoom_in(1.2, plenty), 1.5);
    // Smaller text of the system needs no room.
    assert_eq!(Settings::default().zoom_in(0.9, crate::settings::SMALLEST), 0.9);
    // The size that is set stays, however little room there is: the smallest window follows it.
    assert_eq!(large.zoom_in(2.0, crate::settings::SMALLEST), 1.25);
    assert_eq!(Settings::default().zoom_in(f32::NAN, plenty), 1.0);
}

/// Where a ring of the keyboard is drawn that an element asked for itself.
fn rings(window: &Window) -> Vec<String> {
    let core = window.rt.core();
    let nodes = &core.tree.nodes;
    (0..nodes.len())
        .filter(|&at| core.node_focus_ring(at, None).is_some())
        .map(|at| nodes[at].path.to_string())
        .collect()
}

#[test]
fn every_row_of_the_list_the_keyboard_is_on_stands_out() {
    for name in ["windows", "windows-project", "one-list", "two-lines", "settled"] {
        let mut window = Window::new(|app| *app = scene(name));
        window.settle();
        let focused = |window: &Window| window.rt.elements().into_iter().find(|it| it.focused);
        let in_list = |it: &ElementInfo| it.path.contains("/column/full/threads/") && it.role != "button";
        for _ in 0..40 {
            window.press(Key::Tab);
            if focused(&window).is_some_and(|it| in_list(&it)) {
                break;
            }
        }
        window.press(Key::Home);
        let mut seen = Vec::new();
        for _ in 0..40 {
            window.settle();
            let on = focused(&window).expect("a row has the keyboard");
            if seen.last() == Some(&on.path) {
                break;
            }
            // Also the thread that is open, which looks the same under the pointer.
            assert_eq!(rings(&window), std::slice::from_ref(&on.path), "{name}: {}", on.role);
            seen.push(on.path);
            window.press(Key::Down);
        }
        assert!(seen.len() > 1, "{name}: {seen:?}");
    }
}

#[test]
fn every_stop_of_tab_shows_where_the_keyboard_is() {
    // A ring, the look of a row under the pointer, or the caret of a field.
    let mut missing = Vec::new();
    for name in ["windows-project", "windows-changes", "windows-settings", "terminal"] {
        let mut window = Window::new(|app| *app = scene(name));
        window.settle();
        let mut seen: Vec<String> = Vec::new();
        for _ in 0..120 {
            window.press(Key::Tab);
            window.settle();
            let Some(on) = window.rt.elements().into_iter().find(|it| it.focused) else { continue };
            if seen.contains(&on.path) {
                break;
            }
            let core = window.rt.core();
            let owner = core.default_ring_owner();
            let ringed = (0..core.tree.nodes.len()).any(|at| core.node_focus_ring(at, owner).is_some());
            // A terminal shows it with its own cursor.
            let own = on.path.contains("/terminal-") && on.path.ends_with("/screen");
            if !(ringed || on.hover > 0.99 || on.caret.is_some() || own) {
                missing.push(format!("{name}: {} ({})", on.path, on.role));
            }
            seen.push(on.path);
        }
        assert!(seen.len() > 10, "{name}: {seen:#?}");
    }
    assert!(missing.is_empty(), "{missing:#?}");
}

#[test]
fn a_page_of_the_settings_the_keyboard_is_on_stands_out() {
    let mut window = Window::new(|app| {
        *app = scene("windows-settings");
        app.page_list = true;
    });
    window.settle();
    let focused = |window: &Window| window.rt.elements().into_iter().find(|it| it.focused);
    for _ in 0..60 {
        window.press(Key::Tab);
        if focused(&window).is_some_and(|it| it.path.contains("/pages/")) {
            break;
        }
    }
    // A list rings none of its rows by itself. Both the page that is shown and the one below it have one.
    for _ in 0..2 {
        let on = focused(&window).expect("a page has the keyboard");
        assert!(on.path.contains("/pages/"), "{}", on.path);
        assert_eq!(rings(&window), [on.path]);
        window.press(Key::Down);
        window.settle();
    }
}

#[test]
fn a_long_list_is_walked_to_its_end_and_shows_the_row_the_keyboard_is_on() {
    let mut window = Window::new(|app| {
        *app = scene("windows");
        let one = app.thread().expect("a thread is open").clone();
        app.list.whole_folders.extend(one.project);
        for number in 0..300 {
            let id = ThreadId::new();
            app.state
                .threads
                .insert(id, Thread { id, title: format!("Faden {number}"), pinned: false, ..one.clone() });
        }
    });
    window.settle();
    let focused = |window: &Window| window.rt.elements().into_iter().find(|it| it.focused && !it.exiting);
    let list = window.rect("list", |it| it.path.ends_with("/column/full/threads"));
    // Rows out of sight are not built.
    let laid = window
        .rt
        .elements()
        .iter()
        .filter(|it| it.text.as_deref().is_some_and(|it| it.starts_with("Faden ")))
        .count();
    assert!(laid < 100, "{laid}");
    let open = window.rt.state.thread().expect("a thread is open").id;
    for _ in 0..40 {
        window.rt.key(KeyEvent { key: Key::Tab, mods: Mods::default() });
        window.frame();
        if focused(&window).is_some_and(|it| it.path.ends_with(&open.to_string())) {
            break;
        }
    }
    let mut seen = std::collections::HashSet::new();
    for step in 0..400 {
        window.rt.key(KeyEvent { key: Key::Down, mods: Mods::default() });
        window.frame();
        let at = focused(&window).expect("a row has the keyboard");
        // The row the keyboard is on is in sight, however far down it is.
        let [_, y, _, h] = at.rect;
        assert!(
            y >= list[1] - 0.5 && y + h <= list[1] + list[3] + 0.5,
            "step {step}: {:?} outside {list:?}",
            at.rect
        );
        if !seen.insert(at.path.clone()) {
            break;
        }
    }
    // It went through every thread of the project, those that were out of sight too.
    assert!(seen.len() > 300, "{}", seen.len());
}

#[test]
fn the_list_is_one_stop_for_tab_and_arrows_walk_it() {
    let mut window = Window::new(|app| *app = scene("windows"));
    window.settle();
    let focused =
        |window: &Window| window.rt.elements().iter().find(|it| it.focused).map(|it| it.path.clone());
    let press = |window: &mut Window, key: Key| {
        window.rt.key(KeyEvent { key, mods: Mods::default() });
        window.frame();
        focused(window).expect("something has the keyboard")
    };
    let open = window.rt.state.thread().expect("a thread is open").id;
    // Tab comes to the list once, at the thread that is open.
    let mut stops = Vec::new();
    for _ in 0..40 {
        let at = press(&mut window, Key::Tab);
        if at.contains("/column/full/threads/") {
            stops.push(at);
        } else if !stops.is_empty() {
            break;
        }
    }
    assert_eq!(stops.len(), 1, "{stops:?}");
    assert!(stops[0].ends_with(&open.to_string()), "{stops:?}");

    // Back in it, the arrows go from row to row and open nothing.
    window.rt.key(KeyEvent { key: Key::Tab, mods: Mods { shift: true, ..Mods::default() } });
    window.frame();
    assert_eq!(focused(&window).as_ref(), Some(&stops[0]));
    let below = press(&mut window, Key::Down);
    assert!(below.contains("/column/full/threads/") && below != stops[0], "{below}");
    assert_eq!(window.rt.state.thread().map(|it| it.id), Some(open));

    // The key for a menu opens the one of the row the keyboard is on.
    let of = |path: &str| path.rsplit('/').next().and_then(|it| it.parse::<ThreadId>().ok());
    let mut at = below;
    while of(&at).is_none() {
        at = press(&mut window, Key::Down);
    }
    let row = of(&at).expect("it is a thread's row");
    window.rt.key(KeyEvent { key: Key::Function(10), mods: Mods { shift: true, ..Mods::default() } });
    window.frame();
    assert_eq!(window.rt.state.list.menu.as_ref().map(|it| it.0), Some(row));
    window.rt.update(|app, _| app.list.menu = None);
    window.frame();

    // To the left it folds, to the right it unfolds, and it stays where it is.
    let mut heading = press(&mut window, Key::Home);
    while !heading.ends_with("/heading") {
        heading = press(&mut window, Key::Down);
    }
    let project = heading.trim_end_matches("/heading").rsplit('/').next().and_then(|it| it.parse().ok());
    let project: ProjectId = project.expect("it is a project's heading");
    assert_eq!(press(&mut window, Key::Left), heading);
    assert!(window.rt.state.list.closed.contains(&project));
    assert_eq!(press(&mut window, Key::Right), heading);
    assert!(!window.rt.state.list.closed.contains(&project));
}

#[test]
fn a_project_settles_all_it_is_done_with_at_once() {
    let mut window = Window::new(|app| {
        *app = scene("project-menu");
        let project = app.list.project_menu.take().unwrap().0;
        app.new_thread(Some(project));
    });
    window.settle();
    let project = window.rt.state.project().unwrap();
    let active = |app: &App| overview::all_of(app, Some(project), Shelf::Active).len();
    let (read, before) = (window.rt.state.read_of(project), active(&window.rt.state));
    // Only what is read and at rest goes. What is pinned, new or failed stays.
    assert!(!read.is_empty() && read.len() < before, "{} of {before}", read.len());
    for id in &read {
        let thread = &window.rt.state.state.threads[id];
        assert!(!thread.pinned && !thread.unread);
    }
    let offered = |window: &mut Window| {
        window.command('k');
        window.settle();
        window.press(Key::Text(texts().settle_read.into()));
        window.settle();
        window
            .rt
            .elements()
            .iter()
            .any(|it| it.role == "option" && it.label.as_deref() == Some(texts().settle_read))
    };
    assert!(offered(&mut window));
    window.press(Key::Enter);
    window.settle();
    let app = &window.rt.state;
    assert!(matches!(&app.list.notice, Some(Notice::Settled(threads, _)) if *threads == read));

    // With nothing of the kind left, it is not offered.
    window.rt.update(|app, _| {
        for id in &read {
            app.state.threads.get_mut(id).unwrap().state = ThreadState::Settled;
        }
    });
    window.settle();
    assert_eq!(active(&window.rt.state), before - read.len());
    assert!(!offered(&mut window));
}

#[test]
fn drafts_stay_with_their_thread() {
    let mut app = scene("new");
    let threads: Vec<_> = app.state.threads.keys().copied().take(2).collect();
    *app.draft_mut() = TextEdit::new("for a new thread");
    app.open(threads[0]);
    assert_eq!(app.draft().text, "");
    *app.draft_mut() = TextEdit::new("for the first");
    app.open(threads[1]);
    assert_eq!(app.draft().text, "");
    app.open(threads[0]);
    assert_eq!(app.draft().text, "for the first");
    // The one for a new thread waits in a row of its own.
    app.new_thread(None);
    assert_eq!(app.draft().text, "");
    let kept = app.kept_unsent();
    assert_eq!(kept.iter().map(|it| it.text.as_str()).collect::<Vec<_>>(), ["for a new thread"]);
    app.open_unsent(kept[0].id);
    assert_eq!(app.draft().text, "for a new thread");
}

#[test]
fn events_that_arrive_while_a_conversation_loads_are_kept() {
    let mut app = scene("new");
    let thread = *app.state.threads.keys().next().unwrap();
    let turn = |state| Turn {
        at: None,
        id: TurnId::new(),
        thread,
        state,
        started: 0,
        ended: None,
        usage: None,
        error: None,
        on_its_own: false,
        shared: false,
        compacts: false,
        fresh: false,
        using: None,
    };
    let event = |seq, turn: &Turn| News::from(Update::Event { seq, event: Event::Turn(turn.clone()) });
    app.open(thread);
    let (old, new) = (turn(TurnState::Finished), turn(TurnState::Running));
    app.hear(event(5, &old));
    app.hear(event(7, &new));
    assert!(!app.chat.working());
    app.hear(News::Conversation(
        thread,
        Conversation { seq: 6, turns: vec![old], items: Vec::new(), ..Conversation::default() },
    ));
    assert!(app.chat.working());
}

#[test]
fn a_thread_has_one_state() {
    let app = scene("one-list");
    let status = |title| overview::status(&app, titled(&app, title));
    assert_eq!(status("Check the logger"), Status::Permission);
    assert_eq!(status("Contact form"), Status::Failed);
    assert!(matches!(status("Adapt"), Status::Working(_)));
    assert!(matches!(status("Update"), Status::Idle(_)));
    // What asks for the user, what works on its own, and the rest, all without what is pinned.
    let [_, (_, waiting), (_, working), (_, idle)] = overview::sections(&app);
    let titles = |it: Vec<&Thread>| {
        it.into_iter().map(|it| it.title.split(' ').next().unwrap().to_owned()).collect::<Vec<_>>()
    };
    // The last one has news.
    assert_eq!(titles(waiting), ["Contact", "Sidebar"]);
    assert_eq!(titles(working), ["Adapt"]);
    assert_eq!(titles(idle), ["Update"]);
}

#[test]
fn a_snoozed_thread_comes_back_in_time_or_when_it_works() {
    let mut app = scene("new");
    let id = titled(&app, "Serve").id;
    let shelf = |app: &App| overview::shelf(app, &app.state.threads[&id]);
    assert!(shelf(&app) == Shelf::Snoozed);
    let now = app.now;
    app.now += 600 * 60_000;
    assert!(shelf(&app) == Shelf::Active);
    app.now = now;
    let turn = Turn {
        at: None,
        id: TurnId::new(),
        thread: id,
        state: TurnState::Running,
        started: now,
        ended: None,
        usage: None,
        error: None,
        on_its_own: false,
        shared: false,
        compacts: false,
        fresh: false,
        using: None,
    };
    app.hear(News::from(Update::Event { seq: 9, event: Event::Turn(turn) }));
    assert!(shelf(&app) == Shelf::Active);
}

#[test]
fn search_looks_at_title_project_and_branch() {
    let app = scene("new");
    let count = |search| overview::found(&app, search).len();
    assert_eq!(count("WEBSITE"), 3);
    assert_eq!(count("crucible logger"), 1);
    assert_eq!(count("flush"), 1);
    assert_eq!(count("nothing like this"), 0);
}

#[test]
fn times_are_shown_in_their_largest_unit() {
    let span = |seconds: u64| overview::span(1000, 1000 + seconds * 1000, &crucible_kit::GERMAN);
    assert_eq!(span(59), None);
    assert_eq!(span(60).unwrap(), "1 Min.");
    assert_eq!(span(7300).unwrap(), "2 Std.");
    assert_eq!(span(200_000).unwrap(), "2 T.");
    assert_eq!(overview::span(5000, 0, &crucible_kit::GERMAN), None);
    // Where there is little room.
    let short = |seconds: u64| overview::short(1000, 1000 + seconds * 1000);
    assert_eq!((short(59), short(60), short(7300)), (None, Some("1m".into()), Some("2h".into())));
    let lasting = |seconds: u64| overview::lasting(1000, 1000 + seconds * 1000);
    assert_eq!([lasting(42), lasting(1440), lasting(3900)], ["42s", "24m", "1h 5m"]);
}

#[test]
fn a_thread_is_renamed_put_away_and_brought_back() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("say Hello");
        window.until(|app| {
            app.open.and_then(|it| app.state.turns.get(&it)).is_some_and(|it| !it.state.is_active())
        });
        let id = window.rt.state.open.unwrap();
        let (thread, act) = (format!("/{id}"), "/over/aside");

        window.click_secondary(&thread);
        window.click("/rename");
        window.rt.settle_all();
        window.frame();
        window.rt.key(KeyEvent::from(Key::Text("say Hello again".into())));
        window.frame();
        window.rt.key(KeyEvent::from(Key::Enter));
        window.until(|app| app.state.threads[&id].title == "say Hello again");
        window.settle();

        window.click(act);
        window.until(|app| app.state.threads[&id].state == ThreadState::Settled);
        assert!(!window.rt.state.list.settled);
        // How far the list has moved by now depends on how fast the daemon answered.
        window.settle();
        window.click("/line/settled");
        window.settle();
        window.click_secondary(&thread);
        window.click("/archive");
        window.until(|app| app.state.threads[&id].state == ThreadState::Archived);
        assert_eq!(window.rt.state.open, None);
        window.click("/notice/undo");
        window.until(|app| app.state.threads[&id].state == ThreadState::Settled);

        // It can also be found and brought back much later.
        window.rt.state.archive(id);
        window.until(|app| app.state.threads[&id].state == ThreadState::Archived);
        window.settle();
        // Only the notice still speaks of it.
        assert!(!window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(&thread)));
        window.rt.update(|app, _| app.list.search = TextEdit::new("hello"));
        window.settle();
        assert!(window.shows("say Hello again"));
        window.click(act);
        window.until(|app| app.state.threads[&id].state == ThreadState::Active);
        assert_eq!(window.rt.state.problem, None);
    });
}

#[test]
fn settling_moves_on_and_can_be_undone() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let mut threads = Vec::new();
        for said in ["say one", "say two", "say three"] {
            window.new_thread();
            window.send(said);
            window.until(|app| {
                app.open.is_some_and(|it| app.state.turns.contains_key(&it)) && !app.chat.working()
            });
            threads.push(window.rt.state.open.unwrap());
        }
        let [one, two, three] = threads[..] else { panic!("{threads:?}") };
        let state = |app: &App, id: ThreadId| app.state.threads[&id].state;
        let listed = |app: &App| overview::listed(app).iter().map(|it| it.id).collect::<Vec<_>>();
        window.until(|app| listed(app) == [three, two, one]);

        // With its keys, and the one below it is there to go on with.
        window.rt.state.open(two);
        window.frame();
        let mods = Mods { cmd: true, shift: true, ..Mods::default() };
        window.rt.key(KeyEvent { key: Key::Command('s'), mods });
        window.frame();
        // On a busy computer the seconds that it can be undone may pass before anything is pressed.
        let keep_notice = |window: &mut Window| assert!(window.rt.state.list.noticed.take().is_some());
        keep_notice(&mut window);
        window.until(|app| state(app, two) == ThreadState::Settled);
        assert_eq!(window.rt.state.open, Some(one));
        window.settle();
        assert!(window.shows(texts().settled));
        window.click("/notice/undo");
        window.until(|app| state(app, two) == ThreadState::Active);
        assert_eq!(window.rt.state.open, Some(two));

        // The last of the list goes on with the one above it, several are done with together.
        window.rt.state.open(one);
        window.rt.state.settle_all(vec![one, two]);
        keep_notice(&mut window);
        window
            .until(|app| state(app, one) == ThreadState::Settled && state(app, two) == ThreadState::Settled);
        assert_eq!(window.rt.state.open, Some(three));
        window.settle();
        assert!(window.shows(&format!("{} 2,", texts().settled)));
        window.rt.state.undo();
        window.until(|app| listed(app).len() == 3);
        assert_eq!(window.rt.state.open, Some(one));

        // Without another one, a new thread of the project begins.
        let project = window.rt.state.project();
        window.rt.state.settle_all(vec![three, two]);
        window.until(|app| listed(app) == [one]);
        window.rt.state.settle(one, true);
        window.until(|app| listed(app).is_empty());
        assert_eq!((window.rt.state.open, window.rt.state.project()), (None, project));
        assert_eq!(window.rt.state.problem, None);
    });
}

#[test]
fn a_long_shelf_shows_its_newest_first() {
    let mut window = Window::sized((1280.0, 1400.0), |app| {
        *app = scene("new");
        let mut settled =
            app.state.threads.values().find(|it| it.state == ThreadState::Settled).unwrap().clone();
        for number in 0..14 {
            settled.id = ThreadId::new();
            settled.title = format!("Altes {number}");
            settled.updated += 1;
            app.state.threads.insert(settled.id, settled.clone());
        }
        app.list.settled = true;
    });
    let rows = |window: &Window| {
        let elements = window.rt.elements();
        let old = |it: &&ElementInfo| it.text.as_deref().is_some_and(|it| it.starts_with("Altes "));
        elements.iter().filter(|it| it.path.contains("/sidebar/")).filter(old).count()
    };
    assert_eq!(rows(&window), 10);
    assert!(window.shows(&(texts().show_more)(5)));
    window.click("/settled/more");
    window.settle();
    assert_eq!(rows(&window), 14);
}

#[test]
fn projects_and_threads_are_sorted_by_dragging() {
    let names = |app: &App| overview::projects(app).iter().map(|it| it.name.clone()).collect::<Vec<_>>();
    let mut window = Window::new(|app| *app = scene("new"));
    let before = names(&window.rt.state);
    let [first, second] = [0, 1].map(|it| overview::projects(&window.rt.state)[it].id);
    window.drag(&format!("/{first}/heading"), &format!("/{second}"), 0.9);
    assert_eq!(names(&window.rt.state), [before[1].as_str(), before[0].as_str()]);
    assert_eq!(window.rt.state.list.over, None);
    window.drag(&format!("/{first}/heading"), &format!("/{second}"), 0.1);
    assert_eq!(names(&window.rt.state), before);

    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let mut threads = Vec::new();
        for said in ["say one", "say two", "say three"] {
            window.new_thread();
            window.send(said);
            window.until(|app| {
                app.open.is_some_and(|it| app.state.turns.contains_key(&it)) && !app.chat.working()
            });
            threads.push(window.rt.state.open.unwrap());
        }
        let [one, two, three] = threads[..] else { panic!("{threads:?}") };
        let project = window.rt.state.thread().unwrap().project.unwrap();
        let order =
            move |app: &App| overview::of_project(app, project).iter().map(|it| it.id).collect::<Vec<_>>();
        window.until(|app| order(app) == [three, two, one]);
        // By their last work, there is nothing to sort.
        window.drag(&format!("/{one}"), &format!("/{three}"), 0.2);
        assert_eq!(order(&window.rt.state), [three, two, one]);

        // While nothing is pinned, a line above the threads of its project takes the first one and says so.
        let here = texts().pin_here;
        assert!(!window.shows(here));
        window.hold(&format!("/{one}"));
        assert!(window.shows(here));
        window.drop_and("/pin-here", 0.5, |_| {});
        window.until(|app| app.state.threads[&one].pinned);
        assert_eq!(order(&window.rt.state), [one, three, two]);
        assert!(!window.shows(here));
        window.drag(&format!("/{two}"), &format!("/{one}"), 0.8);
        window.until(|app| app.state.threads[&two].pinned);
        assert_eq!(order(&window.rt.state), [one, two, three]);
        window.drag(&format!("/{one}"), &format!("/{two}"), 0.8);
        assert_eq!(order(&window.rt.state), [two, one, three]);
        // Onto a thread that is not pinned, or the heading of its project, it is let go of.
        window.drag(&format!("/{two}"), &format!("/{three}"), 0.8);
        window.until(|app| !app.state.threads[&two].pinned);
        assert_eq!(order(&window.rt.state), [one, three, two]);
        window.drag_and(&format!("/{one}"), &format!("/{project}/heading"), 0.5, |window| {
            assert_eq!(window.rt.state.list.over, Some((Row::Top(project), false)));
        });
        window.until(|app| !app.state.threads[&one].pinned);
        let list = &window.rt.state.list;
        assert!(list.dragged.is_none() && list.over.is_none());
    });
}

#[test]
fn threads_are_shown_in_one_list_from_the_palette() {
    let mut window = Window::new(|app| *app = scene("permission"));
    let has = |window: &Window, path: &str| window.rt.elements().iter().any(|it| it.path.ends_with(path));
    let choose = |window: &mut Window, name: &str| {
        window.command('k');
        window.settle();
        window.press(Key::Text(name.into()));
        window.settle();
        window.press(Key::Enter);
        window.settle();
    };
    choose(&mut window, texts().boring_off);
    assert_eq!(window.rt.state.list.grouping, Grouping::State);
    assert!(has(&window, "/needs/rows") && has(&window, "/working/heading"));
    choose(&mut window, texts().boring_on);
    assert_eq!(window.rt.state.list.grouping, Grouping::Project);

    // The same for the threads of one agent.
    choose(&mut window, &texts().only_agent.replace("{}", "Codex"));
    let only = |window: &Window| window.rt.state.list.only.account.clone();
    assert_eq!(only(&window).as_deref(), Some("codex"));
    choose(&mut window, texts().all_agents);
    assert_eq!(only(&window), None);
}

/// What the list shows of a project.
fn folder_of(app: &App, project: ProjectId) -> overview::Folder<'_> {
    let found = overview::folders(app).0.into_iter().find(|it| it.0.id == project);
    found.expect("the project is in the list").1
}

/// Every thread is somewhere in the list, and only there, however they are spread over projects.
#[test]
fn the_folders_and_the_rest_hold_every_thread_once() {
    let window = Window::new(|app| {
        *app = scene("windows");
        let one = app.thread().expect("a thread is open").clone();
        let like = app.state.projects.values().next().expect("there is a project").clone();
        let ids: Vec<_> = (0..4).map(|_| ProjectId::new()).collect();
        // The last one is not known, as if it was taken out of the list.
        for id in &ids[..3] {
            app.state.projects.insert(*id, Project { id: *id, ..like.clone() });
        }
        for number in 0..23 {
            let (id, project) = (ThreadId::new(), ids.get(number % 5).copied());
            app.state
                .threads
                .insert(id, Thread { id, project, pinned: number == 9, side: None, ..one.clone() });
        }
    });
    let app = &window.rt.state;
    let (folders, free) = overview::folders(app);
    for (project, folder) in &folders {
        let there = folder.shown.iter().chain(&folder.hidden);
        assert!(there.clone().count() > 0);
        assert!(there.clone().all(|it| app.first_of(it.project.unwrap()) == project.id));
        let mut order = overview::of_project(app, project.id);
        order.retain(|it| folder.shown.iter().any(|shown| shown.id == it.id));
        assert!(order.iter().map(|it| it.id).eq(folder.shown.iter().map(|it| it.id)), "as they are sorted");
    }
    assert!(free.len() >= 8, "without a project, or with one that is gone");
    let mut found: Vec<_> = folders.iter().flat_map(|it| it.1.shown.iter().chain(&it.1.hidden)).collect();
    found.extend(&free);
    let mut found: Vec<_> = found.iter().map(|it| it.id).collect();
    let mut all: Vec<_> = overview::threads(app, overview::Shelf::Active).iter().map(|it| it.id).collect();
    found.sort();
    all.sort();
    assert_eq!(found, all);
}

#[test]
fn a_long_folder_holds_back_what_is_old() {
    let mut window = Window::sized((1280.0, 1800.0), |app| {
        *app = scene("windows");
        let one = app.thread().expect("a thread is open").clone();
        for number in 0..9 {
            let (id, title) = (ThreadId::new(), format!("Faden {number}"));
            app.state.threads.insert(id, Thread { id, title, pinned: false, updated: 0, ..one.clone() });
        }
    });
    window.settle();
    let project = window.rt.state.thread().and_then(|it| it.project).expect("it has a project");
    let threads = overview::of_project(&window.rt.state, project);
    // What is pinned there stands above those.
    let (all, first) = (threads.len(), 6 + threads.iter().filter(|it| it.pinned).count());
    assert!(threads[0].pinned);
    let count = |window: &Window| folder_of(&window.rt.state, project).shown.len();
    let more = format!("/{project}/more");
    assert_eq!(count(&window), first);
    assert!(window.shows(&(texts().show_more)(all - first)));
    window.click(&more);
    window.settle();
    assert_eq!(count(&window), all);
    window.click(&more);
    window.settle();
    assert_eq!(count(&window), first);
    // The open thread is there wherever it stands, also in a folded one. Its heading says how many are hidden.
    let old = folder_of(&window.rt.state, project).hidden[0].id;
    window.rt.update(|app, _| app.open(old));
    window.settle();
    assert_eq!(count(&window), first + 1);
    window.click(&format!("/{project}/heading"));
    window.settle();
    assert_eq!(count(&window), 1);
    let told = window.rt.elements().iter().any(|it| {
        it.path.ends_with(&format!("/{project}/heading/count")) && it.text == Some((all - 1).to_string())
    });
    assert!(told);
}

#[test]
fn the_list_is_limited_to_a_project_and_an_agent() {
    let mut window = Window::new(|app| *app = scene("limited"));
    window.settle();
    let app = &window.rt.state;
    let (listed, website) = (overview::listed(app), app.place());
    assert!(website.is_some() && !listed.is_empty());
    let within = |it: &&Thread| it.project == website && it.account == "claude";
    assert!(listed.iter().all(within));
    // A search finds only what is within the limits.
    assert!(overview::matching(app, "").iter().all(within));
    window.click("/limits/show-all");
    // The project stays, it is chosen elsewhere.
    let only = window.rt.state.list.only.clone();
    assert_eq!(only, Only { projects: website.into_iter().collect(), ..Only::default() });
}

#[test]
fn model_and_effort_are_chosen_with_the_keyboard() {
    let mut window = Window::new(|app| *app = scene("new"));
    window.click("/picker-trigger");
    window.settle();
    window.press(Key::Down);
    window.press(Key::Enter);
    window.settle();
    // That is all this window is for. How hard the model thinks is chosen in the one beside it.
    assert_eq!(window.rt.state.setup().model.as_deref(), Some("sonnet 5.5"));
    assert!(window.rt.state.picker.is_none());
    window.rt.update(|app, tx| app.pick_effort(tx));
    window.settle();
    assert_eq!(window.rt.state.setup().effort, None);
    for _ in 0..3 {
        window.press(Key::Down);
    }
    assert_eq!(window.rt.state.setup().effort, None, "looking around chooses nothing");
    window.press(Key::Enter);
    window.settle();
    assert_eq!(window.rt.state.setup().effort.as_deref(), Some("high"));
    window.press(Key::Up);
    window.press(Key::Enter);
    assert_eq!(window.rt.state.setup().effort.as_deref(), Some("medium"));
    // A letter goes to the next level that starts with it.
    window.rt.state.language = rune::system_languages().into_iter().next();
    let first = texts().effort_low.chars().next().unwrap().to_string();
    window.press(Key::Text(first));
    window.press(Key::Enter);
    assert_eq!(window.rt.state.setup().effort.as_deref(), Some("low"));
    window.press(Key::Escape);
    window.settle();
    assert!(window.rt.state.picker.is_none());
    assert!(window.shows(texts().effort_low));

    // A search goes through every agent.
    window.click("/picker-trigger");
    window.settle();
    window.press(Key::Text("pickle".into()));
    window.settle();
    assert!(!window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with("/places/at-claude")));
    window.press(Key::Enter);
    window.settle();
    let app = &window.rt.state;
    assert_eq!(app.account().unwrap().id, "opencode");
    // This agent has no efforts, so the one chosen before is gone.
    assert_eq!(app.setup().effort, None);
    assert!(app.picker.is_none());
    assert!(!window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with("/effort-trigger")));
}

#[test]
fn the_agents_at_the_side_are_reached_with_the_arrows() {
    let mut window = Window::new(|app| *app = scene("new"));
    window.click("/picker-trigger");
    window.settle();
    let place = |window: &Window| window.rt.state.picker.as_ref().map(|it| it.place().clone());
    window.press(Key::Left);
    window.settle();
    window.press(Key::Down);
    window.press(Key::Enter);
    window.settle();
    assert_eq!(place(&window), Some(Place::Account("codex".into())));
    // The keys are back in the search.
    window.press(Key::Text("sol".into()));
    window.settle();
    assert!(window.shows("GPT-6.2 Sol") && !window.shows("GPT-6.3 Astra"));
    let mods = Mods { cmd: true, ctrl: !cfg!(target_os = "macos"), shift: true, ..Mods::default() };
    window.rt.key(KeyEvent { key: Key::Up, mods });
    window.settle();
    assert_eq!(place(&window), Some(Place::Account("claude".into())));
    assert!(window.shows("Haiku 5.5"));
}

#[test]
fn a_model_can_have_efforts_of_its_own() {
    let mut window = Window::new(|app| {
        *app = scene("new");
        let agent = &mut app.accounts[2];
        agent.models[0].efforts = vec!["low".into(), "high".into()];
        agent.models.push(Model::new("plain", "Plain"));
    });
    let choose = |window: &mut Window, name: &str| {
        window.click("/picker-trigger");
        window.settle();
        window.press(Key::Text(name.into()));
        window.press(Key::Enter);
        window.settle();
    };
    choose(&mut window, "pickle");
    window.rt.update(|app, tx| app.pick_effort(tx));
    window.settle();
    window.press(Key::Down);
    window.press(Key::Down);
    window.press(Key::Enter);
    window.press(Key::Escape);
    window.settle();
    assert_eq!(window.rt.state.setup().effort.as_deref(), Some("high"));
    choose(&mut window, "plain");
    assert_eq!(window.rt.state.setup().effort, None, "this one has none");
}

#[test]
fn a_model_can_be_told_more_than_an_effort() {
    let mut window = Window::new(|app| {
        *app = scene("new");
        let pick = |id: &str, name: &str| Pick { id: id.into(), name: name.into(), detail: String::new() };
        let offer = |extra, choices| Offer { extra, choices };
        app.accounts[0].models[0].offers = vec![
            offer(Extra::Speed, vec![pick("priority", "Fast"), pick("warp", "Warp")]),
            offer(Extra::Thinking, vec![pick("off", "Off")]),
            offer(Extra::Window, vec![pick("1m", "1M")]),
        ];
        app.accounts[0].models[1].steady = true;
    });
    let has = |window: &Window, path: &str| {
        window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(path))
    };
    let told = |window: &Window, extra| window.rt.state.setup().extras.get(&extra).cloned();
    window.rt.update(|app, tx| app.pick_effort(tx));
    window.settle();
    window.click("/speed-list/speed-warp");
    window.settle();
    assert_eq!(told(&window, Extra::Speed).as_deref(), Some("warp"));
    // All of it stands in one list, and it stays open until all is chosen.
    let choose = |window: &mut Window, line: &'static str| {
        window.rt.update(move |_, tx| tx.focus(line, true));
        window.settle();
        window.press(Key::Enter);
        window.settle();
    };
    choose(&mut window, "thinking-off");
    assert_eq!(told(&window, Extra::Thinking).as_deref(), Some("off"));
    choose(&mut window, "thinking-default");
    assert_eq!(told(&window, Extra::Thinking), None);
    // The keys go through all of them.
    window.press(Key::End);
    window.press(Key::Enter);
    window.settle();
    assert_eq!(told(&window, Extra::Window).as_deref(), Some("1m"));
    // From there the arrow leads back to the models, and from a model here.
    window.press(Key::Left);
    window.settle();
    assert!(!has(&window, "/window-list") && window.rt.state.picker.is_some());
    window.press(Key::Right);
    window.settle();
    assert!(has(&window, "/window-list"));
    window.press(Key::Escape);
    window.settle();
    assert!(window.rt.state.picker.is_none());
    assert!(has(&window, "/speed/said"));

    // The next model takes neither, nor an effort.
    window.click("/picker-trigger");
    window.settle();
    window.press(Key::Down);
    window.press(Key::Enter);
    window.settle();
    assert!(window.rt.state.setup().extras.is_empty());
    assert!(!has(&window, "/effort-trigger"));
}

#[test]
fn models_are_found_by_agent_star_and_number() {
    let mut window = Window::new(|app| {
        *app = scene("picker");
        app.hidden.insert(("codex".into(), "gpt-6.2 sol".into()));
    });
    window.settle();
    assert!(window.shows("Haiku 5.5") && !window.shows("GPT-6.3 Astra"));
    window.click("/places/at-starred");
    window.settle();
    assert!(window.shows(texts().none_starred));

    // What the user left out comes back on request.
    window.click("/places/at-codex");
    window.settle();
    assert!(window.shows("GPT-6.3 Astra") && !window.shows("GPT-6.2 Sol"));
    window.click("/model-list/more");
    window.settle();
    assert!(window.shows("GPT-6.2 Sol"));

    // Looking around changes nothing. A model does, and closes the window.
    assert_eq!(window.rt.state.account().unwrap().id, "claude");
    window.click("/model-0/marks/star");
    window.settle();
    window.click("/places/at-starred");
    window.settle();
    assert!(window.shows("GPT-6.3 Astra") && !window.shows("GPT-6.2 Sol"));
    window.click("/model-0/name");
    window.settle();
    assert_eq!(window.rt.state.account().unwrap().id, "codex");
    assert!(window.rt.state.picker.is_none());

    // A number takes the model in that line.
    window.click("/picker-trigger");
    window.settle();
    window.click("/places/at-claude");
    window.settle();
    assert!(window.shows("Opus 5.5"));
    let mods = Mods { cmd: true, ctrl: !cfg!(target_os = "macos"), ..Mods::default() };
    window.rt.key(KeyEvent { key: Key::Text("2".into()), mods });
    window.settle();
    assert_eq!(window.rt.state.setup().model.as_deref(), Some("sonnet 5.5"));
}

#[test]
fn a_thread_stays_with_its_agent() {
    let mut window = Window::new(|app| {
        *app = scene("conversation");
        app.pick(&mut rune::Tx::default());
    });
    window.settle();
    let place = window.rt.state.picker.as_ref().map(|it| it.place().clone());
    window.click("/places/at-codex");
    window.settle();
    assert_eq!(window.rt.state.picker.as_ref().map(|it| it.place().clone()), place);
    assert!(!window.shows("GPT-6.3 Astra"));
}

#[test]
fn another_account_is_added_signed_in_and_removed() {
    with_daemon(|profile| {
        let mut window = Window::connected(profile);
        window.command(',');
        window.settle();
        window.click("/Agents");
        window.settle();
        // As the button for Codex does, which asks for no more than which agent.
        window.click("/add");
        window.settle();
        window.rt.update(|app, tx| app.sign_in_anew(tx));
        window.until(|app| app.agents.signing.as_ref().is_some_and(|it| it.pane.is_some()));
        let account = window.rt.state.accounts.iter().find(|it| it.own).unwrap().id.clone();
        assert!(window.shows("Scripted 2"));
        window.rt.state.end_signing();
        window.until(|app| app.agents.signing.is_none() && !app.agents.checking);
        // It is signed in all the same, so it stays.
        assert_eq!(window.rt.state.accounts.len(), 2);
        window.settle();
        // The new account is the one whose details are shown.
        window.click("/field/account-name");
        window.settle();
        window.command('a');
        window.press(Key::Text("Work".into()));
        window.press(Key::Enter);
        window.until(|app| app.accounts.iter().any(|it| it.name == "Work"));

        // One that nobody signed in to goes again.
        window.settle();
        window.click("/add");
        window.settle();
        window.rt.update(|app, tx| app.sign_in_anew(tx));
        window.until(|app| app.agents.signing.as_ref().is_some_and(|it| it.pane.is_some()));
        assert_eq!(window.rt.state.accounts.len(), 3);
        window.rt.state.end_signing();
        let unsigned = |app: &mut App| {
            let mut accounts = app.accounts.clone();
            accounts.iter_mut().filter(|it| it.name == "Scripted 2").for_each(|it| {
                it.problem = Some("not signed in".to_owned());
            });
            app.accounts_known(accounts);
        };
        unsigned(&mut window.rt.state);
        window.until(|app| app.accounts.len() == 2);

        for account in &mut window.rt.state.accounts {
            account.problem = account.own.then(|| "not signed in".to_owned());
        }
        window.click(&format!("/all/{account}"));
        window.frame();
        window.click("/account/acts/sign-in");
        assert!(window.rt.state.agents.signing.is_some());
        let said = format!("signed in to {account}");
        // On Windows the program says next that it waits for a key, and throws away one from before that.
        let waits = |text: &str| {
            let lines = text.lines().filter(|it| !it.trim().is_empty()).count();
            text.contains(&said) && (lines > 1 || !cfg!(windows))
        };
        window.until(|app| {
            let pane = app.agents.signing.as_ref().and_then(|it| it.pane.as_ref());
            pane.is_some_and(|it| waits(&it.1.text()))
        });
        window.settle();
        // Its text may be there before it waits for the key, and on Windows it throws away what came before
        // that. So the key is pressed until the program has taken it and is done.
        let start = Instant::now();
        while window.rt.state.agents.signing.is_some() {
            window.press(Key::Enter);
            for _ in 0..50 {
                window.frame();
                if window.rt.state.agents.signing.is_none() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(start.elapsed() < Duration::from_secs(60), "it took too long");
        }
        // The login is looked at again.
        window.until(|app| {
            app.agents.signing.is_none()
                && !app.agents.checking
                && app.accounts.iter().all(|it| it.problem.is_none())
        });

        window.settle();
        window.click("/tail/remove");
        window.settle();
        window.click("/buttons/act");
        window.until(|app| app.accounts.len() == 1);
    });
}

#[test]
fn several_models_get_the_same_task() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        git(folder.path(), &["init", "--quiet", "--initial-branch", "main"]);
        git(folder.path(), &["commit", "--quiet", "--allow-empty", "--message", "first"]);
        let mut window = Window::in_project(profile, folder.path());
        window.until(|app| app.repository().is_some());
        let models = ["one", "two", "three"].map(|it| Model::new(it, it));
        window.rt.state.accounts[0].models = models.to_vec();
        window.click("/line/text/input");
        window.settle();
        window.click("/picker-trigger");
        window.settle();
        assert!(!window.rt.state.apart);
        // Shift adds a model to the chosen one and takes it away again.
        let also = |window: &mut Window, key| {
            window.press(key);
            window.rt.key(KeyEvent { key: Key::Enter, mods: Mods { shift: true, ..Mods::default() } });
            window.settle();
        };
        also(&mut window, Key::Down);
        assert!(window.shows("one, two"));
        also(&mut window, Key::Down);
        assert!(window.shows(&texts().models_more.replacen("{}", "one, two", 1).replace("{}", "1")));
        also(&mut window, Key::Up);
        assert!(window.rt.state.apart && window.rt.state.others().len() == 1);
        window.press(Key::Escape);
        window.settle();
        assert!(window.rt.state.picker.is_none());

        window.send("say done");
        window.until(|app| app.state.threads.len() == 2);
        window.until(|app| {
            app.state.threads.keys().all(|it| app.state.turns.get(it).is_some_and(|it| !it.state.is_active()))
        });
        let app = &window.rt.state;
        let mut models: Vec<_> = app.state.threads.values().map(|it| it.model.as_deref()).collect();
        models.sort();
        assert_eq!(models, [None, Some("three")]);
        let at = |thread: &Thread| git(Path::new(&thread.workdir), &["rev-parse", "HEAD"]);
        let first = git(folder.path(), &["rev-parse", "HEAD"]);
        assert!(app.state.threads.values().all(|it| it.branch.is_some() && at(it) == first));
        assert_eq!(app.thread().unwrap().model, None);
        assert!(app.also.is_empty());
    });
}

#[test]
fn a_project_without_git_has_no_branches_to_choose() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let offers =
            |window: &Window| window.rt.elements().iter().any(|it| it.path.ends_with("/branches-trigger"));
        window.until(|app| app.project().is_some_and(|it| app.repositories.contains_key(&it)));
        window.settle();
        assert!(!offers(&window));
        git(folder.path(), &["init", "--quiet"]);
        git(folder.path(), &["commit", "--quiet", "--allow-empty", "--message", "first"]);
        window.rt.state.focus(false);
        window.rt.state.focus(true);
        window.wait("the repository", offers);
        assert!(window.rt.state.repository().is_some());
    });
}

#[test]
fn the_permissions_have_a_button_of_their_own_in_every_thread() {
    for name in ["conversation", "new"] {
        let mut window = Window::new(|app| *app = scene(name));
        window.settle();
        window.rt.update(|app, tx| app.open_modes(tx));
        window.settle();
        assert!(window.rt.state.picker.is_none() && window.rt.state.modes.is_some());
        window.press(Key::Escape);
        window.settle();
        assert!(window.rt.state.modes.is_none());

        window.click("/modes-trigger");
        window.settle();
        assert!(window.rt.state.modes.is_some());
        // The one that goes on already is changed by the daemon, which is not there.
        if name == "new" {
            window.click("/mode-full");
            window.settle();
            assert_eq!(window.rt.state.setup().mode, Mode::Full);
            assert!(window.rt.state.modes.is_none());
        }
    }
}

#[test]
fn another_agent_never_gets_a_mode_it_does_not_have() {
    let mut window = Window::new(|app| *app = scene("new"));
    window.click("/modes-trigger");
    window.rt.settle_all();
    window.click("/mode-full");
    assert_eq!(window.rt.state.setup().mode, Mode::Full);
    window.rt.settle_all();
    window.frame();
    window.click("/picker-trigger");
    window.rt.settle_all();
    window.frame();
    window.press(Key::Text("pickle".into()));
    window.press(Key::Enter);
    assert_eq!(window.rt.state.setup().mode, Mode::Supervised);
}

#[test]
fn what_was_typed_is_there_again_after_a_restart() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("window.json");
    let remembering = || {
        Window::new(|app| {
            *app = scene("new");
            app.clock = clock;
            app.remember(folder.path()).unwrap();
        })
    };
    let mut window = remembering();
    let thread = *window.rt.state.state.threads.keys().next().unwrap();
    let project = *window.rt.state.state.projects.keys().next().unwrap();
    *window.rt.state.draft_mut() = TextEdit::new("for a new thread");
    window.rt.state.open(thread);
    *window.rt.state.draft_mut() = TextEdit::new("for this one");
    window.rt.state.list.closed.insert(project);
    window.rt.state.list.grouping = Grouping::State;
    window.rt.state.list.only.projects = vec![project];
    window.rt.state.sidebar = false;
    window.rt.state.list.edge.wide = Some(300.0);
    window.rt.state.bare.insert(thread);
    window.rt.state.compared_to.insert(thread, "next".into());
    // Saved on its own, without closing the window.
    let start = Instant::now();
    while !std::fs::read_to_string(&file).is_ok_and(|it| it.contains("for this one")) {
        assert!(start.elapsed() < Duration::from_secs(20));
        window.frame();
        std::thread::sleep(Duration::from_millis(20));
    }
    drop(window);

    let mut window = remembering();
    assert_eq!(window.rt.state.kept_unsent()[0].text, "for a new thread");
    assert!(window.rt.state.list.closed.contains(&project));
    assert_eq!(window.rt.state.list.grouping, Grouping::State);
    // The scene makes its projects anew, so this one is no place to be in any more.
    assert_eq!(window.rt.state.list.only.projects, [project]);
    assert_eq!(window.rt.state.place(), None);
    assert!(!window.rt.state.sidebar && window.rt.state.bare.contains(&thread));
    assert_eq!(window.rt.state.list.edge.wide, Some(300.0));
    window.rt.state.open(thread);
    assert_eq!(window.rt.state.against().map(String::as_str), Some("next"));
    assert_eq!(window.rt.state.draft().text, "for this one");
    assert_eq!(window.rt.state.problem, None);
}

#[test]
fn a_sent_message_is_no_longer_a_draft() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.rt.state.remember(profile.data()).unwrap();
        let file = profile.data().join("window.json");
        *window.rt.state.draft_mut() = TextEdit::new("say hello");
        window.rt.state.save();
        assert!(std::fs::read_to_string(&file).unwrap().contains("say hello"));
        window.rt.state.send();
        assert!(!std::fs::read_to_string(&file).unwrap().contains("say hello"));
        window.until(|app| !app.chat.working());
    });
}

#[test]
fn an_unreadable_memory_is_set_aside() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("window.json"), "{\"draft\": \"half").unwrap();
    let mut app = App::new();
    app.remember(folder.path()).unwrap();
    assert_eq!(app.draft().text, "");
    let aside = std::fs::read_to_string(folder.path().join("window.json.unreadable")).unwrap();
    assert!(aside.contains("half"));
}

#[test]
fn the_palette_finds_the_pull_requests_of_the_project() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("pulls"));
    window.settle();
    let waiting: Vec<(u64, String)> =
        window.rt.state.waiting_pulls().iter().map(|it| (it.number, it.title.clone())).collect();
    assert!(!waiting.is_empty());
    let (number, title) = waiting[0].clone();
    window.rt.update(|app, tx| app.toggle_palette(tx));
    window.settle();
    window
        .rt
        .update(|app, _| app.palette.as_mut().unwrap().search = rune::TextEdit::new(format!("#{number}")));
    window.settle();
    assert!(window.shows(&title));
    window.press(Key::Enter);
    window.settle();
    assert!(window.rt.state.palette.is_none());
    assert!(window.shows(texts.pull_requests) || window.shows(&title));
    let project = window.rt.state.project().unwrap();
    assert_eq!(window.rt.state.pulls.viewing, Some((project, number)));
}

#[test]
fn the_palette_opens_threads_and_runs_actions() {
    let mut window = Window::new(|app| *app = scene("new"));
    let wanted = titled(&window.rt.state, "Contact form").id;
    window.command('k');
    window.rt.settle_all();
    window.frame();
    window.press(Key::Text("contact".into()));
    window.press(Key::Enter);
    assert!(window.rt.state.palette.is_none());
    assert_eq!(window.rt.state.open, Some(wanted));

    // Both languages work, whatever the system speaks.
    for name in ["toggle main side", "hauptseitenleiste"] {
        let before = window.rt.state.sidebar;
        window.rt.settle_all();
        window.command('k');
        window.rt.settle_all();
        window.frame();
        window.press(Key::Text(name.into()));
        window.press(Key::Enter);
        assert_eq!(window.rt.state.sidebar, !before);
    }

    window.rt.settle_all();
    window.command('k');
    window.rt.settle_all();
    window.frame();
    window.press(Key::Text("nothing like this".into()));
    window.press(Key::Enter);
    assert!(window.rt.state.palette.is_some());
    window.press(Key::Escape);
    assert!(window.rt.state.palette.is_none());
}

#[test]
fn the_palette_does_what_belongs_to_the_thread() {
    let clipboard = rune::clipboard::memory();
    let mut window = Window::new(|app| *app = scene("conversation"));
    window.rt.use_clipboard(&clipboard);
    for (name, done) in [("antwort kopieren", "copied"), ("umbenennen", "renaming"), ("modell", "picking")] {
        window.command('k');
        window.settle();
        window.press(Key::Text(format!(">{name}")));
        window.press(Key::Enter);
        window.settle();
        let app = &window.rt.state;
        let happened = match done {
            "copied" => clipboard.text().is_some_and(|it| it.starts_with("Fixed.")),
            "renaming" => app.list.renaming.as_ref().map(|it| it.0) == app.open,
            _ => app.picker.is_some(),
        };
        assert!(happened, "{name}");
    }
}

#[test]
fn the_palette_leads_to_lists_and_back() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("conversation"));
    window.command('k');
    window.settle();
    let has = |window: &Window, part: &str| window.rt.elements().iter().any(|it| it.path.contains(part));
    let typed = |window: &Window| window.rt.state.palette.as_ref().map(|it| it.search.text.clone());
    window.press(Key::Text("neuer thread in".into()));
    window.press(Key::Down);
    window.press(Key::Enter);
    window.settle();
    assert!(has(&window, "/entries/new-in-"), "the projects are listed");
    assert_eq!(typed(&window).as_deref(), Some(""));

    // What was typed before is there again on the way back, with either key.
    window.press(Key::Backspace);
    window.settle();
    assert_eq!(typed(&window).as_deref(), Some("neuer thread in"));
    window.press(Key::Down);
    window.press(Key::Enter);
    window.press(Key::Escape);
    window.settle();
    assert_eq!(typed(&window).as_deref(), Some("neuer thread in"));

    window.press(Key::Down);
    window.press(Key::Enter);
    window.press(Key::Text("website".into()));
    window.press(Key::Enter);
    let app = &window.rt.state;
    let website = app.project().unwrap();
    assert_eq!(app.state.projects[&website].name, "website");
    assert!(app.open.is_none() && app.palette.is_none());

    // With a sign before them the words only mean actions.
    window.command('k');
    window.settle();
    assert!(window.shows(texts.recent_threads) && window.shows("Contact form"));
    window.press(Key::Text(">".into()));
    window.settle();
    assert!(!window.shows(texts.recent_threads) && window.shows(texts.change_theme));
}

#[test]
fn a_new_thread_asks_for_its_project() {
    let mut window = Window::new(|app| *app = scene("conversation"));
    let before = window.rt.state.open;
    window.command('n');
    window.settle();
    assert!(window.rt.elements().iter().any(|it| it.path.contains("/entries/new-in-")));
    assert_eq!(window.rt.state.open, before);
    window.press(Key::Enter);
    window.settle();
    assert!(window.rt.state.open.is_none() && window.rt.state.palette.is_none());

    // There is nothing to ask with one project.
    let mut window = Window::new(|app| {
        *app = scene("conversation");
        let here = app.project();
        app.state.projects.retain(|id, _| Some(*id) == here);
    });
    window.command('n');
    window.settle();
    assert!(window.rt.state.open.is_none() && window.rt.state.palette.is_none());
}

#[test]
fn the_palette_looks_through_messages() {
    let mut window = Window::new(|app| *app = scene("new"));
    let other = titled(&window.rt.state, "Contact form").id;
    window.command('k');
    window.settle();
    window.press(Key::Text("spamschutz".into()));
    window.settle();
    window.rt.update(move |app, _| {
        let line =
            SaidLine {
                thread: other, item: ItemId::new(), text: "…der Spamschutz fehlt.".into(), own: true
            };
        app.palette_found("spamschutz".into(), Said { lines: vec![line], cut: false });
    });
    window.settle();
    assert!(window.shows(texts().in_messages) && window.shows("…der Spamschutz fehlt."));
    window.press(Key::Enter);
    assert_eq!(window.rt.state.open, Some(other));
}

#[test]
fn the_field_of_a_new_thread_stands_where_the_window_has_room() {
    let top = |high: f32| {
        let mut window = Window::sized((1100.0, high), |app| *app = scene("project"));
        window.settle();
        let question = window.rect("the question", |it| it.path.ends_with("/question"));
        let field = window.rect("the field", |it| it.path.ends_with("/composer-field"));
        assert!(question[1] + question[3] < field[1], "the question is right above the field");
        field[1]
    };
    let bar = size::BAR_WINDOWS.max(size::BAR);
    // A little above the middle of what is below the header, and near the bottom of a low window.
    assert!((top(900.0) - (450.0 - 80.0 + bar / 2.0)).abs() <= bar / 2.0);
    assert!((top(500.0) - (500.0 - 192.0)).abs() <= 1.0);
}

#[test]
fn a_font_is_shown_in_itself_and_put_back_with_one_press() {
    // The whole page fits, also where the bar above it is higher.
    let mut window = Window::sized((1280.0, 1000.0), |app| *app = scene("fonts"));
    window.settle();
    // The list of installed fonts is open, each written in itself.
    assert!(window.rt.state.typefaces.open[0].is_open());
    assert!(window.shows("Consolas") && window.shows(texts().font_usual));
    window.press(Key::Escape);
    window.settle();
    assert!(!window.rt.state.typefaces.open[0].is_open());
    window.click("/code-font/line/about/named/reset");
    window.settle();
    assert_eq!(window.rt.state.settings.code_font, crate::typefaces::Typeface(None));
    assert_eq!(window.rt.state.typeface(crate::typefaces::Slot::Code), crucible_theme::fonts::FAMILIES.1);
}

#[test]
fn branches_are_named_after_the_message() {
    let name = |message: &str| {
        let id = ThreadId::new();
        let name = crate::branch::name(message, id);
        let (name, end) = name.rsplit_once(['-', '/']).map(|it| (it.0.to_owned(), it.1.to_owned())).unwrap();
        assert!(id.to_string().ends_with(&end) && end.len() == 6, "{end}");
        name
    };
    assert_eq!(name("Prüfe die Größe!\nBitte bald"), "crucible/pruefe-die-groesse");
    assert_eq!(name("  ../.. --force ~^: @{x}  "), "crucible/force-x");
    assert_eq!(name("直して"), "crucible");
    assert_eq!(
        name("one two three four five six seven eight nine ten"),
        "crucible/one-two-three-four-five-six-seven-eight"
    );
    assert_eq!(name(&"x".repeat(90)).len(), "crucible/".len() + 40);
    // One started for an issue says which, so that a pull request from it closes that issue.
    let started = crate::branch::name("Issue #7: Crash on start", ThreadId::new());
    assert_eq!(crate::branch::issue(&started), Some(7));
    // Its number is not one of the repository.
    assert_eq!(crate::branch::issue(&crate::branch::name("Issue ENG-7: Crash", ThreadId::new())), None);
    assert_eq!(crate::branch::issue(&crate::branch::name("7 things to do", ThreadId::new())), None);
    assert_eq!(crate::branch::issue("feature/issue-7-x"), None);
}

fn git(folder: &Path, arguments: &[&str]) -> String {
    let identity =
        ["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "-c", "commit.gpgsign=false"];
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(identity)
        .args(arguments)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

#[test]
fn a_full_drive_or_a_large_project_is_pointed_out() {
    let texts = Texts::of(None);
    let mut app = App::new();
    let project = Project {
        id: ProjectId::new(),
        name: "p".into(),
        root: "/p".into(),
        trusted: true,
        folder: None,
        keep_builds: false,
        tracked: Vec::new(),
        actions: Vec::new(),
        own_actions: false,
        setup: None,
        icon: None,
        pinned: false,
        archived: false,
    };
    let folder = BuildFolder {
        path: "/p/target".into(),
        owner: "/p".into(),
        project: Some(project.id),
        threads: Vec::new(),
        bytes: 60_000_000_000,
        used: None,
        changed: false,
        kept: None,
        parts: Vec::new(),
    };
    app.state.projects.insert(project.id, project);
    assert_eq!(app.storage_warning(texts), None);
    let found =
        |at, free, folders| Measured { at: Some(at), folders, free: Some(free), ..Measured::default() };
    app.storage_known(found(5, 40_000_000_000, vec![folder.clone()]));
    assert_eq!(app.storage_warning(texts).as_deref(), Some("40.0 GB left"));
    app.settings.least_free = 25;
    assert_eq!(app.storage_warning(texts).as_deref(), Some("p: 60.0 GB of builds"));
    // Once it is deleted, older news do not bring it back.
    app.storage_cleaned("/p/target", Ok(()));
    app.storage_known(found(4, 1, vec![folder.clone()]));
    assert_eq!(app.storage_warning(texts), None);
    app.storage_known(found(6, 1, vec![folder]));
    app.settings.least_free = 0;
    app.settings.most_builds = 0;
    assert_eq!(app.storage_warning(texts), None);
}

#[test]
fn only_what_is_shown_is_deleted() {
    let mut window = Window::sized((1280.0, 2000.0), |app| *app = scene("storage-space"));
    assert_eq!(window.rt.state.storage.picked().len(), 2);
    let top = |window: &Window, path: &str| window.rect(path, |it| it.text.as_deref() == Some(path))[1];
    let (large, small) = ("/data/worktrees/crucible-0/target", "/data/worktrees/website-1f2e3d4c/target");
    assert!(top(&window, large) < top(&window, small));
    let recent = window.rt.state.storage.folders.iter().flatten().max_by_key(|it| it.used).unwrap();
    let recent = recent.path.clone();
    assert!(top(&window, &recent) > top(&window, large));
    window.rt.state.storage.order = crate::storage::Order::Use;
    window.click("/only-trigger");
    window.settle();
    assert!(top(&window, &recent) < top(&window, large));

    // What was left over belongs to no project, so it is not there with one.
    let project = window.rt.state.state.projects.values().find(|it| it.name == "crucible").unwrap().id;
    window.click(&format!("/only-option-{project}"));
    window.settle();
    assert!(!window.shows(small));
    assert_eq!((window.rt.state.storage.picked().len(), window.rt.state.storage.chosen.len()), (1, 2));
}

#[test]
fn a_build_folder_is_deleted_only_after_asking() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let target = folder.path().join("target");
        std::fs::create_dir_all(target.join("debug")).unwrap();
        std::fs::write(target.join("CACHEDIR.TAG"), "Signature: 8a477f597d28d172789f06886806bc55\n").unwrap();
        std::fs::write(target.join(".rustc_info.json"), "{}").unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.rt.state.show_page(Page::Storage);
        window.rt.state.folds.space = true;
        window.until(|app| app.storage.folders.as_ref().is_some_and(|it| it.len() == 1));
        // The user builds in the project's folder too, so it is not suggested.
        assert!(window.rt.state.storage.chosen.is_empty());
        window.click("/choose");
        assert_eq!(window.rt.state.storage.chosen.len(), 1);
        window.click("/head/delete");
        window.rt.settle_all();
        window.frame();
        assert!(target.exists());
        window.click("/buttons/act");
        window.until(|app| app.storage.folders.as_ref().is_some_and(Vec::is_empty));

        // The daemon keeps when it does that on its own.
        let project = *window.rt.state.state.projects.keys().next().unwrap();
        window.click("/clearing/rows/deleted/choice");
        window.until(|app| app.state.trees.clearing.deleted);
        window.rt.state.keep_builds(project, true);
        window.rt.state.set_terms(Terms { clean: 0, ..Terms::default() });
        window.until(|app| app.state.terms.clean == 0 && app.state.projects[&project].keep_builds);
        assert!(!target.exists() && folder.path().exists());
        assert_eq!(window.rt.state.problem, None);
    });
}

#[test]
fn work_is_committed_and_pushed_from_the_window() {
    with_daemon(|profile| {
        let (folder, server) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        git(server.path(), &["init", "--quiet", "--bare"]);
        git(folder.path(), &["init", "--quiet", "--initial-branch", "main"]);
        for (key, value) in
            [("user.name", "Test"), ("user.email", "test@example.invalid"), ("commit.gpgsign", "false")]
        {
            git(folder.path(), &["config", key, value]);
        }
        git(folder.path(), &["commit", "--quiet", "--allow-empty", "--message", "first"]);
        git(folder.path(), &["config", "core.autocrlf", "false"]);
        git(folder.path(), &["remote", "add", "origin", &server.path().to_string_lossy()]);
        git(folder.path(), &["push", "--quiet", "--set-upstream", "origin", "main"]);
        let mut window = Window::in_project(profile, folder.path());
        window.send("say done");
        window.until(|app| app.thread().is_some_and(|it| !it.title.is_empty()) && !app.chat.working());
        std::fs::write(folder.path().join("idea"), "one\n").unwrap();
        std::fs::write(folder.path().join("other"), "two\n").unwrap();
        window.rt.state.toggle_tab(Tab::Changes);
        window.until(|app| app.leaving.as_ref().is_some_and(|it| it.found.uncommitted));

        // Only one of the files goes along, with a message of the user's own.
        window.rt.update(App::start_commit);
        let files = |app: &App| Some(app.leaving.as_ref()?.commit.as_ref()?.files.as_ref()?.len());
        window.until(|app| files(app) == Some(2));
        window.rt.settle_all();
        window.frame();
        window.press(Key::Text("Keep an idea".into()));
        window.click("/files/edit");
        window.settle();
        window.click("/file-other/take");
        window.settle();
        window.click("/buttons/act");
        let rests = |app: &App| app.leaving.as_ref().is_some_and(|it| !it.busy());
        window.until(|app| rests(app) && app.leaving.as_ref().unwrap().found.commits.len() == 1);
        let leaving = window.rt.state.leaving.as_ref().unwrap();
        assert!(leaving.found.uncommitted && leaving.commit.is_none());
        assert_eq!(leaving.found.commits[0].title, "Keep an idea");
        assert!(matches!(&leaving.did, Some((Did::Committed(it), _)) if it.title == "Keep an idea"));

        // The rest goes to the branch that everyone works from only after a question, and without a model it is
        // called like the thread.
        window.rt.update(|app, _| app.take_step(Act::Commit(Onward::Push)));
        window.settle();
        assert!(window.shows(texts().commit_push_usual) && rests(&window.rt.state));
        window.click("/buttons/there");
        window.until(|app| {
            let found = &app.leaving.as_ref().unwrap().found;
            rests(app) && !found.uncommitted && found.commits.is_empty()
        });
        let there = git(server.path(), &["log", "-2", "--format=%an: %s", "main"]);
        assert_eq!(there.trim(), "Test: say done\nTest: Keep an idea");
        let did = window.rt.state.leaving.as_ref().unwrap().did.clone();
        assert!(matches!(did, Some((Did::Pushed(Some(_), to), _)) if to == "origin/main"));

        // A commit can be looked at by itself, and so can what follows it, which can go back to it.
        std::fs::write(folder.path().join("idea"), "one\ntwo\nthree\n").unwrap();
        git(folder.path(), &["commit", "--quiet", "--all", "--message", "more"]);
        std::fs::write(folder.path().join("idea"), "one\ntwo\n").unwrap();
        window.rt.state.look_at_changes();
        window.until(|app| app.leaving.as_ref().is_some_and(|it| it.found.commits.len() == 1));
        assert!(window.rt.state.can_discard());
        let commit = window.rt.state.leaving.as_ref().unwrap().found.commits[0].clone();
        window.rt.state.choose_changes(Source::Commit(commit));
        window.until(|app| app.review.totals() == Some((2, 0)));
        assert!(!window.rt.state.can_discard());
        window.rt.state.choose_changes(Source::Uncommitted);
        window.until(|app| app.review.totals() == Some((0, 1)));
        assert!(window.rt.state.can_discard());
        window.rt.state.discard(vec!["idea".into()], None);
        window.until(|app| app.review.totals() == Some((0, 0)));
        assert_eq!(std::fs::read_to_string(folder.path().join("idea")).unwrap(), "one\ntwo\nthree\n");
        assert_eq!(window.rt.state.problem, None);
    });
}

#[test]
fn an_older_answer_does_not_take_away_the_message_of_a_commit() {
    let mut window = Window::new(|app| *app = scene("commit-message"));
    let thread = window.rt.state.open.unwrap();
    let open = window.rt.state.leaving.as_ref().unwrap().found.clone();
    let committed = Outgoing { uncommitted: false, ..open.clone() };
    let written = |window: &Window| window.rt.state.leaving.as_ref().unwrap().commit.is_some();
    window.rt.update(|app, _| app.hear(News::Outgoing(thread, 2, Some(open))));
    window.rt.update(|app, _| app.hear(News::Outgoing(thread, 1, Some(committed.clone()))));
    assert!(written(&window) && window.rt.state.leaving.as_ref().unwrap().found.uncommitted);
    window.rt.update(|app, _| app.hear(News::Outgoing(thread, 3, Some(committed))));
    assert!(!written(&window));
}

#[test]
fn a_new_thread_can_work_in_a_worktree_of_its_own() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        git(folder.path(), &["init", "--quiet", "--initial-branch", "main"]);
        git(folder.path(), &["commit", "--quiet", "--allow-empty", "--message", "first"]);
        git(folder.path(), &["branch", "next"]);
        let mut window = Window::in_project(profile, folder.path());
        window.until(|app| app.repository().is_some_and(|it| it.branch.as_deref() == Some("main")));
        window.click("/line/text/input");
        window.settle();
        window.click("/workspace-menu-trigger");
        window.settle();
        window.press(Key::Down);
        window.press(Key::Enter);
        window.settle();
        assert!(window.rt.state.apart && !window.rt.state.folders);
        // Found by a part of its name.
        window.click("/branches-trigger");
        window.settle();
        window.press(Key::Text("nex".into()));
        window.settle();
        window.press(Key::Enter);
        window.settle();
        assert_eq!(window.rt.state.base().map(String::as_str), Some("next"));
        window.send("say done");
        window.until(|app| {
            app.open.is_some() && app.thread().is_some_and(|it| it.unread || !it.title.is_empty())
        });
        // It is there before its turn is, and its folder comes with that.
        window.until(|app| {
            let id = app.thread().unwrap().id;
            app.state.turns.contains_key(&id) && app.state.active_turn(id).is_none()
        });
        let thread = window.rt.state.thread().unwrap().clone();
        let branch = thread.branch.unwrap();
        assert_eq!(thread.base.as_deref(), Some("next"));
        assert!(branch.starts_with("crucible/say-done-"), "{branch}");
        assert_eq!(git(Path::new(&thread.workdir), &["branch", "--show-current"]), branch);
        assert_eq!(git(folder.path(), &["branch", "--show-current"]), "main");

        // Going back shows what it undoes, and can itself be undone.
        let tree = Path::new(&thread.workdir);
        std::fs::write(tree.join("idea"), "one").unwrap();
        let turn = window.rt.state.chat.asked()[0];
        window.rt.state.keep_files(turn);
        window.until(|app| app.thread().is_some_and(|it| it.kept.len() == 1));
        window.rt.state.keep_files(turn);
        window.until(|app| app.thread().is_some_and(|it| it.kept.is_empty()));
        window.click("/rewind");
        window.until(|app| app.rewound().is_some());
        window.settle();
        window.click("/rewound/acts/files");
        window.until(|app| app.going_back.is_some());
        assert!(window.shows("idea") && tree.join("idea").exists());
        window.click("/buttons/act");
        window.until(|app| matches!(app.list.notice, Some(Notice::Restored(..))));
        assert!(!tree.join("idea").exists());
        window.click("/notice/undo");
        window.until(|app| matches!(app.list.notice, Some(Notice::Restored(..))));
        assert_eq!(std::fs::read_to_string(tree.join("idea")).unwrap(), "one");

        // A single file goes back from the diff, and comes back the same way.
        std::fs::write(tree.join("other"), "one").unwrap();
        window.rt.state.toggle_tab(Tab::Changes);
        window.until(|app| app.review.totals() == Some((1, 0)) || app.review.totals() == Some((2, 0)));
        window.rt.state.look_at_changes();
        window.until(|app| app.review.totals() == Some((2, 0)));
        window.settle();
        // The first press is forgotten after three seconds, so the second one follows at once.
        window.click("/discard");
        window.click("/discard");
        window.until(|app| matches!(app.list.notice, Some(Notice::Discarded(..))));
        assert!(!tree.join("idea").exists() && tree.join("other").exists());
        window.until(|app| app.review.totals() == Some((1, 0)));
        window.click("/notice/undo");
        window.until(|app| app.review.totals() == Some((2, 0)));
        assert_eq!(std::fs::read_to_string(tree.join("idea")).unwrap(), "one");
        assert!(window.rt.state.list.notice.is_none());
        std::fs::remove_file(tree.join("other")).unwrap();
        std::fs::remove_file(tree.join("idea")).unwrap();
        window.rt.state.toggle_tab(Tab::Changes);

        // What is not saved is shown before it is lost.
        std::fs::write(tree.join("draft"), "").unwrap();
        window.rt.state.show_page(Page::Storage);
        window.rt.state.folds.space = true;
        window.until(|app| app.storage.worktrees.len() == 1);
        window.click("/action/remove");
        window.until(|app| app.unsaved.is_some());
        assert!(window.shows("draft"));
        window.click("/buttons/cancel");
        assert!(window.rt.state.unsaved.is_none() && tree.join("draft").exists());
        window.rt.state.remove_worktree(thread.id);
        window.until(|app| app.unsaved.is_some());
        window.click("/buttons/act");
        window.until(|app| {
            let left =
                || std::fs::read_dir(tree).map(|it| it.flatten().map(|it| it.path()).collect::<Vec<_>>());
            assert_eq!(app.problem, None, "left in the worktree: {:?}", left());
            matches!(app.list.notice, Some(Notice::WorktreeRemoved))
        });
        assert!(!tree.exists() && window.rt.state.storage.worktrees.is_empty());
        assert_eq!(git(folder.path(), &["branch", "--list", &branch]).trim(), branch);
        assert_eq!(window.rt.state.problem, None);
    });
}

#[test]
fn the_changes_of_a_thread_stand_beside_its_chat() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        git(folder.path(), &["init", "--quiet"]);
        // Git for Windows would write the file back with other line ends.
        git(folder.path(), &["config", "core.autocrlf", "false"]);
        std::fs::write(folder.path().join("notes"), "one\n").unwrap();
        git(folder.path(), &["add", "."]);
        git(folder.path(), &["commit", "--quiet", "--message", "first"]);
        std::fs::write(folder.path().join("notes"), "one\ntwo\nthree\n").unwrap();

        let mut window = Window::in_project(profile, folder.path());
        window.rt.state.ignore_space(false);
        window.send("say done");
        window.until(|app| app.review.totals() == Some((2, 0)));
        window.click("/header/panels/right-panel");
        window.settle();
        window.click("/surfaces/changes");
        window.settle();
        window.rect("the scope", |it| it.path.ends_with("/scope/sources-trigger"));
        // Files begin closed until the user wants it otherwise.
        assert!(window.shows("notes") && !window.shows("three"));
        window.rt.state.review.fold_new(false);
        window.rt.update(|app, tx| app.review.go_to(0, tx));
        window.settle();
        assert!(window.shows("three"));

        // Words are looked for while they are typed.
        window.command('f');
        window.settle();
        window.press(Key::Text("t".into()));
        window.settle();
        assert!(window.shows("1 / 2"));
        window.press(Key::Enter);
        window.settle();
        assert!(window.shows("2 / 2"));
        window.press(Key::Escape);
        window.settle();
        assert!(!window.shows("2 / 2") && window.rt.state.panel.open);

        // The tree beside them leads to a file.
        window.click("/bar/ways/tree");
        window.settle();
        window.click("/tree/viewport/rows/notes");
        window.settle();
        assert!(window.rt.state.review.aside().tree && window.shows("three"));
        window.click("/bar/ways/tree");
        window.settle();

        // A single section goes back, and comes back like a file. The window may not learn by itself what is changed
        // below, or the menu would close.
        window.rt.state.stirs.off = true;
        window.rt.state.stirs_lost();
        let notes = || std::fs::read_to_string(folder.path().join("notes")).unwrap();
        window.click_secondary("/df0.n2");
        window.click("/discard-section");
        window.until(|app| matches!(app.list.notice, Some(Notice::Discarded(..))));
        assert_eq!(notes(), "one\n");
        window.until(|app| app.review.totals() == Some((0, 0)));
        window.click("/notice/undo");
        window.until(|app| app.review.totals() == Some((2, 0)));
        assert_eq!(notes(), "one\ntwo\nthree\n");
        // What was changed meanwhile is not touched, but shown.
        std::fs::write(folder.path().join("notes"), "one\ntwo\nfour\nthree\n").unwrap();
        window.click_secondary("/df0.n2");
        window.click("/discard-section");
        window.until(|app| app.review.totals() == Some((3, 0)) && app.problem.is_some());
        assert_eq!(window.rt.state.problem.take().and_then(|it| it.reason), Some(Reason::Moved));
        std::fs::write(folder.path().join("notes"), "one\ntwo\nthree\n").unwrap();

        // A whole file goes back only after a second press.
        window.click("/discard");
        window.frame();
        assert!(window.shows(texts().discard_sure) && notes() == "one\ntwo\nthree\n");
        window.click("/discard");
        window.until(|app| app.review.totals() == Some((0, 0)));
        assert_eq!(notes(), "one\n");
        window.click("/notice/undo");
        window.until(|app| app.review.totals() == Some((2, 0)));

        // What changes while nobody works is seen the next time the changes are opened.
        std::fs::write(folder.path().join("new"), "file\n").unwrap();
        window.click("/tabs/panels/right-panel");
        window.command('d');
        window.until(|app| app.review.totals() == Some((3, 0)));
        window.click("/layout-1");
        assert!(window.rt.state.review.is_split());

        // A line that only moved to the right does not count if the user does not want to see that.
        std::fs::write(folder.path().join("notes"), "  one\ntwo\nthree\n").unwrap();
        window.rt.state.ignore_space(true);
        window.until(|app| app.review.totals() == Some((3, 0)) && app.review.ignores_space());
        window.rt.state.ignore_space(false);
        window.until(|app| app.review.totals() == Some((4, 1)));
        std::fs::write(folder.path().join("notes"), "one\ntwo\nthree\n").unwrap();

        // The agent changed nothing itself during its turn.
        window.rt.state.choose_changes(Source::LastTurn);
        window.until(|app| app.review.totals() == Some((0, 0)));
        window.rt.state.choose_changes(Source::Thread);
        window.until(|app| app.review.totals().is_some_and(|it| it.0 > 0));

        // Comments stay with their thread and go to the agent together.
        let thread = window.rt.state.open.unwrap();
        let comment = |line, text: &str| Comment {
            path: "notes".into(),
            from: line,
            to: line,
            text: text.into(),
            ..Comment::default()
        };
        window.rt.state.review.set_comments(vec![comment(2, "say first"), comment(3, "say second")]);
        window.command('n');
        assert!(window.rt.state.review.comments().is_empty());
        window.rt.state.open(thread);
        window.until(|app| app.review.totals().is_some() && !app.chat.working());
        assert!(window.shows("say first"));
        let before = window.rt.state.state.turns[&thread].id;
        window.click("/comments/send");
        assert!(window.rt.state.review.comments().is_empty());
        window.until(|app| {
            let turn = &app.state.turns[&thread];
            turn.id != before && turn.state == TurnState::Finished && !app.chat.working()
        });
        assert!(window.shows("first") && window.shows("second"));
        assert_eq!(window.rt.state.problem, None);
    });
}

#[test]
fn a_narrow_chat_drops_words_before_buttons() {
    let shown = |width| {
        let mut window = Window::sized((width, 700.0), |app| {
            *app = scene("conversation");
            let thread = app.open.and_then(|it| app.state.threads.get_mut(&it)).unwrap();
            (thread.mode, thread.effort) = (Mode::Supervised, Some("high".to_owned()));
        });
        window.frame();
        let [x, _, send, _] = window.rect("send", |it| it.path.ends_with("/controls/send"));
        assert!(x + send <= width, "{width}: sending has its place");
        let model = window.rect("model", |it| it.path.ends_with("/picker-trigger"));
        assert!(model[0] + model[2] <= x, "{width}: nothing overlaps");
        let mut new = Window::sized((width, 700.0), |app| *app = scene("new"));
        new.frame();
        let [from, to] =
            ["/around/where", "/around/how"].map(|end| new.rect(end, |it| it.path.ends_with(end)));
        assert!(from[0] + from[2] <= to[0] && to[0] + to[2] <= width, "{width}: {from:?} {to:?}");
        let elements = window.rt.elements();
        let has = |key: &str| elements.iter().any(|it| it.path.ends_with(key));
        let effort = |it: &ElementInfo| it.path.contains("/effort-trigger/") && it.path.ends_with("/said");
        (has("/header/place"), elements.iter().any(effort))
    };
    assert_eq!(shown(1000.0), (true, true));
    assert_eq!(shown(760.0), (true, false));
    assert_eq!(shown(640.0), (true, false));
}

#[test]
fn the_changes_cover_the_chat_if_there_is_no_room_for_both() {
    let chat = |size| {
        let mut window = Window::sized(size, |app| *app = scene("changes"));
        window.frame();
        (window.rect("chat", |it| it.path.ends_with("/chat"))[2], window)
    };
    let (beside, _) = chat(SIZE);
    assert!((480.0..490.0).contains(&beside), "{beside}");
    let (covered, mut window) = chat((1040.0, 700.0));
    assert!(covered > 650.0, "{covered}");
    // The rest of the chat closes it.
    window.settle();
    window.press_at(400.0, 300.0);
    window.settle();
    assert!(!window.rt.state.panel.open);
    window.command('d');
    window.settle();
    window.click("/tabs/panels/right-panel");
    assert!(!window.rt.state.panel.open);
    window.command('d');
    assert!(window.rt.state.panel.open);
}

#[test]
fn the_interface_speaks_the_language_that_is_chosen() {
    let mut window = Window::sized((1440.0, 1500.0), |app| *app = scene("settings-notices"));
    window.settle();
    let (german, english) = (&crucible_kit::GERMAN, &crucible_kit::ENGLISH);
    for (choice, texts, other) in [(1, german, english), (2, english, german), (1, german, english)] {
        window.click("/language-choice-trigger");
        window.settle();
        // Each language is offered in its own words, whichever is spoken.
        assert!(window.shows("Deutsch") && window.shows("English"));
        window.click(&format!("/language-choice-option-{choice}"));
        window.settle();
        assert!(window.shows(texts.project_order) && !window.shows(other.project_order));
    }
    // It is a setting like the others: kept, and found by the search.
    let kept = serde_json::to_string(&window.rt.state.settings).unwrap();
    assert!(kept.contains(r#""language":"german""#), "{kept}");
    let old: Settings = serde_json::from_str("{}").unwrap();
    assert_eq!(old, Settings::default());
}

#[test]
fn settings_take_effect_at_once_and_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let mut window = Window::sized((1600.0, 1500.0), |app| {
        *app = scene("conversation");
        app.remember(dir.path()).unwrap();
    });
    let dock = |window: &Window| window.rect("dock", |it| it.path.ends_with("/dock-place/dock"))[2];
    assert_eq!(dock(&window), 736.0);
    window.command(',');
    assert!(window.shows("System"));
    window.click("/grouping/choice");
    window.click("/group-General/Appearance");
    window.settle();
    window.click("/scheme/light");
    window.choose("chat-width", 1);
    window.click("/type/rows/more/head");
    window.settle();
    window.click("/ligatures/choice");
    // It is only for the dark, so that the window turns dark for it.
    window.click("/pictures/row-0/Cloudbreaker/foot");
    let settings = window.rt.state.settings;
    assert_eq!(
        settings,
        Settings {
            language: demo::language().unwrap_or_default(),
            brightness: Brightness::Dark,
            theme: Both {
                dark: crate::themes::Choice::Named(Named::Cloudbreaker),
                light: crate::themes::Choice::Named(Named::Crucible),
            },
            chat_width: ChatWidth::Wide,
            ligatures: true,
            ..Settings::default()
        }
    );
    assert!(settings.dark(false));
    assert_eq!(window.rt.state.list.grouping, Grouping::State);

    // What lies on top closes first.
    window.command('k');
    window.press(Key::Escape);
    assert!(window.rt.state.palette.is_none() && window.rt.state.page.is_some());
    window.press(Key::Escape);
    window.settle();
    assert_eq!(window.rt.state.page, None);
    assert!(dock(&window) > 736.0);
    // Larger, until there is no larger size.
    for _ in 0..5 {
        window.command('+');
    }
    assert_eq!(window.rt.state.settings.size, 125);
    // The smallest window grew along, so that as much fits into it as before.
    let asked = window.rt.host.window_size_limits.take().expect("the window was told its smallest size");
    assert_eq!((asked.min, asked.max), ((975.0, 600.0), None));
    assert_eq!(window.rt.state.settings.smallest(), (975.0, 600.0));
    window.rt.state.save();

    let mut next = App::new();
    next.remember(dir.path()).unwrap();
    assert_eq!(next.settings, window.rt.state.settings);
    assert_eq!(next.list.grouping, Grouping::State);
}

#[test]
fn the_composer_keeps_its_height_until_more_is_written() {
    let mut window = Window::new(|app| *app = scene("conversation"));
    let box_of = |window: &Window| window.rect("box", |it| it.path.ends_with("/composer-field"));
    let [_, top, _, height] = box_of(&window);
    window.click("/line/text/input");
    for word in ["Und", " weiter"] {
        window.press(Key::Text(word.into()));
        window.settle();
    }
    assert_eq!(window.rt.state.draft().text, "Und weiter");
    assert_eq!(box_of(&window)[3], height);
    window.rt.state.draft_mut().replace_text("one\ntwo\nthree\nfour".to_owned());
    window.press(Key::Text("!".into()));
    window.settle();
    // It grows upwards. The line below it stays.
    let [_, now, _, taller] = box_of(&window);
    assert!(taller > height && now < top && (now + taller - top - height).abs() < 1.0);
}

#[test]
fn a_thread_that_is_started_or_chosen_by_key_is_written_in_at_once() {
    let mut window = Window::new(|app| *app = scene("conversation"));
    window.settle();
    let writes = |window: &mut Window, words: &str| {
        window.settle();
        window.press(Key::Text(words.into()));
        // What was written into a new thread before is kept, and it goes on from there.
        window.rt.state.draft().text.ends_with(words)
    };
    window.command('n');
    window.where_it_is();
    assert!(window.rt.state.open.is_none() && writes(&mut window, "new"), "after a new thread");
    window.command('1');
    assert!(window.rt.state.open.is_some() && writes(&mut window, "first"), "after its number");
    // A click on the button for a new one does the same.
    window.click("/tools/new");
    window.where_it_is();
    assert!(writes(&mut window, "again"), "after the button");
}

#[test]
fn questions_are_answered_one_after_the_other() {
    let mut window = Window::new(|app| *app = scene("harbor-question"));
    let at = |window: &Window| window.rt.state.question().unwrap().1;
    let alt = |window: &mut Window, text: &str| {
        window.rt.key(KeyEvent { key: Key::Text(text.into()), mods: Mods { alt: true, ..Mods::default() } });
        window.frame();
    };
    window.click("/line/text/input");
    assert!(!window.rt.state.can_send());
    // In the field a number alone is written, and with Alt it chooses, after which the next question comes.
    window.press(Key::Text("2".into()));
    assert_eq!((window.rt.state.draft().text.as_str(), at(&window)), ("2", 0));
    alt(&mut window, "2");
    assert_eq!(window.rt.state.answers(), [["Switch to fnm"]]);
    assert!(window.rt.state.draft().text.is_empty());
    window.until(|app| app.question().unwrap().1 == 1);
    // The cursor stays where the answer is written, and own words count more than a choice.
    window.press(Key::Text("Only at night".into()));
    window.press(Key::Enter);
    assert_eq!(window.rt.state.answers(), [["Switch to fnm"], ["Only at night"]]);
    // Each question keeps its answer.
    window.click("/controls/before");
    assert_eq!((window.rt.state.draft().text.as_str(), at(&window)), ("", 0));
    window.click("/controls/send");
    assert_eq!((window.rt.state.draft().text.as_str(), at(&window)), ("Only at night", 1));
    // Folded away, only the question is left.
    let has = |window: &Window, end: &str| window.rt.elements().iter().any(|it| it.path.ends_with(end));
    window.click("/foot/head");
    window.settle();
    assert!(has(&window, "/head/title") && !has(&window, "/options"));
}

#[test]
fn an_answer_takes_files_of_its_own() {
    let mut window = Window::new(|app| *app = scene("harbor-question"));
    let file = |name: &str| Path::new("/shots").join(name);
    window.rt.update(|app, _| {
        // One of the message that is written meanwhile, which stays there.
        app.attached
            .entry(app.open)
            .or_default()
            .files
            .push(crate::attach::plain(Path::new("/shots/own.txt")));
        app.attach_files(&[file("log.txt")]);
    });
    window.settle();
    assert!(window.shows("log.txt") && !window.shows("own.txt"));
    let told =
        |name: &str| format!("Attached file \"{name}\": {}", serde_json::json!(file(name).to_string_lossy()));
    // A file alone is an answer, and it goes along with own words.
    assert!(window.rt.state.can_send());
    assert_eq!(window.rt.state.answers(), [[told("log.txt")]]);
    window.click("/line/text/input");
    window.press(Key::Text("See there".into()));
    assert_eq!(window.rt.state.answers(), [[format!("See there\n\n{}", told("log.txt"))]]);
    // The next question has none, and while one is on its way it cannot be answered.
    window.press(Key::Enter);
    window.settle();
    assert!(!window.shows("log.txt") && !window.rt.state.can_send());
    window.press(Key::Text("Yes".into()));
    window.rt.update(|app, _| {
        let place = app.take_files();
        app.attached.entry(place).or_default().pending = 1;
    });
    window.settle();
    assert!(!window.rt.state.can_send());
    // Only what belongs to messages is kept for later, and what belongs to the question goes with it.
    window.rt.update(|app, _| {
        assert_eq!(app.kept().attached_to.len(), 1);
        let name = app.takes_files();
        app.taken(name, Ok(crate::attach::plain(&file("more.txt"))));
        app.state.requests.clear();
        app.keep_asks();
        assert_eq!(app.attached.len(), 1);
    });
    window.settle();
    assert!(window.shows("own.txt"));
}

#[test]
fn a_project_has_a_page_with_its_actions() {
    let mut window = Window::new(|app| *app = scene("conversation"));
    let app = &window.rt.state;
    let (own, other) = {
        let own = app.thread().unwrap().project.unwrap();
        (own, app.state.projects.keys().copied().find(|it| *it != own).unwrap())
    };
    // The way in the header leads to a new thread in the project of this one.
    window.click("/header/place");
    window.settle();
    assert!(window.rt.state.open.is_none() && window.rt.state.project() == Some(own));
    assert!(window.shows(&window.rt.state.state.projects[&own].name.clone()));
    let action = |window: &Window| {
        window.rt.elements().iter().any(|it| !it.exiting && it.path.contains("/actions-list/action-0"))
    };
    assert!(!action(&window));
    window.rt.update(|app, _| app.list_on_page(Listed::Actions));
    window.settle();
    assert!(action(&window));

    // A click on the heading of another project only folds it, its button starts a thread there.
    window.click(&format!("/{other}/heading"));
    assert!(window.rt.state.list.closed.contains(&other));
    window.click(&format!("/{other}/heading"));
    assert!(!window.rt.state.list.closed.contains(&other));
    window.click(&format!("/{other}/heading/over/new"));
    window.settle();
    assert!(window.rt.state.open.is_none() && window.rt.state.project() == Some(other));
    assert!(window.rt.state.listed.is_none());
}

#[test]
fn the_composer_stays_in_place_when_the_repository_is_known() {
    let top = |prepare: fn(&mut App)| {
        let window = Window::new(|app| {
            *app = scene("new");
            prepare(app);
        });
        window.rect("box", |it| it.path.ends_with("/composer-field"))[1]
    };
    let known = top(|_| {});
    assert_eq!(top(|app| app.repositories.clear()), known);
    assert_eq!(top(|app| app.repositories.values_mut().for_each(|it| *it = None)), known);
}

#[test]
fn viewed_files_stay_so_while_another_thread_is_open() {
    let mut window = Window::new(|app| *app = scene("changes"));
    window.settle();
    window.click_secondary("/file-title");
    window.click("/viewed");
    window.settle();
    let app = &mut window.rt.state;
    let viewed = app.review.viewed().to_vec();
    assert_eq!(viewed.len(), 1);
    let own = app.open.unwrap();
    let other = app.state.threads.keys().copied().find(|it| *it != own).unwrap();
    app.open(other);
    assert!(app.review.viewed().is_empty());
    app.open(own);
    assert_eq!(app.review.viewed(), viewed);
}

#[test]
fn older_turns_open_to_show_what_was_done() {
    for (language, sentence) in [
        (Language::German, "1 Datei geändert und 2 Befehle ausgeführt"),
        (Language::English, "Changed 1 file and ran 2 commands"),
    ] {
        let mut window = Window::new(|app| {
            *app = scene("older");
            app.settings.language = language;
        });
        let turn = window.rt.state.chat.items()[0].turn;
        assert!(window.shows("Fixed.") && !window.shows("cargo clippy"));
        window.click(&format!("/worked-{turn}/#0/line"));
        window.settle();
        // First what was done in a sentence, then each step, then all of it.
        assert!(window.shows(sentence) && !window.shows("cargo clippy"));
        window.click_text(sentence);
        window.settle();
        assert!(window.shows("cargo clippy") && !window.shows("error: unused import"));
        window.click_text("cargo clippy");
        window.settle();
        assert!(window.shows("error: unused import"));
    }

    // What is looked for may be among it.
    let mut window = Window::new(|app| *app = scene("older"));
    let app = &mut window.rt.state;
    let first = app.chat.items().iter().find(|it| matches!(it.kind, ItemKind::Text { .. })).unwrap().id;
    let thread = app.open.unwrap();
    app.chat.seek(thread, first);
    window.command('b');
    window.settle();
    assert!(window.shows("The writer buffers"));
}

#[test]
fn threads_have_a_second_line_and_open_with_their_number() {
    let mut window = Window::sized((1280.0, 1500.0), |app| *app = scene("permission"));
    let listed: Vec<_> =
        overview::listed(&window.rt.state).iter().filter(|it| !it.pinned).map(|it| it.id).collect();
    let height =
        |window: &Window, id: ThreadId| window.rect("thread", |it| it.path.ends_with(&format!("/{id}")))[3];
    let has = |window: &Window, path: String| {
        window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(&path))
    };
    assert_eq!(height(&window, listed[0]), size::THREAD);
    assert!(window.shows(&window.rt.state.here));
    window.rt.update(|app, _| app.list.layout = Layout::after(Below::Branch));
    window.settle();
    assert!(window.shows("ui/sidebar"));
    window.rt.update(|app, _| app.settings.two_lines = false);
    window.settle();
    assert_eq!(height(&window, listed[0]), size::THREAD_LOW);
    assert!(!window.shows("ui/sidebar"));
    let asking = window.rt.state.open.unwrap();
    assert!(has(&window, format!("/{asking}/top/end/state/glyph")));
    let unread = titled(&window.rt.state, "Sidebar").id;
    assert!(has(&window, format!("/{unread}/top/end/state/glyph")));

    let hold = |window: &mut Window, mods| {
        window.rt.physical_input(PhysicalInput::Modifiers(mods));
        window.frame();
    };
    hold(&mut window, Mods { cmd: true, ..Mods::default() });
    // The pinned ones stand above, and are counted first.
    let all: Vec<_> = overview::listed(&window.rt.state).iter().map(|it| it.id).collect();
    for id in all.iter().take(9) {
        assert!(has(&window, format!("/{id}/top/end/number")));
    }
    window.command('2');
    assert_eq!(window.rt.state.open, Some(all[1]));
    hold(&mut window, Mods::NONE);
    assert!(!has(&window, format!("/{}/top/end/number", listed[0])));

    window.command(',');
    window.settle();
    window.click("/group-General/General");
    window.settle();
    window.click("/two-lines/choice");
    window.settle();
    assert!(window.rt.state.settings.two_lines);
    window.press(Key::Escape);
    window.settle();
    window.press(Key::Escape);
    window.settle();
    assert_eq!(height(&window, listed[0]), size::THREAD);
}

#[test]
fn a_thread_under_the_pointer_shows_its_card() {
    let mut window = Window::new(|app| *app = scene("permission"));
    window.settle();
    let id = titled(&window.rt.state, "Sidebar").id;
    let card = |window: &Window| {
        window.rt.elements().iter().any(|it| !it.exiting && it.path.contains("thread-card"))
    };
    assert!(!card(&window));
    let [x, y, width, height] = window.rect("thread", |it| it.path.ends_with(&format!("/{id}")));
    window.rt.pointer_move(x + width / 2.0, y + height / 2.0);
    window.until(|app| app.list.pointed == Some(id));
    window.frame();
    assert!(card(&window));
    // A menu has the place for itself.
    let at = rune::PointerPress { x, y };
    window.rt.update(|app, _| app.list.menu = Some((id, at)));
    window.frame();
    assert!(!card(&window));
}

#[test]
fn shortcuts_are_changed_and_kept_in_a_file_of_their_own() {
    let dir = tempfile::tempdir().unwrap();
    let mut window = Window::new(|app| {
        *app = scene("shortcuts");
        app.remember(dir.path()).unwrap();
        app.page = Some(Page::Shortcuts);
    });
    let of = |window: &Window, it| window.rt.state.shortcuts.said(it, &crucible_kit::ENGLISH);

    let has = |window: &Window, path: &str| {
        window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(path))
    };

    // New keys only count once they are saved, and what else they mean is said.
    window.click("/keys/keys-NewThread");
    assert!(window.rt.state.binding.is_waiting());
    window.command('b');
    assert!(window.rt.state.sidebar && !window.rt.state.binding.is_waiting());
    assert!(has(&window, "/NewThread/keys/conflict"));
    assert!(of(&window, Shortcut::NewThread).is_some_and(|it| it.ends_with('N')));
    window.settle();
    window.click("/NewThread/keys/save");
    window.settle();
    assert!(of(&window, Shortcut::NewThread).is_some_and(|it| it.ends_with('B')));
    assert!(!has(&window, "/NewThread/keys/save"));

    // Escape leaves everything as it is, also the page.
    window.click("/keys/keys-Files");
    window.press(Key::Escape);
    assert!(window.rt.state.page.is_some() && !window.rt.state.binding.is_waiting());

    // Without keys it is still listed, and gets them back.
    window.click("/Files/keys/more");
    window.settle();
    window.click("/unassign");
    window.settle();
    assert_eq!(of(&window, Shortcut::Files), None);
    window.click("/keys/keys-Files");
    window.command('y');
    window.settle();
    window.click("/Files/keys/save");
    assert!(of(&window, Shortcut::Files).is_some_and(|it| it.ends_with('Y')));
    window.click("/Files/keys/more");
    window.settle();
    window.click("/reset");
    assert!(of(&window, Shortcut::Files).is_some_and(|it| it.ends_with('E')));
    window.rt.state.save();

    let mut next = Window::new(|app| {
        *app = scene("shortcuts");
        app.remember(dir.path()).unwrap();
        app.page = None;
    });
    assert_eq!(next.rt.state.shortcuts, window.rt.state.shortcuts);
    let thread = titled(&next.rt.state, "Contact form").id;
    next.rt.state.open(thread);
    next.settle();
    // The one that was set last counts.
    next.command('b');
    next.where_it_is();
    assert_eq!(next.rt.state.open, None);
    assert!(next.rt.state.sidebar);

    // Whoever writes the file by hand only has to come back to the window.
    let file = dir.path().join("keybindings.json");
    assert!(std::fs::read_to_string(&file).unwrap().contains("chat.new"));
    std::fs::write(&file, r#"[{ "key": "f7", "command": "sidebar.toggle" }]"#).unwrap();
    // Some systems only know the second.
    let later = std::time::SystemTime::now() + Duration::from_secs(2);
    std::fs::File::options().write(true).open(&file).unwrap().set_modified(later).unwrap();
    next.rt.state.focus(false);
    next.rt.state.focus(true);
    next.press(Key::Function(7));
    assert!(!next.rt.state.sidebar);
    next.command('b');
    assert!(!next.rt.state.sidebar);
}

#[test]
fn the_condition_of_a_shortcut_is_put_together() {
    let mut window = Window::new(|app| {
        *app = scene("shortcuts");
        app.page = Some(Page::Shortcuts);
    });
    let when = |window: &Window| {
        let all = window.rt.state.shortcuts.all();
        let mut all = all.filter(|it| it.of == Shortcut::Sidebar);
        all.next().unwrap().when.as_ref().map(ToString::to_string)
    };
    assert_eq!(when(&window), None);
    window.click("/keys-when-Sidebar-trigger");
    window.settle();
    window.click("/parts/condition");
    window.settle();
    window.click("/parts/not");
    window.click("/head/group");
    window.settle();
    window.click("/part-1/part/head/remove");
    window.settle();
    window.press(Key::Escape);
    window.settle();
    // Escape only closed the condition.
    assert!(window.rt.state.page.is_some());
    assert_eq!(when(&window), None);
    window.click("/Sidebar/keys/save");
    assert_eq!(when(&window).as_deref(), Some("!terminalFocus"));
}

#[test]
fn a_thread_shows_who_gave_it_its_task_and_the_tasks_it_gave() {
    let texts = texts();
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("info-tasks"));
    let open = window.rt.state.open.unwrap();
    let parent = window.rt.state.tasks[&open];
    let title = window.rt.state.state.threads[&parent].title.clone();
    assert!(window.shows(&title));
    // Those that are done are folded away.
    let given =
        |window: &Window| window.rt.elements().iter().filter(|it| it.path.contains("/lineage/task-")).count();
    let working = given(&window);
    window.click("/lineage/previous");
    window.settle();
    assert!(given(&window) >= 2.max(working), "{}", given(&window));
    window.rt.update(|app, _| app.settings.details.set(Detail::Team, true));
    window.settle();
    // It may ask an advisor, until that is switched off.
    assert!(window.rt.state.advised.as_ref().unwrap().contains(&open));
    window.click("/team/advisor/switch");
    window.settle();
    assert!(!window.rt.state.advised.as_ref().unwrap().contains(&open));
    // It works as a team with a template, and alone again.
    assert_eq!(window.rt.state.teams.get(&open), None);
    assert!(window.shows(texts.team_alone));
    window.click("/team/team-trigger");
    window.settle();
    window.click("/thorough");
    window.settle();
    assert_eq!(window.rt.state.teams.get(&open), Some(&crucible_proto::Team::Thorough));
    assert!(window.shows(texts.team_thorough));
    window.click("/team/team-trigger");
    window.settle();
    window.click("/alone");
    window.settle();
    assert_eq!(window.rt.state.teams.get(&open), None);
    // A template of the user's own stands in the menu and leads as its base does.
    let own = crucible_proto::TeamTemplate {
        name: "Nachts".into(),
        project: None,
        base: crucible_proto::Team::Frugal,
        workers: [crucible_proto::ModelClass::Local; 4],
        advisor_elsewhere: false,
    };
    window.rt.update(|app, _| app.hear(crate::link::News::Templates(Ok(vec![own]))));
    window.click("/team/team-trigger");
    window.settle();
    window.click("/own-Nachts");
    window.settle();
    assert_eq!(window.rt.state.teams.get(&open), Some(&crucible_proto::Team::Frugal));
    assert_eq!(window.rt.state.templated.get(&open).map(String::as_str), Some("Nachts"));
    assert!(window.shows("Nachts"));
    window.click("/team/team-trigger");
    window.settle();
    window.click("/alone");
    window.settle();
    assert_eq!(window.rt.state.templated.get(&open), None);
    window.click("/lineage/from");
    window.settle();
    assert_eq!(window.rt.state.open, Some(parent));
}

#[test]
fn the_warnings_and_errors_of_a_page_open_below_it() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("browser-console"));
    window.settle();
    assert!(window.shows("TypeError: Cannot read properties of undefined (reading 'name')"));
    window.click("/close-console");
    window.settle();
    assert!(!window.shows("TypeError: Cannot read properties of undefined (reading 'name')"));
    // The bar tells how many there are, and opens them again.
    window.click("/browser-bar/console");
    window.settle();
    assert!(window.rt.state.browser.console && window.shows("Failed to load resource"));
    // A new page has said nothing yet: the button goes.
    let live = window.rt.state.browser.live.clone();
    assert!(crate::browser::take(
        crucible_client::ScreenBytes::Bytes(BrowserSeen::Loaded.encode()),
        &live,
        |_, _, _| {}
    ));
    // As the waker of the pictures does.
    window.rt.update(|app, _| app.browser_seen());
    window.settle();
    assert!(!window.rt.elements().iter().any(|it| it.path.ends_with("/browser-bar/console")));
    assert!(window.shows(texts().browser_console_empty));
}

#[test]
fn a_thread_another_agent_started_has_a_browser_of_its_own() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("info-tasks"));
    window.settle();
    // The open thread gave its task to others; one of those that got theirs from it is shown.
    let child =
        *window.rt.state.tasks.iter().find(|(_, parent)| Some(**parent) == window.rt.state.open).unwrap().0;
    window.rt.update(move |app, tx| {
        app.open = Some(child);
        app.machine.groups_off = Some(vec!["browser-logins".into()]);
        app.show_tab(Tab::Browser, tx);
    });
    window.settle();
    assert_eq!(window.rt.state.browser.place.as_ref().map(|(_, (_, thread, _))| *thread), Some(Some(child)));
    assert!(window.shows(texts().browser_own_profile));
    // Once the user shares the logins, it uses the project's.
    window.rt.update(|app, tx| {
        app.machine.groups_off = Some(Vec::new());
        app.show_tab(Tab::Browser, tx);
        app.open_browser();
    });
    window.settle();
    assert_eq!(window.rt.state.browser.place.as_ref().map(|(_, (_, thread, _))| *thread), Some(None));
    assert!(!window.shows(texts().browser_own_profile));
}

#[test]
fn a_computer_without_a_browser_offers_to_download_one() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("browser"));
    window.settle();
    let missing =
        Failure::new(FailureKind::NotFound, "no Chromium, Chrome or Edge is installed on this computer");
    window.rt.update(move |app, _| app.browsed(None, Err(missing)));
    window.settle();
    assert!(window.shows(texts().browser_missing));
    window.click("/install");
    window.settle();
    assert!(window.rt.state.browser.installing && window.shows(texts().browser_installing));
    // Any other failure says only what failed.
    let other = Failure::new(FailureKind::Internal, "the browser did not start");
    window.rt.update(move |app, _| app.browsed(None, Err(other)));
    window.settle();
    assert!(window.shows("the browser did not start") && !window.shows(texts().browser_missing));
}

#[test]
fn a_port_opens_in_the_browser_beside_the_chat() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("info"));
    window.settle();
    window.click("/port-5173");
    window.settle();
    // Not the browser of the system: there `localhost` would be this computer, not the thread's.
    assert!(window.rt.state.panel.open && window.rt.state.panel.shown == Tab::Browser);
}

#[test]
fn what_is_known_about_a_thread_stands_beside_the_chat_or_in_a_menu() {
    let open = |size| {
        Window::sized(size, |app| {
            *app = scene("info");
            app.settings.details.set(Detail::Tasks, true);
            app.settings.details.set(Detail::Context, true);
        })
    };
    let mut wide = open((1440.0, 900.0));
    let column = wide.rect("the column", |it| it.path.ends_with("/info-side/info"));
    assert_eq!(column[2], 280.0);
    assert!(wide.shows("fix/logger-flush") && wide.shows("2/4") && wide.shows("src/log/tests.rs"));
    assert!(wide.names(&texts().grouped(200_000)));
    assert!(wide.shows("cargo watch -x test") && wide.shows("npm run dev"));
    // A server says where it listens. The other one was not started as a task.
    assert!(wide.shows(":5173") && wide.shows("postgres") && wide.shows(":5432") && !wide.shows("node"));
    let [bar, used] =
        ["/context/bar", "/context/bar/full"].map(|path| wide.rect(path, |it| it.path.ends_with(path)));
    assert!((used[2] / bar[2] - 0.617).abs() < 0.01, "{used:?} of {bar:?}");
    // The changes take its place, and it moves into the menu.
    wide.click("/block-branch/shown/changes");
    wide.settle();
    let lists =
        |window: &Window| window.rt.elements().iter().any(|it| it.path.contains("/sections/block-tasks"));
    assert!(wide.rt.state.panel.open && !lists(&wide));

    let mut narrow = open((1180.0, 820.0));
    assert!(!lists(&narrow));
    narrow.click("/info-menu-trigger");
    narrow.settle();
    assert!(narrow.rt.state.info && lists(&narrow));
    narrow.press(Key::Escape);
    assert!(!narrow.rt.state.info);
}

/// Two daemons, as if the second one was on another computer.
#[test]
fn a_project_on_another_computer_works_in_the_same_window() {
    with_daemon(|here| {
        with_daemon(|there| {
            let (folder, texts) = (tempfile::tempdir().unwrap(), texts());
            std::fs::create_dir(folder.path().join("api")).unwrap();
            let mut window = Window::connected(here);
            let route = Route::from(there);
            window.rt.update(|app, _| app.join_by("server", route.clone()));
            window.until(|app| app.others.all.iter().all(|it| !it.accounts.is_empty()));

            // Its folders are looked through in the palette, because the system's dialog only knows this computer.
            window.rt.update(|app, tx| app.add_project_from(tx));
            window.settle();
            window.click_named("server");
            window.settle();
            let sign = std::path::MAIN_SEPARATOR;
            window.command('a');
            window.press(Key::Text(format!("{}{sign}", folder.path().display())));
            window.until(|app| app.palette.as_ref().is_some_and(|it| !it.is_reading()));
            window.settle();
            window.click_named("api");
            window.until(|app| app.palette.as_ref().is_some_and(|it| !it.is_reading()));
            window.settle();
            window.press(Key::Enter);
            assert!(window.rt.state.palette.is_none());
            window.until(|app| app.untrusted().is_some());
            window.click("/trust-yes");
            window.until(|app| app.project().is_some() && app.untrusted().is_none());
            window.send("say done");
            window.until(|app| app.thread().is_some_and(|it| !it.title.is_empty()) && !app.chat.working());
            let app = &window.rt.state;
            let thread = app.open.unwrap();
            assert_eq!(app.machine_of(Thing::Thread(thread)), Some("server"));
            assert!(window.shows("server"));
            assert!(app.state.projects.values().all(|it| it.name == "api"));
            assert_eq!(app.problem, None);

            // Whether it may ask an advisor is decided there, and how much is done by itself on both.
            window.until(|app| app.advised.is_some());
            window.settle();
            window.rt.update(|app, _| app.advise(thread, false));
            let mut far = Window::connected(there);
            far.rt.update(|app, _| app.open(thread));
            far.until(|app| app.advised.as_ref().is_some_and(|it| !it.contains(&thread)));
            let saver = ChoresWay::Saver.chores();
            window.rt.update(|app, _| app.page = Some(Page::Threads));
            window.settle();
            window.choose("chores", 2);
            window.until(|app| {
                app.state.terms.chores == saver && app.others.all[0].terms.unwrap().chores == saver
            });
            window.rt.update(|app, _| app.page = None);
            window.settle();

            // A terminal opens there, and files are read there.
            window.command('j');
            window.until(|app| app.shown_terminal().is_some());
            let terminal = window.rt.state.shown_terminal().unwrap().id;
            assert_eq!(window.rt.state.machine_of(Thing::Terminal(terminal)), Some("server"));

            // The daemon of this computer knows nothing of it. What it says leaves the rest as it is.
            let alone = Window::connected(here);
            assert!(alone.rt.state.state.threads.is_empty() && alone.rt.state.state.projects.is_empty());
            window.rt.update(|app, _| app.take_over(None, Overview::default()));
            assert!(window.rt.state.state.threads.contains_key(&thread));

            // Without the computer its things are gone from the window, and only from there.
            window.rt.update(|app, _| app.page = Some(Page::Environments));
            window.settle();
            window.click("/node-server");
            window.settle();
            window.click("/ends/more/environment-menu-server-trigger");
            window.settle();
            window.click("/remove");
            window.settle();
            assert!(window.shows(texts.remove_machine_why));
            window.click("/buttons/act");
            window.until(|app| app.others.all.is_empty());
            let app = &window.rt.state;
            assert!(
                app.state.threads.is_empty() && app.state.projects.is_empty() && app.terminals.is_empty()
            );
            assert!(app.open.is_none());
            let kept = Window::connected(there);
            assert!(kept.rt.state.state.threads.contains_key(&thread));
        });
    });
}

#[test]
fn the_user_signs_in_to_an_agent_on_another_computer() {
    with_daemon(|here| {
        with_daemon(|there| {
            let mut window = Window::connected(here);
            window.rt.update(|app, _| app.join_by("server", Route::from(there)));
            window.until(|app| app.others.all.iter().all(|it| !it.accounts.is_empty()));
            let (provider, account) = ("scripted".to_owned(), "far".to_owned());
            let add = Call::AddAccount { provider, name: "Far".into(), account, setup: None, acp: None };
            window.rt.update(|app, _| app.link.as_ref().unwrap().accounts_at(Some("server"), add));
            window.until(|app| app.others.all[0].accounts.iter().any(|it| it.id == "far"));
            window.rt.update(|app, tx| app.start_signing_at(Some("server".into()), "far", tx));
            window.until(|app| {
                let pane = app.agents.signing.as_ref().and_then(|it| it.pane.as_ref());
                pane.is_some_and(|it| it.1.text().contains("signed in to far"))
            });
            window.settle();
            assert!(window.shows(&format!("{}: Far · server", texts().sign_in)));
            assert!(window.shows(texts().sign_in_detail_afar));
            let app = &window.rt.state;
            let terminal = app.agents.signing.as_ref().unwrap().terminal;
            assert_eq!(app.machine_of(Thing::Terminal(terminal)), Some("server"));
            assert!(app.accounts.iter().all(|it| it.id != "far"), "this computer has nothing to do with it");
            window.rt.update(|app, _| app.end_signing());
            window.until(|app| app.agents.signing.is_none() && app.terminals.is_empty());
            assert!(!window.rt.state.agents.checking && window.rt.state.problem.is_none());
        });
    });
}

#[test]
fn a_provider_shows_its_mcp_servers_and_skills() {
    let texts = texts();
    let mut window = Window::sized((1700.0, 1600.0), |app| *app = scene("agents"));
    window.settle();
    assert!(window.shows("docs") && window.shows("spawn npx ENOENT") && window.shows(texts.server_sign_in));
    assert!(window.shows(&(texts.tools_count)(2)) && window.shows("/release-notes"));
    // Another agent has said nothing yet.
    let other = window.rt.state.accounts[1].id.clone();
    window.rt.update(|app, _| app.agents.listed = Some(other));
    window.settle();
    assert!(!window.shows("docs") && window.shows(texts.none_reported));
}

#[test]
fn what_only_this_computer_can_do_is_not_offered_elsewhere() {
    let there = |it: &Window| it.rt.elements().iter().any(|it| it.path.ends_with("/where/open"));
    let mut window = Window::new(|app| {
        *app = scene("elsewhere");
        app.open = app.state.threads.values().find(|it| it.workdir.starts_with("/srv")).map(|it| it.id);
        app.info = true;
    });
    window.settle();
    assert!(window.rt.state.elsewhere().is_some() && !there(&window));
    window.rt.update(|app, _| {
        app.open = app.state.threads.keys().copied().find(|it| app.machine_of(Thing::Thread(*it)).is_none())
    });
    window.settle();
    assert!(window.rt.state.elsewhere().is_none() && there(&window));
}

#[test]
fn how_many_subagents_work_at_once_is_chosen_for_the_computer() {
    let mut window = Window::sized((1100.0, 1700.0), |app| {
        *app = scene("environments");
        app.page = Some(Page::Threads);
    });
    window.settle();
    window.click("/at-once/choice-trigger");
    window.settle();
    window.click("/choice-option-3");
    window.settle();
    assert_eq!(window.rt.state.machine.known.as_ref().unwrap().tasks_at_once, 3);
}

#[test]
fn the_shell_of_the_terminals_is_chosen() {
    let mut window = Window::new(|app| {
        *app = scene("environments");
        app.page = Some(Page::General);
    });
    window.settle();
    assert_eq!(window.rt.state.own_shell().as_deref(), Some("pwsh"));
    window.click("/shell/choice-trigger");
    window.settle();
    // Shells only: an agent has a terminal of its own.
    let offered =
        |id: &str| window.rt.elements().iter().any(|it| it.path.ends_with(&format!("/choice-option-{id}")));
    assert!(offered("system") && offered("pwsh") && offered("cmd") && !offered("claude"));
    window.click("/choice-option-system");
    window.settle();
    assert_eq!(window.rt.state.shell, None);
    window.click("/shell/choice-trigger");
    window.settle();
    window.click("/choice-option-cmd");
    assert_eq!(window.rt.state.own_shell().as_deref(), Some("cmd"));
    // One that is gone is not asked for, and the shell of the system starts.
    window.rt.state.programs.retain(|it| it.id != "cmd");
    assert_eq!(window.rt.state.own_shell(), None);
}

#[test]
fn without_changes_beside_the_chat_is_searched() {
    let mut window = Window::new(|app| {
        *app = scene("changes");
        app.review.show(Some(Changes::default()));
    });
    window.settle();
    assert!(window.shows(texts().diff_nothing));
    window.command('f');
    window.settle();
    window.press(Key::Text("flush".into()));
    window.settle();
    // What is typed is looked for in the conversation, and not lost in a field that is not shown.
    assert!(window.rt.elements().iter().any(|it| !it.exiting && it.text.as_deref() == Some("flush")));
    assert!(!window.rt.state.review.can_find());
    // With changes, they are searched.
    let mut window = Window::new(|app| *app = scene("changes"));
    window.settle();
    assert!(window.rt.state.review.can_find() && window.rt.state.looks_beside());
}

#[test]
fn files_and_images_go_along_with_a_message() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let image = ClipboardImage::from_rgba(40, 20, &[255, 0, 0, 255].repeat(800)).unwrap();
        let (dot, fake, notes) =
            (folder.path().join("dot.png"), folder.path().join("b.PNG"), folder.path().join("n.md"));
        std::fs::write(&dot, image.png()).unwrap();
        std::fs::write(&fake, "no image").unwrap();

        let [x, y, width, _] = window.rect("the header", |it| it.path.ends_with("/chat/header"));
        let over = Some((x + width / 2.0, y + 100.0));
        window.settle();
        window.rt.drag_files(vec![dot.clone()], over);
        window.until(|app| app.dropping);
        window.rt.drop_files(vec![dot, fake, notes], over);
        window.until(|app| app.attached().len() == 3 && !app.attaching());
        // What is written slides down to make room for them, and lies over them until then.
        window.settle();
        assert!(!window.rt.state.dropping);
        let image = |it: &App| it.attached().iter().filter(|it| it.image).count();
        assert_eq!(image(&window.rt.state), 1);
        assert!(window.shows("n.md") && window.shows("b.PNG"));

        // Looked at in full size it has the shape of the image.
        let shown = window.rt.state.attached().iter().position(|it| it.image).unwrap();
        window.click(&format!("/chips/row/{shown}/shown"));
        window.wait("the image's shape", |window| {
            let image = window.rt.elements().into_iter().find(|it| it.path.ends_with("/image"));
            // Its place decides how its sides are rounded.
            image.is_some_and(|it| (it.rect[2] - 40.0).abs() <= 1.0 && (it.rect[3] - 20.0).abs() <= 1.0)
        });
        window.press(Key::Escape);
        assert!(window.rt.state.enlarged.is_none());
        window.settle();

        // They are there again after a restart.
        let kept = tempfile::tempdir().unwrap();
        window.rt.state.remember(kept.path()).unwrap();
        window.rt.state.save();
        let mut next = App::new();
        next.remember(kept.path()).unwrap();
        assert_eq!(next.attached(), window.rt.state.attached());

        let fake = window.rt.state.attached().iter().position(|it| it.name == "b.PNG").unwrap();
        window.click(&format!("/chips/row/{fake}/end/solid/remove"));
        assert_eq!(window.rt.state.attached().len(), 2);
        window.click("/send");
        assert!(window.rt.state.attached().is_empty());
        for said in ["image/png", "Attached files:", "n.md"] {
            window.until_shown(said);
        }
    });
}

#[test]
fn an_image_is_pasted_but_text_stays_text() {
    let clipboard = rune::clipboard::memory();
    let mut window = Window::new(|app| demo::SCENES.iter().find(|it| it.0 == "conversation").unwrap().1(app));
    window.rt.use_clipboard(&clipboard);
    window.click("/line/text/input");
    let paste = |window: &mut Window, content| {
        clipboard.set_content(content);
        window.rt.update(|_, tx| tx.request_paste());
        window.frame();
        window.frame();
    };
    let files = || vec![PathBuf::from("/work/plan.pdf")];
    paste(&mut window, ClipboardContent::new("").with_files(files()));
    assert_eq!(window.rt.state.attached(), [plain(&files()[0])]);
    assert!(window.rt.state.can_send());
    paste(&mut window, ClipboardContent::new("words"));
    assert_eq!((window.rt.state.draft().text.as_str(), window.rt.state.attached().len()), ("words", 1));
}

#[test]
fn the_last_answer_can_be_copied() {
    let clipboard = rune::clipboard::memory();
    let mut window = Window::new(|app| *app = scene("conversation"));
    window.rt.use_clipboard(&clipboard);
    window.settle();
    let said = window.rt.state.chat.items();
    let asked = said.iter().find(|it| matches!(it.kind, ItemKind::User { .. })).unwrap().id;
    let answered = said.iter().rfind(|it| matches!(it.kind, ItemKind::Text { .. })).unwrap().id;
    window.click(&format!("/{asked}/#0/about/tools/copy"));
    assert!(clipboard.text().unwrap().starts_with("The logger loses"));
    window.click(&format!("/{answered}/#0/about/tools/copy"));
    assert!(clipboard.text().unwrap().starts_with("Fixed. The logger"));
}

#[test]
fn nothing_lies_under_the_buttons_of_a_window_on_windows() {
    let scenes = ["windows", "windows-changes", "windows-settings", "windows-new"];
    for (scene, width) in scenes.into_iter().flat_map(|it| [(it, 1280.0), (it, crate::settings::SMALLEST.0)])
    {
        let mut window = Window::sized((width, 820.0), |app| *app = self::scene(scene));
        window.settle();
        let elements = window.rt.elements();
        let covered: Vec<_> = elements
            .iter()
            .filter(|it| !it.exiting && !it.path.contains("/caption"))
            // Without room for both, the changes cover the chat.
            .filter(|it| width > 980.0 || !it.path.contains("/chat/"))
            .filter(|it| it.focusable || it.text.is_some())
            .filter(|it| {
                // What is scrolled out of sight lies under nothing.
                let [x, y, wide, _] = it.visible;
                wide > 0.5 && x + wide > width - demo::BUTTONS && y < size::BAR_WINDOWS / 2.0
            })
            .map(|it| (&it.path, it.rect))
            .collect();
        assert!(covered.is_empty(), "{scene} at {width}: {covered:?}");
    }
}

#[test]
fn a_waiting_message_gives_its_attachments_back() {
    let mut app = scene("attached");
    let waiting = app.thread().unwrap().queue.last().unwrap().clone();
    app.attached.clear();
    let mut window = Window::new(|it| *it = app);
    window.rt.update(|app, tx| app.edit_queued(waiting.turn, tx));
    let app = &window.rt.state;
    assert_eq!(app.attached(), waiting.attachments);
    assert_eq!(app.written_text(), waiting.text);
}

#[test]
fn files_are_read_changed_and_saved_beside_the_chat() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("src/one.rs");
        std::fs::create_dir(folder.path().join("src")).unwrap();
        std::fs::write(&file, "fn one() {}\n").unwrap();
        std::fs::write(folder.path().join("two.bin"), [0, 1, 2]).unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("say done");
        window.until(|app| app.thread().is_some());
        window.command('e');
        window.until_shown("two.bin");
        assert!(!window.shows("one.rs"), "folders start closed");

        // A search opens the folder.
        window.click("/find-a-file");
        window.press(Key::Text("one".into()));
        window.until_shown("one.rs");
        assert!(!window.shows("two.bin"));
        let [x, y, ..] =
            window.rect("the file", |it| it.text.as_deref().is_some_and(|it| it.contains("one.rs")));
        window.press_at(x + 4.0, y + 4.0);
        window.until_shown("fn one() {}");

        // What is typed is only in the window until it is saved.
        let [x, y, ..] =
            window.rect("the code", |it| it.text.as_deref().is_some_and(|it| it.contains("fn one")));
        window.press_at(x + 1.0, y + 4.0);
        window.press(Key::Text("pub ".into()));
        assert_eq!(window.rt.state.files.edits()["src/one.rs"].text, "pub fn one() {}\n");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "fn one() {}\n");
        // That happens by itself once the keyboard rests.
        window.until(|app| app.files.edits().is_empty());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "pub fn one() {}\n");

        // Nothing that another program wrote is lost.
        window.press(Key::Text("/* mine */ ".into()));
        std::fs::write(&file, "theirs\n").unwrap();
        window.command('s');
        window.wait("choice", |it| it.rt.elements().iter().any(|it| it.path.ends_with("/newer/mine")));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "theirs\n");
        assert_eq!(window.rt.state.problem, None);
        window.click("/newer/mine");
        window.until(|app| app.files.edits().is_empty());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "pub /* mine */ fn one() {}\n");

        // Who goes on to another thread loses nothing either.
        window.press(Key::Text("half ".into()));
        let thread = window.rt.state.open.unwrap();
        window.new_thread();
        assert!(window.rt.state.files.edits().is_empty());
        window.wait("the file", |_| std::fs::read_to_string(&file).unwrap().contains("half "));
        window.rt.state.open(thread);
        // The file is written a moment before the window hears of it.
        window.until(|app| app.files.edits().is_empty());

        // Nor does who types on while the file is being written.
        let look = |window: &mut Window| {
            window.rt.update(|app, tx| app.open_file("src/one.rs", None, tx));
            window.until(|app| app.files.opened_text().is_some_and(|it| it.contains("half ")));
            window.settle();
        };
        look(&mut window);
        let [x, y, ..] =
            window.rect("the code", |it| it.text.as_deref().is_some_and(|it| it.contains("fn one")));
        window.press_at(x + 1.0, y + 4.0);
        window.press(Key::Text("sent ".into()));
        window.command('s');
        window.press(Key::Text("later ".into()));
        window.new_thread();
        window.until(|app| app.edits.get(&thread).is_none_or(|it| it.values().all(|it| it.saving.is_none())));
        window.rt.state.open(thread);
        look(&mut window);
        assert!(window.rt.state.files.opened_text().unwrap().contains("sent later "));
        assert_eq!(window.rt.state.problem, None);
    });
}

#[test]
fn the_way_to_a_file_leads_to_its_folders_and_what_is_in_them() {
    let mut window = Window::new(|app| *app = scene("harbor-file"));
    window.settle();
    let opened = |window: &Window| window.rt.state.files.opened().map(str::to_owned);
    // The menu of a folder opens a file in it, and goes into a folder without closing.
    window.click("/at-0/folder-0-trigger/more");
    window.settle();
    window.click("/in-docs");
    window.settle();
    window.click("/in-docs:sync.md");
    window.settle();
    assert_eq!(opened(&window).as_deref(), Some("docs/sync.md"));

    // A folder on the way takes the whole panel, and the way further in stays.
    window.click("/at-1/crumb");
    window.settle();
    assert_eq!(opened(&window), None);
    window.click("/at-2/crumb");
    window.settle();
    assert_eq!(opened(&window).as_deref(), Some("docs/sync.md"));

    // The tree beside a file can go.
    let tree = |window: &Window| window.rt.elements().iter().any(|it| it.path.ends_with("/find-bar"));
    assert!(tree(&window));
    window.click("/file-bar/explorer");
    window.settle();
    assert!(!tree(&window));
}

#[test]
fn the_keyboard_gets_out_of_the_text_of_a_file() {
    let mut window = Window::new(|app| *app = scene("file"));
    window.settle();
    let focused =
        |window: &Window| window.rt.elements().iter().find(|it| it.focused).map(|it| it.path.clone());
    let press = |window: &mut Window, key: Key, shift: bool| {
        window.rt.key(KeyEvent { key, mods: Mods { shift, ..Mods::default() } });
        window.frame();
        focused(window).unwrap_or_default()
    };
    let in_text = |path: &str| path.ends_with("/code-pane/input");
    let changed = |window: &Window| !window.rt.state.files.edits().is_empty();
    let mut before = String::new();
    for _ in 0..60 {
        let at = press(&mut window, Key::Tab, false);
        if in_text(&at) {
            break;
        }
        before = at;
    }
    assert!(!changed(&window));

    // In the text Tab indents, as it does wherever code is written, and stays there.
    assert!(in_text(&press(&mut window, Key::Tab, false)));
    assert!(changed(&window));
    assert!(!window.shows(texts().tab_leaves));

    // After Escape the next Tab goes on to what follows, and the bar says so in between.
    assert!(in_text(&press(&mut window, Key::Escape, false)));
    assert!(window.shows(texts().tab_leaves));
    let after = press(&mut window, Key::Tab, false);
    assert!(!in_text(&after) && after != before, "{after}");
    assert!(!window.shows(texts().tab_leaves));

    // It is the same backwards, and a key in between takes the way out back.
    assert!(in_text(&press(&mut window, Key::Tab, true)));
    press(&mut window, Key::Escape, false);
    press(&mut window, Key::Down, false);
    assert!(!window.shows(texts().tab_leaves));
    assert!(in_text(&press(&mut window, Key::Tab, true)));
    press(&mut window, Key::Escape, false);
    assert_eq!(press(&mut window, Key::Tab, true), before);

    // A second Escape lets go of the keyboard, as Escape does in every field.
    for _ in 0..60 {
        if in_text(&press(&mut window, Key::Tab, false)) {
            break;
        }
    }
    press(&mut window, Key::Escape, false);
    assert_eq!(press(&mut window, Key::Escape, false), "");
    assert!(!window.shows(texts().tab_leaves));
}

#[test]
fn the_chat_and_the_changes_lead_to_a_file() {
    // Everything fits, so nothing is scrolled away. Without a repository a change stands in the chat itself.
    let mut window = Window::sized((1280.0, 1400.0), |app| {
        *app = scene("steps");
        app.repositories.clear();
        let open = app.open.unwrap();
        app.state.threads.get_mut(&open).unwrap().branch = None;
    });
    window.settle();
    window.click("/open-file");
    assert_eq!(window.rt.state.files.opened(), Some("src/main.rs"));
    assert!(window.rt.state.panel.open && window.rt.state.panel.shown.is_files());

    let mut window = Window::new(|app| *app = scene("changes"));
    window.settle();
    window.click("/file-title");
    assert!(window.rt.state.files.opened().is_some() && window.rt.state.panel.shown.is_files());
}

#[test]
fn an_older_read_does_not_ask_again_which_text_to_keep() {
    let mut window = Window::new(|app| *app = scene("file"));
    let asked = |window: &Window| window.rt.elements().iter().any(|it| it.path.ends_with("/newer/mine"));
    let read = |window: &mut Window, number, text: &str| {
        let content = Content::Text { text: text.into(), version: text.into() };
        let path = "src/log/writer.rs".to_owned();
        window.rt.update(|app, _| app.hear(News::File(app.open.unwrap(), path, number, Ok(content))));
        window.settle();
    };
    window.settle();
    let [x, y, ..] = window.rect("the code", |it| it.path.ends_with("/code-pane/input"));
    window.press_at(x + 80.0, y + 40.0);
    window.press(Key::Text("mine".into()));
    read(&mut window, 2, "theirs");
    assert!(asked(&window));
    window.click("/newer/mine");
    read(&mut window, 1, "before");
    assert!(!asked(&window));
    read(&mut window, 3, "theirs again");
    assert!(asked(&window));
}

#[test]
fn a_large_file_is_still_fast() {
    let text: String =
        (0..40_000).map(|it| format!("    let value_{it} = compute({it}); // a line\n")).collect();
    let mut window = Window::new(|app| {
        *app = scene("file");
        let content = Content::Text { text, version: "9".into() };
        app.hear(News::File(app.open.unwrap(), "src/log/writer.rs".into(), 0, Ok(content)));
    });
    window.settle();
    let [x, y, ..] =
        window.rect("the code", |it| it.text.as_deref().is_some_and(|it| it.contains("value_0")));
    window.press_at(x + 1.0, y + 4.0);
    // A busy machine delays some of them, a slow editor all of them.
    let press = |_| {
        let start = Instant::now();
        window.press(Key::Text("x".into()));
        start.elapsed()
    };
    let each = (0..20).map(press).min().unwrap();
    let edits = window.rt.state.files.edits();
    assert!(edits["src/log/writer.rs"].text.contains(&"x".repeat(20)), "nothing was typed");
    println!("each key: {each:?}");
    assert!(each < Duration::from_millis(250), "each key takes {each:?}");
}

#[test]
fn a_search_over_all_files_leads_to_a_line() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir(folder.path().join("src")).unwrap();
        std::fs::write(folder.path().join("src/one.rs"), "first\n\nlet needle = 1;\n").unwrap();
        std::fs::write(folder.path().join("two"), "a Needle\n").unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("say done");
        window.until(|app| app.thread().is_some());
        let shift = Mods { cmd: true, shift: true, ..Mods::default() };
        window.rt.key(KeyEvent { key: Key::Command('f'), mods: shift });
        window.settle();
        window.press(Key::Text("needle".into()));
        window.until_shown("a Needle");
        assert!(window.shows("let needle = 1;") && window.shows("one.rs"));

        window.click("/line-3");
        window.until_shown("first");
        assert_eq!(window.rt.state.files.opened(), Some("src/one.rs"));
        window.press(Key::Text("// ".into()));
        assert!(window.rt.state.files.edits()["src/one.rs"].text.contains("\n// let needle"));

        // The same field looks for names again.
        window.click("/at-0/crumb");
        window.until_shown("a Needle");
        window.click("/find-file/names");
        window.settle();
        assert!(!window.shows("a Needle"));
    });
}

#[test]
fn what_was_said_is_found_and_shown_where_it_was() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let say = |window: &mut Window, text: &str| {
            let last = |app: &App| {
                app.state.turns.get(&app.open?).filter(|it| !it.state.is_active()).map(|it| it.id)
            };
            let before = last(&window.rt.state);
            window.send(text);
            window.until(|app| last(app).is_some() && last(app) != before);
        };
        say(&mut window, "say the Needle is here");
        let first = window.rt.state.open.unwrap();
        for _ in 0..3 {
            say(&mut window, &format!("say {}", "a long answer\n\n".repeat(30)));
        }
        let shown = |it: &ElementInfo| {
            it.path.contains("/transcript/")
                && it.text.as_deref().is_some_and(|it| it.contains("the Needle is here"))
                && (0.0..SIZE.1).contains(&it.rect[1])
        };
        assert!(!window.rt.elements().iter().any(shown));
        window.new_thread();
        say(&mut window, "say something else");
        assert_ne!(window.rt.state.open, Some(first));

        window.click("/tools/search/open");
        window.settle();
        window.press(Key::Text("needle".into()));
        let hit = |it: &ElementInfo| it.path.contains("/said-") && it.path.ends_with("/said");
        window.wait("what was said", |window| window.rt.elements().iter().any(hit));
        let [x, y, width, height] = window.rect("hit", hit);
        window.press_at(x + width / 2.0, y + height / 2.0);
        window.until(|app| app.open == Some(first) && app.chat.thread() == Some(first));
        window.wait("message", |window| window.rt.elements().iter().any(shown));

        // Without words, the list is as before.
        window.click("/search/text/sidebar-search");
        window.press(Key::Escape);
        window.settle();
        assert!(!window.rt.elements().iter().any(|it| !it.exiting && hit(it)));

        // What was looked for is offered again, until it is forgotten.
        assert_eq!(window.rt.state.list.searched, ["needle"]);
        window.click("/tools/search/open");
        window.settle();
        window.click("/searches-trigger");
        window.settle();
        window.press(Key::Down);
        window.press(Key::Enter);
        window.settle();
        assert_eq!(window.rt.state.list.search.text, "needle");
        window.click("/search/clear");
        window.settle();
        assert!(window.rt.state.list.search.text.is_empty());
        window.click("/searches-trigger");
        window.settle();
        window.press(Key::Up);
        window.press(Key::Enter);
        window.settle();
        assert!(window.rt.state.list.searched.is_empty());
        assert!(!window.rt.elements().iter().any(|it| !it.exiting && it.path.contains("searches")));
    });
}

#[test]
fn a_thread_without_a_project_gets_an_empty_folder() {
    with_daemon(|profile| {
        let mut window = Window::connected(profile);
        window.click("/without-project");
        window.settle();
        assert!(window.rt.state.free && window.shows(texts().question_free));
        window.send("say done");
        window.until(|app| {
            app.state.turns.get(&app.open.unwrap()).is_some_and(|it| !it.state.is_active())
                && app.thread().is_some()
        });
        let thread = window.rt.state.thread().unwrap();
        let folder = PathBuf::from(&thread.workdir);
        assert!(thread.project.is_none() && folder.starts_with(profile.folders()));
        assert_eq!(std::fs::read_dir(folder).unwrap().count(), 0);
        let listed = |it: &ElementInfo| it.path.contains("/threads/free/");
        assert!(window.rt.elements().iter().any(listed));
    });
}

#[test]
fn trust_can_be_taken_back_and_given_again() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("say done");
        window.until(|app| {
            app.open.is_some_and(|it| app.state.turns.get(&it).is_some_and(|it| it.ended.is_some()))
        });
        let project = window.rt.state.thread().unwrap().project.unwrap();
        window.show_project(project);
        window.click("/distrust");
        window.until(|app| app.untrusted().is_some() && !app.can_send());
        window.rt.update(|app, _| app.close_settings());
        window.settle();
        window.click("/trust-yes");
        window.until(|app| app.untrusted().is_none());
    });
}

#[test]
fn an_action_gets_a_sign_keys_and_switches() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("action-known"));
    window.settle();
    window.click("/signs/build");
    window.settle();
    let rest = |window: &Window| window.rt.state.editing.as_ref().unwrap().rest.clone();
    assert_eq!(rest(&window).sign, crucible_proto::ActionSign::Build);

    // Backspace takes the keys away, and others are pressed rather than written.
    window.click("/action-keys");
    window.settle();
    window.press(Key::Backspace);
    window.settle();
    assert_eq!(rest(&window).keys, "");
    window.rt.key(KeyEvent { key: Key::Command('j'), mods: Mods { cmd: true, ..Mods::default() } });
    window.settle();
    assert_eq!(rest(&window).keys, "mod+j");

    // The agent can only wait for what runs in a new worktree, so that is not asked before.
    assert!(!rest(&window).on_worktree);
    assert!(!window.rt.elements().iter().any(|it| it.path.ends_with("/first")));
    window.click("/on-worktree");
    window.settle();
    window.click("/first");
    window.settle();
    assert!(rest(&window).on_worktree && rest(&window).first);

    window.click("/buttons/delete");
    window.settle();
    assert!(window.shows(&texts.delete_action_named.replacen("{}", "Start", 1)));
    window.click("/buttons/cancel");
    window.settle();
    window.press(Key::Escape);
    window.settle();
    assert!(window.rt.state.editing.is_none());
}

#[test]
fn the_actions_of_a_project_are_kept_and_started() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("say done");
        window.until(|app| app.thread().is_some());
        let project = window.rt.state.thread().unwrap().project.unwrap();
        window.show_project(project);
        window.click("/add-action");
        window.settle();
        window.press(Key::Text("Mark".into()));
        window.press(Key::Enter);
        window.settle();
        assert!(window.shows(texts().action_no_command), "nothing to run yet");
        window.click("/action-command");
        window.press(Key::Text("echo > marked".into()));
        window.settle();
        window.click("/buttons/act");
        window.until(|app| app.editing.is_none() && app.actions().len() == 1);

        window.act(2);
        assert!(window.rt.state.terminals.is_empty());
        window.act(1);
        window.wait("file", |_| folder.path().join("marked").exists());
        window.until(|app| app.own_terminals().count() == 1);
        assert!(window.rt.state.shows_terminal(), "it runs below the chat");

        // Its own ones count until the user goes back to those for all projects.
        let names = |app: &App| app.actions().iter().map(|it| it.name.clone()).collect::<Vec<_>>().join(", ");
        let all = ProjectAction { name: "All".into(), command: "exit".into(), ..ProjectAction::default() };
        window.rt.update(|app, _| app.set_actions(None, vec![all]));
        window.until(|app| !app.state.defaults.actions.is_empty());
        assert_eq!(names(&window.rt.state), "Mark");
        window.rt.update(|app, _| app.run(Command::ShareActions { project }));
        window.until(|app| names(app) == "All");
        // Taking one away here takes it from no other project.
        window.rt.update(|app, tx| app.edit_action(Some(project), Some(0), tx));
        window.settle();
        window.click("/buttons/delete");
        window.settle();
        window.click("/buttons/act");
        window.until(|app| app.actions().is_empty());
        assert_eq!(window.rt.state.state.defaults.actions.len(), 1);
    });
}

#[test]
fn the_branch_of_a_project_is_synced_from_the_palette() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let [root, server] = ["project", "server"].map(|it| folder.path().join(it));
        for it in [&root, &server] {
            std::fs::create_dir(it).unwrap();
        }
        git(&server, &["init", "--quiet", "--bare", "--initial-branch", "main"]);
        git(&root, &["init", "--quiet", "--initial-branch", "main"]);
        git(&root, &["config", "user.name", "Test"]);
        git(&root, &["config", "user.email", "test@example.invalid"]);
        git(&root, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
        git(&root, &["remote", "add", "origin", &server.to_string_lossy()]);
        let mut window = Window::in_project(profile, &root);
        window.until(|app| app.sync.tracking.is_some() && app.repository().is_some());
        window.settle();
        let sync = |window: &mut Window, said: &str| {
            window.rt.update(|app, tx| app.toggle_palette(tx));
            window.settle();
            window.press(Key::Text(said.into()));
            window.settle();
            window.press(Key::Enter);
        };
        // Not on the server yet.
        assert!(window.rt.state.can_sync());
        sync(&mut window, texts().sync_publish);
        window.until(|app| {
            !app.sync.busy && app.sync.tracking.as_ref().is_some_and(|it| it.upstream.is_some())
        });
        window.settle();
        assert_eq!(git(&server, &["log", "-1", "--format=%s", "main"]), "first");
        assert!(!window.rt.state.can_sync(), "both have the same");
        git(&root, &["commit", "--quiet", "--allow-empty", "--message", "second"]);
        window.rt.update(|app, _| app.look_at_sync());
        window.until(|app| app.sync.tracking.as_ref().is_some_and(|it| it.ahead == 1));
        window.settle();
        sync(&mut window, texts().sync);
        window.until(|app| !app.sync.busy && app.sync.tracking.as_ref().is_some_and(|it| it.ahead == 0));
        assert_eq!(git(&server, &["log", "-1", "--format=%s", "main"]), "second");
    });
}

#[test]
fn a_branch_is_checked_out_and_made_below_the_field() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        git(folder.path(), &["init", "--quiet", "--initial-branch", "main"]);
        git(folder.path(), &["commit", "--quiet", "--allow-empty", "--message", "first"]);
        git(folder.path(), &["branch", "next"]);
        let mut window = Window::in_project(profile, folder.path());
        window.until(|app| app.repository().is_some_and(|it| it.branch.as_deref() == Some("main")));
        window.settle();
        let on = |name: &'static str| {
            move |app: &App| app.repository().is_some_and(|it| it.branch.as_deref() == Some(name))
        };
        window.click("/branches-trigger");
        window.settle();
        assert!(window.shows("next") && window.shows(texts().ref_current));
        window.press(Key::Down);
        window.press(Key::Enter);
        window.until(on("next"));
        assert_eq!(git(folder.path(), &["branch", "--show-current"]), "next");
        // The name that is not there yet can be made, with what Git takes for the spaces.
        window.settle();
        window.click("/branches-trigger");
        window.settle();
        window.press(Key::Text("my idea".into()));
        window.settle();
        assert!(window.shows(&texts().new_ref.replace("{}", "my-idea")));
        window.press(Key::Enter);
        window.until(on("my-idea"));
        assert_eq!(git(folder.path(), &["branch", "--show-current"]), "my-idea");
        assert_eq!(window.rt.state.problem, None);
        assert!(!window.rt.state.apart && window.rt.state.base.is_none());
    });
}

#[test]
fn a_notice_marked_done_only_comes_back_with_something_new() {
    let mut app = App::new();
    app.inbox.held = true;
    let notice = |id: &str, updated| crucible_proto::Notice {
        id: id.into(),
        unread: true,
        why: crucible_proto::NoticeWhy::Checks,
        kind: crucible_proto::NoticeKind::Other,
        title: "Checks failed".into(),
        repository: "anna/project".into(),
        project: None,
        number: None,
        updated: Some(updated),
        url: String::new(),
    };
    let old = || Ok(vec![notice("1", 5), notice("2", 5)]);
    app.inbox_known(false, false, old());
    app.finish_notice("1");
    app.read_notice("2");
    app.keep_inbox(Time::MAX);
    assert!(app.inbox.leaving.is_none());
    // The forge has heard of it, but an answer from before comes only now.
    app.notices_changed(&["1".into()], Ok(()));
    app.inbox_known(false, false, old());
    assert!(app.sifted().map(|it| it.id.as_str()).eq(["2"]) && app.unread_notices() == 0);
    // Something new happened to both.
    app.inbox_known(false, false, Ok(vec![notice("1", 6), notice("2", 6)]));
    assert_eq!(app.unread_notices(), 2);
    // What the forge refused is there again.
    app.finish_notice("1");
    app.keep_inbox(Time::MAX);
    app.notices_changed(&["1".into()], Err(crucible_proto::Reason::Unknown.into()));
    app.inbox_known(false, false, Ok(vec![notice("1", 6)]));
    assert_eq!(app.unread_notices(), 1);
}

#[test]
fn a_notice_marked_done_can_be_brought_back_and_one_leads_to_its_issue() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        git(root, &["init", "--quiet", "--initial-branch", "main"]);
        git(root, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
        let mut window = Window::in_project(profile, root);
        window.until(|app| app.repository().is_some());
        window.rt.state.inbox.held = true;
        window.rt.update(|app, _| app.toggle_inbox());
        window.settle();
        // The forge is not asked here: what it would say comes in directly.
        window.rt.update(|app, _| {
            let project = app.project();
            let notice = |id: &str, kind, number, title: &str| crucible_proto::Notice {
                id: id.into(),
                unread: true,
                why: crucible_proto::NoticeWhy::Mention,
                kind,
                title: title.into(),
                repository: "anna/project".into(),
                project,
                number,
                updated: None,
                url: String::new(),
            };
            let all = vec![
                notice("1", crucible_proto::NoticeKind::Other, None, "Checks failed"),
                notice("2", crucible_proto::NoticeKind::Issue, Some(7), "Crash"),
            ];
            app.inbox_known(false, false, Ok(all));
        });
        window.settle();
        assert!(window.shows("Checks failed") && window.rt.state.unread_notices() == 2);
        window.click("/notices/notice-1/line/actions/done");
        window.settle();
        // It waits beneath the list until it is brought back or the forge hears of it.
        assert!(window.rt.state.unread_notices() == 1 && window.rt.state.inbox.leaving.is_some());
        window.click("/inbox/center/middle/leaving/undo");
        window.settle();
        assert!(window.shows("Checks failed") && window.rt.state.inbox.leaving.is_none());
        // All at once, and all of them come back.
        window.click("/middle/controls/clear");
        window.settle();
        assert!(window.rt.state.unread_notices() == 0 && !window.shows("Checks failed"));
        window.click("/inbox/center/middle/leaving/undo");
        window.settle();
        assert!(window.rt.state.unread_notices() == 2 && window.shows("Checks failed"));
        // Only those of one kind, and what is marked among them.
        assert!(card::there(&window, "/sift/kinds"));
        window.click("/sift/kinds/chip-1");
        window.settle();
        assert!(window.shows("Crash") && !window.shows("Checks failed"));
        window.click("/notices/notice-2/line/mark");
        window.settle();
        window.click("/middle/marked/done");
        window.settle();
        // Nothing of that kind is left, and so all others are there again.
        assert!(window.shows("Checks failed") && window.rt.state.unread_notices() == 1);
        window.click("/inbox/center/middle/leaving/undo");
        window.settle();
        window.click("/notices/notice-1/line/mark");
        window.settle();
        window.click("/middle/marked/every");
        window.settle();
        window.click("/middle/marked/read");
        window.settle();
        assert_eq!(window.rt.state.unread_notices(), 0);
        assert!(!card::there(&window, "/middle/marked"));
        // Nothing here is about this one, so it says so instead of leading out of the window.
        window.click("/notices/notice-1/line");
        window.settle();
        assert!(window.shows(texts().inbox_elsewhere) && window.rt.state.shows_inbox());
        window.click("/notices/notice-2/line");
        window.settle();
        let app = &window.rt.state;
        let project = app.issues.viewing.filter(|it| it.1 == 7).unwrap().0;
        assert!(app.board == Some(crate::way::Board::Issues));
        assert_eq!(app.unread_notices(), 0);
        // It is closed and so not among the open ones, but what is known of it is enough to show it.
        window.rt.update(|app, _| {
            let issue = Issue { number: 7, title: "Crash".into(), closed: true, ..Issue::default() };
            let detail = IssueDetail {
                issue: Some(Box::new(issue)),
                body: "It stops.".into(),
                ..IssueDetail::default()
            };
            app.issue_detail_known(project, 7, Ok(detail));
        });
        window.settle();
        assert!(window.shows("It stops.") && window.shows(texts().issue_done));
    });
}

#[test]
fn a_release_is_read_and_its_form_is_filled_from_it() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        git(root, &["init", "--quiet", "--initial-branch", "main"]);
        let mut window = Window::in_project(profile, root);
        // The forge is not asked here: what it would say comes in directly.
        window.rt.update(|app, _| {
            let project = app.project().unwrap();
            app.releases_of(project);
            let release =
                Release { tag: "v1".into(), name: "First".into(), latest: true, ..Release::default() };
            app.releases_known(project, Ok(vec![release]));
        });
        window.settle();
        assert!(window.shows("First") && window.shows(texts().release_is_latest));
        window.click("/releases/v1");
        window.settle();
        // Before its notes are known they would be written over with nothing.
        window.click("/release/actions/edit");
        window.settle();
        assert!(!window.rt.state.releases.form.open);
        window.rt.update(|app, _| {
            let project = app.project().unwrap();
            let detail = ReleaseDetail { body: "**Bold** notes".into(), ..ReleaseDetail::default() };
            app.release_detail_known(project, "v1".into(), Ok(detail));
        });
        window.settle();
        assert!(window.shows("Bold") && !window.shows("**Bold**"));
        // Deleting asks once more, and nothing goes before that.
        window.click("/release/actions/delete");
        window.settle();
        assert!(window.shows(texts().release_delete_sure) && window.rt.state.releases.deleting);
        window.click("/release/actions/edit");
        window.settle();
        let form = &window.rt.state.releases.form;
        assert!(form.open && form.was.as_deref() == Some("v1") && form.name.text == "First");
        assert_eq!(form.body.text, "**Bold** notes");
        // Notes that come after the form was left are for no other release.
        window.rt.update(|app, _| {
            app.releases.form.generating = true;
            app.releases.busy = true;
        });
        window.settle();
        window.click("/form/actions/cancel");
        window.settle();
        window.rt.update(|app, _| {
            app.releases.viewing = None;
            app.write_release();
            app.release_notes_known(app.project().unwrap(), Ok(("First".into(), "Notes".into())));
            let releases = &app.releases;
            assert!(
                !releases.busy && releases.form.name.text.is_empty() && releases.form.body.text.is_empty()
            );
            app.view_release("v1".into());
            let detail = ReleaseDetail { body: "**Bold** notes".into(), ..ReleaseDetail::default() };
            app.release_detail_known(app.project().unwrap(), "v1".into(), Ok(detail));
            app.releases.form.open = false;
        });
        window.settle();
        assert!(!window.rt.state.releases.form.open && window.shows("Bold"));
    });
}

#[test]
fn tables_and_diagrams_are_shown_as_such_or_as_text() {
    let texts = texts();
    let labelled = |window: &Window, name: &str| {
        window.rt.elements().iter().any(|it| !it.exiting && it.label.as_deref() == Some(name))
    };
    let mut window = Window::new(|app| *app = scene("file-table"));
    window.settle();
    assert!(window.shows("name") && window.shows("Müller, Anna"));
    assert!(!window.shows("1,\"Müller, Anna\",37.5"));
    // The lines far below are not built before somebody scrolls there.
    assert!(!window.shows("400"));
    window.click("/file-bar/rendered");
    window.settle();
    assert!(labelled(&window, texts.show_table) && !labelled(&window, texts.show_source));
    window.click("/file-bar/rendered");
    window.settle();
    assert!(labelled(&window, texts.show_source));
    // What is looked for is found in the text.
    window.command('f');
    window.settle();
    assert!(labelled(&window, texts.show_table));

    let mut window = Window::new(|app| *app = scene("file-diagram"));
    window.settle();
    window.press_on("the diagram", |it| it.label.as_deref() == Some(texts.expand_diagram));
    window.settle();
    assert!(window.rt.state.enlarged_diagram.is_some());
}

#[test]
fn the_files_of_a_tag_are_read_on_a_page_of_their_own() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        git(root, &["init", "--quiet", "--initial-branch", "main"]);
        std::fs::write(root.join("notes.md"), "# Old notes\n").unwrap();
        git(root, &["add", "."]);
        git(root, &["commit", "--quiet", "--message", "first"]);
        git(root, &["tag", "v1"]);
        std::fs::write(root.join("notes.md"), "# New notes\n").unwrap();
        git(root, &["commit", "--quiet", "--all", "--message", "second"]);
        let mut window = Window::in_project(profile, root);
        window.rt.update(|app, _| app.list_on_page(Listed::Names));
        window.until(|app| app.stand.names.is_some());
        window.settle();
        window.click("/Tag-v1");
        window.until(|app| app.stand.commit.is_some());
        window.settle();
        window.click("/notes.md");
        window.until(|app| app.stand.files.opened().is_some() && window_text_known(app));
        window.settle();
        assert!(window.shows("# Old notes") && !window.shows("New notes"));
        // As it reads, and only to be read.
        window.click("/file-bar/rendered");
        window.settle();
        assert!(window.shows("Old notes") && !window.shows("# Old notes"));
        window.click("/stand-page/head/back");
        window.settle();
        assert!(window.shows("v1") && window.rt.state.stand.viewing.is_none());
    });
}

fn window_text_known(app: &App) -> bool {
    app.stand.files.opened_text().is_some()
}

#[test]
fn the_settings_of_a_project_show_what_it_runs_for_worktrees() {
    let texts = texts();
    let mut window = Window::sized((1000.0, 2400.0), |app| *app = scene("settings-project-setup"));
    window.settle();
    assert!(window.shows(texts.setup_undecided) && window.shows(texts.setup_agree));
    let app = &window.rt.state;
    let mut project = app.state.projects[&app.scope().unwrap()].clone();
    let wanted = app.setups[&project.id].setup.clone();
    assert!(window.shows(&wanted.as_ref().unwrap().setup));
    let hear = |window: &mut Window, project: &Project| {
        let event = Event::Project(project.clone());
        window.rt.update(|app, _| app.hear(Update::Event { seq: 90, event }.into()));
        window.settle();
    };
    project.setup = wanted.clone();
    hear(&mut window, &project);
    assert!(window.shows(texts.setup_agreed) && window.shows(texts.setup_revoke));
    // Something else than what is there now does not count.
    project.setup = wanted.map(|it| WorktreeSetup { setup: "other".into(), ..it });
    hear(&mut window, &project);
    assert!(window.shows(texts.setup_undecided));
}

#[test]
fn the_icon_of_a_project_is_chosen_from_its_pictures() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir(folder.path().join("art")).unwrap();
        for it in ["art/logo.png", "art/mark.svg", "notes.txt"] {
            std::fs::write(folder.path().join(it), "x").unwrap();
        }
        let mut window = Window::in_project(profile, folder.path());
        let project = window.rt.state.project().unwrap();
        window.rt.update(|app, tx| app.choose_picture(project, tx));
        window.wait("pictures", |window| window.shows("mark.svg"));
        assert!(window.shows("logo.png") && !window.shows("notes.txt"));
        window.press(Key::Text("mark".into()));
        window.settle();
        assert!(!window.shows("logo.png"));
        window.press(Key::Enter);
        let chosen = Some(ProjectIcon::File { path: "art/mark.svg".into() });
        window.until(|app| app.palette.is_none() && app.state.projects[&project].icon == chosen);
    });
}

#[test]
fn new_worktrees_are_set_up_only_as_agreed() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        git(root, &["init", "--quiet", "--initial-branch", "main"]);
        std::fs::write(root.join(".gitignore"), "ready\n").unwrap();
        git(root, &["add", "."]);
        git(root, &["commit", "--quiet", "--message", "first"]);
        std::fs::create_dir(root.join(".crucible")).unwrap();
        let file = root.join(".crucible/worktree.json");
        std::fs::write(&file, r#"{ "setup": "echo x>ready" }"#).unwrap();

        let mut window = Window::in_project(profile, root);
        window.until(|app| !app.setups.is_empty() && app.repository().is_some());
        assert!(window.rt.state.undecided().is_none(), "nothing is set up in the project's own folder");
        // Through the window, so that it is drawn at once and does not wait for the next thing the user does.
        window.rt.update(|app, _| {
            app.apart = true;
            *app.draft_mut() = TextEdit::new("say done");
        });
        window.press(Key::Escape);
        assert!(!window.rt.state.can_send());
        // The question pushes the field for the message down, and a press while that moves lands on the field.
        window.settle();
        window.click("/setup-yes");
        window.until(|app| app.undecided().is_none() && app.can_send());
        window.rt.state.send();
        let finished = |app: &App, count: usize| {
            app.state.turns.values().filter(|it| it.state == TurnState::Finished).count() == count
        };
        window.until(|app| finished(app, 1));
        let tree = |app: &App| std::path::PathBuf::from(&app.thread().unwrap().workdir);
        assert!(tree(&window.rt.state).join("ready").exists());

        // What the user writes here needs no question, and when it fails there is a way on.
        let project = window.rt.state.thread().unwrap().project.unwrap();
        window.show_project(project);
        window.click("/edit-setup");
        window.settle();
        window.rt.state.preparing.as_mut().unwrap().set("exit 3");
        window.click("/buttons/act");
        window.until(|app| {
            app.state.projects[&project].setup.as_ref().is_some_and(|it| it.setup == "exit 3")
                && app.setups[&project].setup == app.state.projects[&project].setup
        });
        assert!(std::fs::read_to_string(&file).unwrap().contains("exit 3"));
        window.new_thread();
        window.rt.state.apart = true;
        window.send("say done");
        // Only the last turn of a thread is known without its conversation.
        let failed = |app: &App| {
            let failed = |it: &&Item| matches!(&it.kind, ItemKind::Tool(it) if it.state == ToolState::Failed);
            if app.chat.working() { 0 } else { app.chat.items().iter().filter(failed).count() }
        };
        window.until(|app| failed(app) == 1 && app.thread().is_some());
        window.settle();
        window.click("/ways/again");
        window.until(|app| failed(app) == 2);
        window.settle();
        window.click("/ways/without");
        window.until(|app| finished(app, 2));
    });
}

#[test]
fn a_thread_moves_to_a_worktree_of_its_own() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        git(root, &["init", "--quiet", "--initial-branch", "main"]);
        git(root, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
        let mut window = Window::in_project(profile, root);
        window.until(|app| app.repository().is_some());
        window.send("say done");
        let thread = |app: &App| app.state.threads.values().next().cloned();
        window.until(|app| {
            let done =
                |it: &Thread| app.state.turns.contains_key(&it.id) && app.state.active_turn(it.id).is_none();
            thread(app).is_some_and(|it| done(&it) && app.open == Some(it.id))
        });
        std::fs::write(root.join("idea"), "one").unwrap();
        window.settle();
        let id = window.rt.state.open.unwrap();
        window.rt.update(|app, _| app.ask_to_move(id));
        assert_eq!(window.rt.state.moving, Some(id));
        window.settle();
        window.click("/buttons/act");
        window.until(|app| thread(app).is_some_and(|it| it.branch.is_some()));
        let tree = thread(&window.rt.state).unwrap().workdir;
        assert_eq!(std::fs::read_to_string(Path::new(&tree).join("idea")).unwrap(), "one");
        assert!(root.join("idea").exists());
        window.until(|app| matches!(app.list.notice, Some(Notice::Moved)));
    });
}

#[test]
fn projects_are_cloned_and_made_from_the_window() {
    with_daemon(|profile| {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("tool.git");
        std::fs::create_dir(&from).unwrap();
        git(&from, &["init", "--quiet", "--initial-branch", "main"]);
        std::fs::write(from.join("file"), "one").unwrap();
        git(&from, &["add", "."]);
        git(&from, &["commit", "--quiet", "--message", "first"]);

        let on = |app: &App, name: &str| {
            app.project().is_some_and(|it| app.state.projects.get(&it).is_some_and(|it| it.name == name))
        };
        let mut window = Window::connected(profile);
        let begin = |window: &mut Window, way: &str, said: &str| {
            // Without any project, the list itself has the button.
            if window.rt.state.state.projects.is_empty() {
                window.click("/empty/add-project");
            } else {
                window.settle();
                window.click("/projects/add-project");
            }
            window.rt.state.state.defaults.folder = dir.path().to_string_lossy().into_owned();
            window.settle();
            window.click_named(way);
            window.settle();
            window.press(Key::Text(said.into()));
            window.press(Key::Enter);
        };
        begin(&mut window, texts().git_url, from.to_str().unwrap());
        // Its place is named after the address, and need not be known yet when it is taken.
        window.press(Key::Enter);
        window.until(|app| app.palette.is_none());
        // The project may be told of just before the answer that ends the clone.
        window.until(|app| on(app, "tool") && app.clones.is_empty());
        assert_eq!(std::fs::read_to_string(dir.path().join("tool/file")).unwrap(), "one");
        // Somebody else's code is not trusted just because it is here.
        assert!(window.rt.state.untrusted().is_some());

        begin(&mut window, texts().create_project, "new one");
        window.until(|app| on(app, "new one"));
        assert!(dir.path().join("new one/.git").is_dir());

        // Nothing is written over.
        begin(&mut window, texts().create_project, "tool");
        window.until(|app| app.problem.is_some());
        assert_eq!(window.rt.state.problem.take().unwrap().reason, Some(Reason::FolderTaken));
        assert!(dir.path().join("tool/file").exists());
    });
}

#[test]
fn a_clone_that_failed_is_tried_again_from_its_notice() {
    with_daemon(|profile| {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("late.git");
        let (address, folder) = (from.to_string_lossy().into_owned(), dir.path().join("late"));
        let folder = folder.to_string_lossy().into_owned();
        let mut window = Window::connected(profile);
        window.rt.update(|app, _| app.make(Some(address), folder, None));
        let failed = texts().copy_failed.replacen("{}", "late", 1);
        window.until(|app| app.copying.is_empty());
        window.settle();
        assert!(window.shows(&failed));

        std::fs::create_dir(&from).unwrap();
        git(&from, &["init", "--quiet", "--initial-branch", "main"]);
        git(&from, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
        window.click_text(texts().retry);
        window.until(|app| app.project().is_some() && app.clones.is_empty());
        window.settle();
        assert!(!window.shows(&failed));
    });
}

#[test]
fn a_cloned_project_is_opened_from_its_notice() {
    let mut window = Window::new(|app| *app = scene("cloned"));
    let project = *window.rt.state.state.projects.keys().next().unwrap();
    let copying =
        Copying { address: "https://example.org/kontor.git".into(), folder: "/Projekte/kontor".into() };
    window.rt.update(|app, _| app.say_of_copy(copying, Ended::There(project)));
    window.frame();
    window.frame();
    window.click_text(texts().open_project);
    window.settle();
    assert!(window.rt.state.open.is_none() && window.rt.state.project() == Some(project));
    assert!(!window.shows("kontor"));
}

#[test]
fn a_clone_that_ended_does_not_come_back_with_a_late_answer() {
    let mut window = Window::new(|app| *app = scene("cloning"));
    let running = window.rt.state.clones.clone();
    let shown =
        |window: &Window| window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with("/clones"));
    window.settle();
    assert!(shown(&window));
    window.rt.update(|app, _| app.hear(News::Made(running[0].project, Err(Reason::Stopped.into()))));
    window.rt.update(|app, _| app.hear(News::Clones(None, running.clone())));
    window.settle();
    assert!(!shown(&window));
    // A lost connection ends only the waiting for it, and the daemon still names it afterwards.
    window.rt.update(|app, _| app.hear(News::from(Update::Resumed)));
    window.rt.update(|app, _| app.hear(News::Clones(None, running)));
    window.settle();
    assert!(shown(&window));
}

#[test]
fn marked_lines_go_into_the_message_with_their_place() {
    let offered = |window: &Window| {
        window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with("/cite/lines"))
    };
    let mut window = Window::new(|app| *app = scene("file"));
    window.settle();
    assert!(!offered(&window));
    let mut window = Window::new(|app| *app = scene("file-quote"));
    window.rt.update(|_, tx| tx.focus_when_shown(crucible_files::CODE, false));
    window.settle();
    window.click("/cite/lines");
    window.settle();
    assert!(!offered(&window), "they are not marked any more");
    let written = window.rt.state.written_text();
    let quotes = crucible_proto::file_quotes_in(&written);
    let quote = &quotes[0].1;
    assert_eq!((quote.path.as_str(), quote.lines), ("src/log/writer.rs", (21, 25)));
    assert!(quote.text.starts_with("    pub fn line(") && quote.text.ends_with("\n    }"), "{quote:?}");
    window.press(Key::Text("Warum?".into()));
    assert!(window.rt.state.written_text().ends_with(") Warum?"));
}

#[test]
fn escape_lets_go_of_what_is_offered_for_marked_lines() {
    let offered = |window: &Window| {
        window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with("/cite/lines"))
    };
    let mut window = Window::new(|app| *app = scene("file"));
    window.settle();
    let [left, top, ..] = window.rect("the text", |it| it.path.ends_with("/file-text"));
    let mark = |window: &mut Window| {
        window.rt.pointer_move(left + 80.0, top + 60.0);
        window.rt.pointer_down(left + 80.0, top + 60.0);
        window.rt.pointer_move(left + 80.0, top + 130.0);
        window.frame();
        // While it goes on, nothing is in the way.
        assert!(!offered(window));
        window.rt.pointer_up(left + 80.0, top + 130.0);
        window.settle();
        assert!(offered(window));
    };
    mark(&mut window);
    window.press(Key::Escape);
    window.settle();
    assert!(!offered(&window) && window.rt.state.files.opened().is_some());
    mark(&mut window);
}

#[test]
fn quoted_lines_lead_to_the_file() {
    let mut window = Window::new(|app| *app = scene("file-quoted"));
    window.settle();
    assert!(
        window.shows("Why is this needed?") && window.shows(&format!("writer.rs {}", between("L12", "L13")))
    );
    window.rt.update(|app, _| app.panel.open = false);
    window.settle();
    window.click("/excerpt-0");
    window.settle();
    let app = &window.rt.state;
    assert!(app.panel.open && app.files.opened() == Some("src/log/writer.rs"));
}

fn between(first: &str, last: &str) -> String {
    texts().from_to.replacen("{}", first, 1).replacen("{}", last, 1)
}

#[test]
fn an_image_is_shown_and_read_again_once_it_is_another() {
    let mut window = Window::new(|app| *app = scene("file-image"));
    window.settle();
    let shown = |window: &Window| window.rect("the image", |it| it.path.ends_with("/around/picture"));
    let [.., width, height] = shown(&window);
    assert!(width > 100.0 && width <= 960.0 && height > 100.0, "{width} x {height}");

    // It is what the file says now, and no image stays text.
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("dot.png");
    let write = |width, height| {
        let pixels = vec![200; width as usize * height as usize * 4];
        std::fs::write(&path, ClipboardImage::from_rgba(width, height, &pixels).unwrap().png()).unwrap();
    };
    let size = |window: &Window, version: &str| {
        let image = window.rt.state.pictures.large(&path, version).unwrap();
        assert!(image.wait().is_ok());
        image.intrinsic_size()
    };
    write(4, 2);
    assert_eq!(size(&window, "1"), Some([4.0, 2.0]));
    write(6, 3);
    assert_eq!(size(&window, "1"), Some([4.0, 2.0]));
    assert_eq!(size(&window, "2"), Some([6.0, 3.0]));
}

#[test]
fn the_name_of_a_branch_is_copied() {
    let clipboard = rune::clipboard::memory();
    let mut window = Window::new(|app| *app = scene("base-branch"));
    window.rt.use_clipboard(&clipboard);
    window.settle();
    let [x, y, ..] = window.rect("a branch", |it| it.path.ends_with("/choice-0"));
    window.rt.secondary_down(x + 8.0, y + 8.0);
    window.rt.secondary_up(x + 8.0, y + 8.0);
    window.settle();
    let branch = window.rt.state.offered_branch.clone().unwrap().0;
    assert!(window.shows(&branch) && window.shows(texts().copy_branch_name));
    window.click("/copy-branch");
    window.settle();
    assert_eq!(window.rt.state.offered_branch, None);
    assert_eq!(clipboard.text().as_deref(), Some(&branch));
}

#[test]
fn a_notebook_shows_what_was_saved_in_it() {
    let mut window = Window::new(|app| *app = scene("file-notebook"));
    window.settle();
    assert!(window.shows(texts().notebook_saved) && window.shows("Frame times"));
    assert!(window.shows("IndexError: list index out of range") && window.shows("python · 2"));
    window.click("/file-bar/rendered");
    window.settle();
    assert!(!window.shows(texts().notebook_saved));
}

#[test]
fn a_page_of_html_waits_for_the_daemon_or_shows_its_source() {
    let mut window = Window::new(|app| *app = scene("file-html"));
    window.settle();
    assert!(window.rt.elements().iter().any(|it| it.path.contains("/file/html")));
    window.click("/file-bar/rendered");
    window.settle();
    assert!(!window.rt.elements().iter().any(|it| it.path.contains("/file/html")));
}

#[test]
fn a_font_is_shown_in_its_own_letters() {
    let mut window = Window::new(|app| *app = scene("file-font"));
    window.until_shown(texts().font_sample);
    assert!(window.shows(texts().font_preview) && window.shows("64 px"));
}

#[test]
fn a_file_without_a_preview_says_what_opens_it() {
    let mut window = Window::new(|app| *app = scene("file-unknown"));
    window.settle();
    assert!(window.shows(texts().no_preview));
    assert!(window.shows(&texts().save_for_ending.replacen("{}", ".sqlite", 1)));
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn a_pdf_is_shown_page_by_page() {
    let mut window = Window::new(|app| *app = scene("file-pdf"));
    window.until(|app| app.previewed_pages() > 0);
    window.settle();
    assert!(window.shows("1 / 3"));
    window.click("/strip/buttons/after");
    window.settle();
    assert!(window.shows("2 / 3"));
    let wide = |window: &Window| window.rect("a page", |it| it.path.ends_with("/face"))[2];
    let before = wide(&window);
    window.click("/strip/buttons/in");
    window.settle();
    assert!(wide(&window) > before && window.shows("2 / 3") && window.shows("%"));
    window.click("/strip/buttons/fit");
    window.settle();
    assert_eq!(wide(&window), before);
}

#[test]
fn files_are_made_renamed_and_put_into_the_trash() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("one.txt"), "1").unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("say done");
        window.until(|app| app.thread().is_some());
        window.command('e');
        window.until_shown("one.txt");
        let menu = |window: &mut Window, name: &str, item: &str| {
            let [x, y, ..] = window.rect(name, |it| it.text.as_deref().is_some_and(|it| it.contains(name)));
            window.rt.secondary_down(x + 4.0, y + 4.0);
            window.rt.secondary_up(x + 4.0, y + 4.0);
            window.settle();
            window.click(item);
            window.settle();
        };
        menu(&mut window, "one.txt", "/new-file");
        window.press(Key::Text("sub/two.txt".into()));
        window.press(Key::Enter);
        window.until(|app| app.files.opened() == Some("sub/two.txt"));
        assert_eq!(std::fs::read_to_string(folder.path().join("sub/two.txt")).unwrap(), "");
        window.until_shown("two.txt");

        // The name is marked up to its ending.
        window.click("/at-0/crumb");
        window.until_shown("one.txt");
        menu(&mut window, "one.txt", "/rename");
        window.press(Key::Text("three".into()));
        window.press(Key::Enter);
        window.until(|_| folder.path().join("three.txt").is_file());
        assert!(!folder.path().join("one.txt").exists());
        window.until_shown("three.txt");

        // Nothing is replaced.
        menu(&mut window, "three.txt", "/rename");
        window.press(Key::Text("sub/two".into()));
        window.press(Key::Enter);
        window.until(|app| app.problem.is_some());
        assert_eq!(window.rt.state.problem.take().and_then(|it| it.reason), Some(Reason::FileExists));

        menu(&mut window, "three.txt", "/trash");
        let requests = window.rt.take_trash_requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].paths, [folder.path().join("three.txt")]);
        std::fs::remove_file(&requests[0].paths[0]).unwrap();
        window.rt.complete_trash(requests[0].id, Ok(()));
        window.wait("the file to go", |it| !it.shows("three.txt"));
    });
}

#[test]
fn a_search_leads_through_the_open_file() {
    let text: String = (0..40_000).map(|it| format!("value_{it}\n")).collect();
    let mut window = Window::new(|app| {
        *app = scene("file");
        let content = Content::Text { text, version: "9".into() };
        app.hear(News::File(app.open.unwrap(), "src/log/writer.rs".into(), 0, Ok(content)));
    });
    window.settle();
    let top = |window: &Window| {
        window.rect("the code", |it| it.text.as_deref().is_some_and(|it| it.contains("value_0")))[1]
    };
    let before = top(&window);
    window.command('f');
    window.settle();
    window.press(Key::Text("VALUE_3999".into()));
    window.settle();
    assert!(window.shows("1 / 11"));
    let first = top(&window);
    assert!(first < before - 10_000.0, "still at {first}");
    window.press(Key::Enter);
    window.settle();
    assert!(window.shows("2 / 11") && top(&window) < first - 100_000.0);

    // What was found is marked in the file afterwards.
    window.press(Key::Escape);
    window.settle();
    assert!(!window.shows("2 / 11"));
    window.press(Key::Text("x".into()));
    let edits = window.rt.state.files.edits();
    assert!(edits["src/log/writer.rs"].text.contains("value_39989\nx0\nvalue_39991"), "typed elsewhere");
}

#[test]
fn paths_in_an_answer_lead_to_the_file() {
    let mut window = Window::new(|app| {
        *app = scene("conversation");
        let thread = app.open.unwrap();
        let turn = app.state.turns[&thread].id;
        let text = "`src/main.rs:4`".to_owned();
        let kind = ItemKind::Text { text };
        let item = Item { id: ItemId::new(), thread, turn, started: None, ended: None, kind };
        app.hear(News::from(Update::Event { seq: 9, event: Event::Item(item) }));
    });
    window.settle();
    // Only its name and the line are shown.
    assert!(!window.shows("src/main.rs:4"));
    window.press_on("the path", |it| {
        it.path.ends_with("#link-0") && it.text.as_deref().is_some_and(|it| it.contains("main.rs"))
    });
    assert_eq!(window.rt.state.files.opened(), Some("src/main.rs"));
}

#[test]
fn a_project_without_threads_leaves_the_list() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("say done");
        window.until(|app| app.thread().is_some() && app.state.active_turn(app.open.unwrap()).is_none());
        let remove = |window: &mut Window| {
            let project = *window.rt.state.state.projects.keys().next().unwrap();
            window.show_project(project);
            window.click("/remove");
            window.settle();
        };
        // Its threads would have nowhere to be.
        remove(&mut window);
        assert_eq!((window.rt.state.state.projects.len(), &window.rt.state.problem), (1, &None));
        assert!(window.rt.state.doubt.is_none(), "it is not even asked");

        let thread = window.rt.state.open.unwrap();
        window.rt.state.archive(thread);
        window.until(|app| app.state.threads[&thread].state == ThreadState::Archived);
        remove(&mut window);
        // Nothing goes before the user is sure.
        assert_eq!(window.rt.state.state.projects.len(), 1);
        window.click("/buttons/act");
        window.until(|app| app.state.projects.is_empty());
        assert!(folder.path().is_dir());
    });
}

#[test]
fn several_threads_are_put_away_and_come_back_together() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        for text in ["say one", "say two", "say three"] {
            window.new_thread();
            window.send(text);
            window.until(|app| {
                app.thread().is_some_and(|it| {
                    app.state.turns.contains_key(&it.id) && app.state.active_turn(it.id).is_none()
                })
            });
        }
        let listed: Vec<_> = overview::listed(&window.rt.state).iter().map(|it| it.id).collect();
        assert_eq!(listed.len(), 3);
        let states = |app: &App| listed.iter().map(|it| app.state.threads[it].state).collect::<Vec<_>>();

        // One by one, then from there up to another.
        window.click_holding(&format!("/{}", listed[2]), Mods::CMD);
        assert_eq!(window.rt.state.marked(), [listed[2]]);
        window.click_holding(&format!("/{}", listed[1]), Mods::SHIFT);
        assert_eq!(window.rt.state.marked(), listed[1..]);
        window.click_secondary(&format!("/{}", listed[2]));
        window.click("/rows/archive");
        window.until(|app| states(app)[1..] == [ThreadState::Archived; 2]);
        assert!(window.rt.state.marked().is_empty() && states(&window.rt.state)[0] == ThreadState::Active);
        window.settle();
        window.click("/notice/undo");
        window.until(|app| states(app) == [ThreadState::Active; 3]);

        // Any other click opens a thread and marks nothing.
        window.click_holding(&format!("/{}", listed[0]), Mods::CMD);
        assert!(window.rt.state.list.marks.any());
        window.click(&format!("/{}", listed[1]));
        assert!(!window.rt.state.list.marks.any() && window.rt.state.open == Some(listed[1]));
    });
}

/// What is not on screen costs nothing, however long the changes are.
/// Every line of `files` files replaced.
fn patch(files: usize, lines: usize) -> String {
    let mut patch = String::new();
    for file in 0..files {
        patch += &format!(
            "diff --git a/src/f{file}.rs b/src/f{file}.rs\n--- a/src/f{file}.rs\n+++ b/src/f{file}.rs\n"
        );
        patch += &format!("@@ -1,{lines} +1,{lines} @@\n");
        for line in 0..lines / 2 {
            patch += &format!("-    let old_{file}_{line} = compute({line}, \"text\");\n");
        }
        for line in 0..lines / 2 {
            patch += &format!("+    let new_{file}_{line} = compute({line}, \"text\");\n");
        }
    }
    patch
}

#[test]
fn twenty_thousand_changed_lines_scroll_like_a_few() {
    let shown = |files, lines| {
        let patch = patch(files, lines);
        let mut window = Window::new(|app| *app = scene("changes"));
        window.settle();
        window.rt.state.review.show(Some(Changes { patch, cut: false, ..Changes::default() }));
        window.rt.state.sidebar = false;
        window.command('b');
        window.frame();
        let mut most = 0;
        for _ in 0..200 {
            window.rt.wheel(900.0, 500.0, -240.0);
            window.frame();
            most = most.max(window.rt.elements().len());
        }
        assert!(!window.shows("old_0_0 "), "it scrolled");
        most
    };
    let few = shown(2, 200);
    for many in [shown(1, 20_000), shown(20, 1_000), shown(400, 50)] {
        assert!(many < 2 * few, "{many} instead of {few}");
    }
}

#[test]
fn a_thread_in_the_projects_folder_goes_on_from_an_earlier_state_elsewhere() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let idea = folder.path().join("idea");
        git(folder.path(), &["init", "--quiet", "--initial-branch", "main"]);
        git(folder.path(), &["commit", "--quiet", "--allow-empty", "--message", "first"]);
        std::fs::write(&idea, "one").unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.until(|app| app.repository().is_some());
        window.send("say done");
        window.until(|app| app.open.is_some() && app.thread().is_some_and(|it| !it.title.is_empty()));
        // Its title is there before its first turn is.
        window.until(|app| !app.chat.items().is_empty() && !app.chat.working());
        let (first, turn) = (window.rt.state.open.unwrap(), window.rt.state.chat.items()[0].turn);
        std::fs::write(&idea, "two").unwrap();

        // An agent that can only go on from the end gets the files and the message, and a new conversation.
        window.until(|app| !app.accounts.is_empty());
        window.rt.update(|app, _| app.accounts.iter_mut().for_each(|it| it.capabilities.fork = false));
        // Nothing is brought back here.
        window.until(App::can_branch_off);
        assert!(!window.rt.state.can_restore());
        window.click("/tools/rewind");
        window.until(|app| app.origin.is_some());
        assert_eq!((window.rt.state.open, window.rt.state.draft().text.as_str()), (None, "say done"));
        window.settle();
        window.click("/no-origin");
        assert_eq!(window.rt.state.origin, None);

        window.rt.state.open(first);
        window.until(|app| app.open == Some(first) && !app.chat.items().is_empty());
        window.until(App::can_branch_off);
        *window.rt.state.draft_mut() = TextEdit::new("");
        window.settle();
        window.click("/tools/rewind");
        window.until(|app| app.origin.is_some());
        window.rt.state.send();
        window.until(|app| app.open.is_some_and(|it| it != first) && app.thread().is_some());
        window.until(|app| !app.chat.working() && app.chat.items().len() > 1);
        let thread = window.rt.state.thread().unwrap().clone();
        assert_eq!(thread.origin, Some(Origin { thread: first, turn }));
        assert_eq!(std::fs::read_to_string(Path::new(&thread.workdir).join("idea")).unwrap(), "one");
        assert_eq!(std::fs::read_to_string(&idea).unwrap(), "two");
        assert_eq!((window.rt.state.origin, &window.rt.state.problem), (None, &None));
    });
}

#[test]
fn a_slash_offers_commands() {
    let mut window = Window::new(|app| *app = scene("conversation"));
    let written = |window: &Window| window.rt.state.draft().text.clone();
    let lines = |window: &Window| {
        let elements = window.rt.elements();
        let is_line = |key: &str| key.rsplit('/').next().is_some_and(|it| it.starts_with("offer-"));
        elements.iter().filter(|it| !it.exiting && is_line(&it.path)).count()
    };
    window.click("/line/text/input");
    window.press(Key::Text("/".into()));
    let all = lines(&window);
    assert!(all >= 3);
    // The English names work in every language.
    window.press(Key::Text("permi".into()));
    assert_eq!(lines(&window), 1);
    window.press(Key::Tab);
    assert!(window.rt.state.modes.is_some());
    assert_eq!(written(&window), "");
    window.press(Key::Escape);
    window.settle();
    assert!(!window.rt.state.modes.is_some());
    window.press(Key::Escape);
    window.settle();

    window.click("/line/text/input");
    window.press(Key::Text("/".into()));
    window.press(Key::Down);
    window.press(Key::Up);
    window.press(Key::Enter);
    assert!(window.rt.state.picker.is_some());
    window.press(Key::Escape);
    window.settle();

    // Closed, it stays closed while writing goes on, and what nothing fits is a message like any other.
    window.click("/line/text/input");
    window.press(Key::Text("/".into()));
    window.press(Key::Escape);
    window.press(Key::Text("model".into()));
    assert_eq!(lines(&window), 0);
    assert_eq!(written(&window), "/model");
    for _ in 0..6 {
        window.press(Key::Backspace);
    }
    window.press(Key::Text("/".into()));
    assert_eq!(lines(&window), all);
    window.press(Key::Text("home/notes".into()));
    assert_eq!(lines(&window), 0);
}

#[test]
fn what_has_to_wait_for_the_agent_is_shown_but_does_nothing() {
    let mut window = Window::new(|app| *app = scene("working"));
    window.click("/line/text/input");
    window.press(Key::Text("/worktree".into()));
    window.settle();
    assert!(window.shows(texts().once_done));
    window.press(Key::Enter);
    assert!(window.rt.state.moving.is_none());
    assert_eq!(window.rt.state.draft().text, "/worktree");
}

#[test]
fn a_thread_is_marked_as_unread_and_copied() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let clipboard = rune::clipboard::memory();
        window.rt.use_clipboard(&clipboard);
        window.send("say Hello");
        window.until(|app| {
            app.open.and_then(|it| app.state.turns.get(&it)).is_some_and(|it| !it.state.is_active())
        });
        let id = window.rt.state.open.unwrap();
        let thread = format!("/{id}");
        window.settle();
        window.click_secondary(&thread);
        window.click("/rows/copy");
        window.settle();
        window.click("/copy-thread");
        let copied = clipboard.text().unwrap();
        assert!(copied.starts_with(&format!("**{}**\n\nsay Hello\n\n**", texts().you_said)), "{copied:?}");
        assert!(copied.ends_with("Hello"));

        // The open one is read as long as it is open.
        window.until(|app| !app.state.threads[&id].unread);
        assert!(!window.rt.state.can_mark_unread(id));
        window.new_thread();
        window.click_secondary(&thread);
        window.click("/unread");
        window.until(|app| app.state.threads[&id].unread);
        window.settle();
        window.click(&format!("/{id}"));
        window.until(|app| !app.state.threads[&id].unread);
    });
}

#[test]
fn the_buttons_of_macos_keep_their_corner() {
    let place = |window: &Window, key: &str| window.rect(key, |it| it.path.ends_with(key));
    for scene_name in ["mac-project", "mac-collapsed", "mac-settings"] {
        let mut window = Window::new(|app| *app = scene(scene_name));
        window.settle();
        // What hides the sidebar stands right of them, and nothing to press lies under them.
        let [x, ..] = place(&window, "/toggle");
        assert!(x >= crate::demo::LIGHTS, "{scene_name}: the button at {x}");
        let lights = crate::demo::LIGHTS;
        for it in window.rt.elements() {
            let [x, y, _, height] = it.rect;
            let pressed = it.role == "button";
            assert!(!pressed || x >= lights || y >= size::BAR || height == 0.0, "{scene_name}: {}", it.path);
        }
    }
}

#[test]
fn an_account_shows_its_details_beside_the_list() {
    let place = |window: &Window, key: &str| window.rect(key, |it| it.path.ends_with(key));
    let mut window = Window::sized((1700.0, 1000.0), |app| *app = scene("agents"));
    window.settle();
    let ([list_x, list_y, ..], [detail_x, detail_y, ..]) =
        (place(&window, "/both/list"), place(&window, "/both/detail"));
    assert!(detail_x > list_x && detail_y == list_y, "beside it while there is room");
    // The first one is chosen until another is pressed.
    let has = |window: &Window, line: &str| window.rt.elements().iter().any(|it| it.path.ends_with(line));
    assert!(!has(&window, "/tail/remove"));
    let work = window.rt.state.accounts.iter().find(|it| it.own).unwrap().id.clone();
    window.click(&format!("/all/{work}"));
    window.settle();
    assert!(has(&window, "/about/rows/status") && has(&window, "/about/rows/name"));
    assert!(has(&window, "/login/rows/account/acts/sign-in") && has(&window, "/tail/remove"));
    // A model leaves the choice with its switch.
    let models = window.rt.state.accounts.iter().find(|it| it.id == work).unwrap().models.clone();
    window.click(&format!("/model-{work}-{}/choice", models[0].id));
    let now = window.rt.state.accounts.iter().find(|it| it.id == work).unwrap();
    assert!(crate::agents::models::is_hidden(&window.rt.state, now, &models[0]));
}

#[test]
fn settings_are_sorted_by_kind_and_put_back_to_the_usual() {
    // Its text is larger, so it takes a wide window to have the list beside the page.
    let mut window = Window::sized((1900.0, 1400.0), |app| *app = scene("settings-changed"));
    window.settle();
    // The pages stand by their kind, and only room tells the kinds apart.
    let top = |window: &Window, key: &str| window.rect(key, |it| it.path.ends_with(&format!("/{key}")))[1];
    let order = [
        "group-General/Appearance",
        "group-Agents/Agents",
        "group-Code/Projects",
        "group-Code/SourceControl",
        "group-Connections/Environments",
        "group-Program/About",
    ];
    let places: Vec<_> = order.iter().map(|it| top(&window, it)).collect();
    assert!(places.windows(2).all(|it| it[0] < it[1]), "{places:?}");
    let apart = |one: usize| places[one + 1] - places[one];
    assert!(apart(1) > apart(2), "{places:?}");

    window.rt.update(|app, _| app.folds.interface = true);
    window.settle();

    // Only what differs from the usual offers to be put back.
    let offered = |window: &Window, line: &str| {
        window
            .rt
            .elements()
            .iter()
            .any(|it| !it.exiting && it.path.ends_with(&format!("/{line}/about/named/reset")))
    };
    assert!(offered(&window, "size") && offered(&window, "chat-width") && offered(&window, "more/slides"));
    assert!(!offered(&window, "brightness") && !offered(&window, "ligatures"));
    window.click("/size/about/named/reset");
    window.click("/more/slides/about/named/reset");
    window.settle();
    let settings = window.rt.state.settings;
    assert_eq!((settings.size, settings.slides, settings.chat_width), (100, 0, ChatWidth::Wide));
    assert!(!offered(&window, "size") && offered(&window, "chat-width"));
}

#[test]
fn the_computer_says_what_it_brings_along() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.rt.state.show_page(Page::SourceControl);
        window.until(|app| app.forges.known.is_some());
        window.settle();
        // The tests themselves need Git.
        let git = window.rt.state.forges.known.clone().unwrap().0.unwrap();
        assert!(window.shows("Git") && window.shows(&git));
        window.rt.update(|app, _| app.page = None);
        window.settle();
        window.rt.update(|app, _| app.show_page(Page::Environments));
        window.settle();
        assert_eq!(window.rt.state.page, Some(Page::Environments));
        assert!(window.shows(texts().connected));
        window.rt.update(|app, _| app.show_page(Page::Access));
        window.until(|app| app.machine.known.is_some());
        window.settle();
        let status = window.rt.state.machine.known.clone().unwrap();
        let version = window.rt.elements().into_iter().filter_map(|it| it.text);
        assert!(version.into_iter().any(|it| it.starts_with(&status.version)));
    });
}

#[test]
fn the_smallest_window_shows_every_choice_of_the_settings_whole() {
    let inside = |width: f32, it: [f32; 4]| it[0] >= 0.0 && it[0] + it[2] <= width;
    // The themes: fewer in a row, none over another.
    for (width, in_a_row) in [(crate::settings::SMALLEST.0, 2), (1280.0, 2), (1700.0, 4)] {
        let mut window = Window::sized((width, 1500.0), |app| *app = scene("windows-settings"));
        window.settle();
        let tile = |name: &str| window.rect(name, |it| it.path.ends_with(&format!("/pictures/row-0/{name}")));
        let names = Named::ALL.map(|it| format!("{it:?}"));
        let row: Vec<[f32; 4]> = names
            .iter()
            .map(String::as_str)
            .filter(|name| {
                window.rt.elements().iter().any(|it| it.path.ends_with(&format!("/pictures/row-0/{name}")))
            })
            .map(tile)
            .collect();
        assert_eq!(row.len(), in_a_row, "{width}");
        assert!(row.windows(2).all(|it| it[1][0] >= it[0][0] + it[0][2]), "{width}: {row:?}");
        assert!(row.iter().all(|it| inside(width, *it)), "{width}: {row:?}");
    }
}

#[test]
fn settings_are_found_by_their_name() {
    let mut window = Window::sized((1280.0, 500.0), |app| {
        *app = scene("settings");
        app.page_list = true;
    });
    window.settle();
    window.click("/search/text/settings-search");
    window.press(Key::Text(texts().warn_builds.to_lowercase()));
    window.settle();
    window.press(Key::Enter);
    window.settle();
    assert_eq!(window.rt.state.page, Some(Page::Storage));
    let [_, y, _, height] = window.rect("the line", |it| it.path.ends_with("/warnings/rows/most-builds"));
    assert!(y >= 0.0 && y + height <= 500.0, "it is at {y}");
    assert!(window.rt.state.page_search.text.is_empty());
    window.press(Key::Text("/".into()));
    window.press(Key::Text("x".into()));
    assert_eq!(window.rt.state.page_search.text, "x");
    window.press(Key::Escape);
    assert!(window.rt.state.page.is_some() && window.rt.state.page_search.text.is_empty());
    // One can go on writing there.
    window.press(Key::Text("y".into()));
    assert_eq!(window.rt.state.page_search.text, "y");
    window.press(Key::Escape);
    window.press(Key::Escape);
    assert_eq!(window.rt.state.page, None);
}

#[test]
fn settings_are_found_by_other_words_and_light_up() {
    let mut window = Window::sized((1280.0, 700.0), |app| {
        *app = scene("settings");
        app.page_list = true;
    });
    window.settle();
    window.click("/search/text/settings-search");
    let first = |window: &Window| {
        let hit = window.rt.elements().into_iter().find(|it| it.path.ends_with("/hit-0"));
        hit.and_then(|it| it.label.map(|it| it.to_string())).unwrap_or_default()
    };
    // What has it in its name comes before what is only on the page of that name.
    window.press(Key::Text(texts().thread_rows.to_lowercase()));
    window.settle();
    assert_eq!(first(&window), texts().thread_rows);
    for (word, name) in [("caffeinate", texts().stays_awake), ("ruhezustand", texts().stays_awake)] {
        window.press(Key::Escape);
        window.press(Key::Text(word.into()));
        window.settle();
        assert_eq!(first(&window), name, "{word}");
    }
    window.press(Key::Enter);
    window.settle();
    assert_eq!(window.rt.state.page, Some(Page::Threads));
    let line = "/background/rows/awake";
    let focused =
        |window: &Window| window.rt.elements().iter().any(|it| it.focused && it.path.ends_with(line));
    let lit =
        |window: &Window| window.rt.elements().iter().any(|it| it.path.ends_with(&format!("{line}/light")));
    assert!(focused(&window) && lit(&window));
    // From there Tab goes on to its switch, and the light is gone.
    window.press(Key::Tab);
    window.settle();
    assert!(!lit(&window));
    let switch = |it: &ElementInfo| it.focused && it.path.contains(&format!("{line}/"));
    assert!(window.rt.elements().iter().any(switch));
}

#[test]
fn what_the_search_of_the_settings_finds_is_set_right_there() {
    // Beside the list of the pages, and in its place where there is no room for both.
    for wide in [1500.0, 900.0] {
        let mut window = Window::sized((wide, 700.0), |app| {
            *app = scene("settings");
            app.page_list = true;
        });
        window.settle();
        window.click("/search/text/settings-search");
        window.press(Key::Text(texts().asks_archive.to_lowercase()));
        window.settle();
        let heading = |it: &ElementInfo| it.path.ends_with("/on-General/head/page");
        let label = format!("{}, 1", Page::General.name(texts()));
        let named = |it: &ElementInfo| heading(it) && it.label.as_deref() == Some(&*label);
        assert!(window.rt.elements().iter().any(named), "{wide}");
        let before = window.rt.state.settings.sure.archive;
        let switch = |it: &ElementInfo| {
            it.path.contains("/hit-0/") && it.path.contains("/choice") && it.role == "switch"
        };
        window.press_on("the switch", switch);
        window.settle();
        assert_ne!(window.rt.state.settings.sure.archive, before, "{wide}");
        // One is still in the search, and goes on writing with the key for it.
        window.press(Key::Text("/".into()));
        window.press(Key::Text("s".into()));
        window.settle();
        assert_eq!(window.rt.state.page_search.text, format!("{}s", texts().asks_archive.to_lowercase()));
        window.press(Key::Backspace);
        window.settle();
        window.press_on("the page", heading);
        window.settle();
        let app = &window.rt.state;
        assert!(app.page == Some(Page::General) && !app.page_list && app.page_search.text.is_empty());
    }
}

#[test]
fn restoring_the_settings_names_what_goes_and_asks_the_daemon_too() {
    with_daemon(|profile| {
        let mut window = Window::connected(profile);
        window.rt.update(|app, _| {
            app.show_page(Page::General);
            app.ask_writing();
        });
        window.until(|app| app.writing.is_some());
        window.settle();
        let awake = !Terms::default().awake;
        window.rt.update(|app, _| {
            app.settings.sure.archive = !app.settings.sure.archive;
            app.change_terms(|it| it.awake = awake);
            let short = app.writing.as_ref().unwrap().writer.clone().unwrap_or(Chosen {
                account: "scripted".into(),
                model: "small".into(),
                effort: None,
                extras: Default::default(),
            });
            app.set_writing(|it| it.writer = Some(short));
        });
        window.until(|app| app.state.terms.awake == awake);
        window.settle();
        window.click("/restore");
        window.settle();
        let texts = texts();
        // The tests may speak a language of their own.
        let spoken = (window.rt.state.settings.language != Language::System).then_some(texts.any_language);
        let names = [texts.asks_archive, texts.stays_awake, texts.writer_model];
        let names = spoken.into_iter().chain(names).collect::<Vec<_>>().join(", ");
        assert!(window.shows(&texts.restore_settings_why.replacen("{}", &names, 1)));
        window.click("/buttons/act");
        // Each kind of setting comes back from the daemon by itself.
        window.until(|app| app.state.terms == Terms::default() && !app.has_changed_settings());
    });
}

#[test]
fn every_line_the_search_of_the_settings_leads_to_exists() {
    for page in Page::ALL.into_iter().chain([Page::Licenses]) {
        let window = Window::sized((1280.0, 6000.0), |app| {
            // The daemon has said everything that some of the lines wait for.
            *app = scene("environments");
            app.writing_known(Default::default());
            app.show_page(page);
            app.forges.known = scene("source-control").forges.known;
            app.services.list = Some(Vec::new());
            app.agents.care.upkeep = Some(Default::default());
            demo::voice::give(app);
            for (_, line) in crate::settings::leads(app, texts()).iter().filter(|it| it.0 == page) {
                app.unfold_setting(line);
            }
        });
        let elements = window.rt.elements();
        for (_, line) in crate::settings::leads(&window.rt.state, texts()).iter().filter(|it| it.0 == page) {
            let there = elements.iter().any(|it| it.path.ends_with(&format!("/{line}")));
            assert!(there, "{page:?} has no {line}");
        }
    }
}

#[test]
fn a_hidden_model_is_not_offered_unless_it_is_in_use() {
    let window = |hidden: &'static [&str]| {
        let mut window = Window::new(|app| {
            *app = scene("picker");
            app.hidden = hidden.iter().map(|it| ("claude".to_owned(), (*it).to_owned())).collect();
        });
        window.settle();
        window
    };
    assert!(window(&[]).shows("Haiku 5.5"));
    // The first one is what is used until the user chooses.
    let window = window(&["opus 5.5", "haiku 5.5"]);
    assert!(!window.shows("Haiku 5.5") && window.shows("Sonnet 5.5") && window.shows("Opus 5.5"));
}

#[test]
fn words_are_found_in_the_conversation_also_where_it_is_folded() {
    let mut window = Window::new(|app| *app = scene("conversation"));
    window.command('f');
    window.settle();
    window.press(Key::Text("buffer".into()));
    window.settle();
    // The answer at the end comes first, then what is further up.
    assert!(window.shows("2 / 2") && !window.shows("The writer buffers"));
    // The words are marked where they stand, not what holds them.
    let marks =
        |window: &Window| window.rt.elements().iter().filter(|it| !it.exiting && it.role == "mark").count();
    assert!(marks(&window) >= 1);
    window.press(Key::Enter);
    window.settle();
    assert!(window.shows("1 / 2") && window.shows("The writer buffers"));
    window.press(Key::Text("xyz".into()));
    window.settle();
    assert!(window.shows(texts().nothing_found));
    window.press(Key::Escape);
    window.settle();
    assert!(!window.shows(texts().nothing_found));
    assert_eq!(marks(&window), 0);
}

#[test]
fn a_skill_goes_into_the_message() {
    let mut window = Window::new(|app| *app = scene("slash"));
    let written = |window: &Window| window.rt.state.written_text();
    window.click("/line/text/input");
    window.press(Key::Text("review".into()));
    window.press(Key::Enter);
    assert_eq!(written(&window), "$code-review ");
    window.press(Key::Text("main".into()));
    assert_eq!(written(&window), "$code-review main");
}

#[test]
fn the_next_message_is_written_without_a_click() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("say one");
        window.until(|app| app.state.turns.values().any(|it| it.state == TurnState::Finished));
        window.press(Key::Text("say two".into()));
        assert_eq!(window.rt.state.draft().text, "say two");
        window.press(Key::Enter);
        window.press(Key::Text("three".into()));
        assert_eq!(window.rt.state.draft().text, "three");
    });
}

#[test]
fn tab_takes_the_suggested_step_over() {
    let texts = Texts::of(None);
    let mut window = Window::new(|app| *app = scene("next-step"));
    assert_eq!(window.rt.state.next_step(texts), Some(texts.next_commit_and_open));
    window.click("/line/text/input");
    window.press(Key::Tab);
    assert!(!window.rt.state.draft().text.is_empty());
    assert_eq!(window.rt.state.next_step(texts), None, "something is written");
    window.press(Key::Text("!".into()));
    assert!(window.rt.state.draft().text.ends_with('!'));

    let app = &mut window.rt.state;
    app.draft_mut().replace_text("");
    if let Some(leaving) = &mut app.leaving {
        leaving.found.uncommitted = false;
    }
    assert_eq!(app.next_step(texts), Some(texts.next_push_and_open));
    app.leaving = None;
    assert_eq!(app.next_step(texts), None);
    app.leaving = scene("next-step").leaving;
    app.settings.suggests = false;
    assert_eq!(app.next_step(texts), None);
}

#[test]
fn a_new_thread_of_a_project_starts_with_the_agent_chosen_there_last() {
    let mut app = scene("picker");
    let first = app.project().expect("a project is at hand");
    let codex = app.accounts.iter().find(|it| it.id == "codex").unwrap();
    let model = codex.models[0].id.clone();
    app.continue_with("codex");
    assert_eq!(app.account().map(|it| it.id.as_str()), Some("codex"));
    assert_eq!(app.setup().model.as_deref(), Some(model.as_str()));
    // Another project has its own, and coming back brings this one back.
    let other = app.state.projects.keys().copied().find(|it| *it != first).unwrap();
    app.choose_project(Some(other));
    app.continue_with("claude");
    app.new_thread(Some(first));
    assert_eq!(app.account().map(|it| it.id.as_str()), Some("codex"));
    app.new_thread(Some(other));
    assert_eq!(app.account().map(|it| it.id.as_str()), Some("claude"));
}

#[test]
fn an_agent_that_used_up_its_limit_offers_the_others() {
    let mut window = Window::new(|app| *app = scene("used-up"));
    window.settle();
    let texts = texts();
    // What stands between the name and the time.
    let between = texts.limit_reached_until.split("{}").nth(1).unwrap();
    assert!(window.shows(&format!("Claude Code{between}")));
    let with = window.rt.elements().into_iter().filter(|it| it.path.contains("/used-up/acts/with-")).count();
    assert!(with >= 1, "another agent is offered");
    let project = window.rt.state.thread().and_then(|it| it.project);
    window.click("/used-up/acts/with-codex");
    window.settle();
    let app = &window.rt.state;
    assert!(app.open.is_none() && app.project() == project);
    assert_eq!(app.account().map(|it| it.id.as_str()), Some("codex"));
    // Codex has not used up its own, so nothing is offered there.
    assert!(!window.rt.elements().iter().any(|it| it.path.ends_with("/used-up")));
}

#[test]
fn a_thread_that_a_limit_stopped_can_wait_for_it() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let texts = texts();
        window.send("limit 3600000");
        window.until(|app| app.thread().is_some_and(|it| overview::status(app, it) == Status::Limited));
        window.settle();
        assert!(window.shows(texts.limit_stopped) && window.names(texts.resume_at_reset));
        window.click("/stopped/acts/resume");
        window.until(|app| app.thread().is_some_and(|it| it.resumes.is_some_and(|it| it.1)));
        window.settle();
        assert!(window.names(texts.resume_not));
        window.click("/stopped/acts/snooze");
        window.until(|app| app.thread().is_some_and(|it| it.snoozed_until.is_some()));
        window.settle();
        window.click("/stopped/acts/snooze");
        window.until(|app| app.thread().is_some_and(|it| it.snoozed_until.is_none()));
        window.click("/stopped/acts/resume");
        window.until(|app| app.thread().is_some_and(|it| it.resumes.is_some_and(|it| !it.1)));
    });
}

#[test]
fn what_threads_do_by_themselves_is_set_for_every_window() {
    with_daemon(|profile| {
        let mut window = Window::connected(profile);
        window.rt.update(|app, _| app.show_page(Page::Threads));
        window.settle();
        window.click("/limits/rows/resume/choice");
        window.until(|app| app.state.terms.resume);
        window.click("/settling/rows/days/field");
        window.command('a');
        window.press(Key::Text("200".into()));
        window.press(Key::Enter);
        // More than that is not offered.
        window.until(|app| app.state.terms.settle == 90);
        window.click("/settling/rows/idle/choice");
        window.until(|app| app.state.terms.settle == 0);
        window.settle();
        assert!(!window.rt.elements().iter().any(|it| it.path.ends_with("/settling/rows/keep-pulls")));
        let second = Window::connected(profile);
        assert!(second.rt.state.state.terms.resume);
    });
}

#[test]
fn the_choice_of_agents_says_how_close_each_is_to_its_limit() {
    let mut window = Window::new(|app| *app = scene("picker-limits"));
    window.settle();
    let texts = texts();
    let label = |key: &str| {
        let found = window.rt.elements().into_iter().find(|it| it.path.ends_with(&format!("/{key}")));
        found.and_then(|it| it.label).unwrap_or_default()
    };
    let left = |percent: u8| texts.limit_left.replacen("{}", &format!("{percent}{}", texts.percent), 1);
    assert!(label("at-claude").contains(&left(16)), "{}", label("at-claude"));
    assert!(label("at-codex").contains(&left(54)), "{}", label("at-codex"));
}

#[test]
fn lines_are_chosen_along_their_numbers_and_commented_together() {
    let mut window = Window::new(|app| *app = scene("changes"));
    window.settle();
    // "fn main() {" as it was, up to the brace that closes it.
    let number = |window: &Window, row: &str| {
        let end = format!("/{row}/number");
        let [x, y, wide, high] = window.rect(&end, |it| it.path.ends_with(&end));
        (x + wide / 2.0, y + high / 2.0)
    };
    let (x, from) = number(&window, "df1.o3");
    let (_, to) = number(&window, "df1.c6");
    window.rt.pointer_move(x, from);
    window.rt.pointer_down(x, from);
    for y in [from + 30.0, to] {
        window.rt.pointer_move(x, y);
        window.frame();
    }
    window.rt.pointer_up(x, to);
    window.settle();
    window.click("/df1.o5/comment");
    window.settle();
    window.press(Key::Text("Why?".into()));
    window.press(Key::Enter);
    window.press(Key::Text("Tell me.".into()));
    window.rt.key(KeyEvent { key: Key::Enter, mods: Mods { cmd: true, ..Mods::default() } });
    window.settle();
    let comments = window.rt.state.review.comments();
    let [comment] = comments.as_slice() else { panic!("{comments:?}") };
    assert_eq!((comment.from, comment.to, comment.removed), (3, 6, true));
    assert_eq!(comment.text, "Why?\nTell me.");
    assert!(comment.code.starts_with("fn main() {") && comment.code.ends_with('}'));
}

#[test]
fn the_lines_left_out_come_in_steps_or_at_once() {
    let mut window = Window::new(|app| *app = scene("changes"));
    window.settle();
    let words = (texts().unchanged_lines)(13);
    assert!(window.shows(&words) && !window.shows("use std::fs::File;"));
    window.click("/ways/way-0");
    window.settle();
    assert!(!window.shows(&words) && window.shows("use std::fs::File;"));
}

#[test]
fn a_comment_says_when_its_lines_have_changed_since() {
    let texts = texts();
    for (scene_name, changed) in [("comments", false), ("comments-changed", true)] {
        let mut window = Window::new(|app| *app = scene(scene_name));
        window.settle();
        assert_eq!(window.shows(texts.comment_changed), changed, "{scene_name}");
        let sent = window.rt.state.review.message(texts);
        assert_eq!(sent.contains(texts.changed_since), changed, "{sent}");
    }
}

#[test]
fn the_palette_watches_a_pull_request_for_the_agent() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("say done");
        window.until(|app| app.thread().is_some() && app.state.active_turn(app.open.unwrap()).is_none());
        let thread = window.rt.state.open.unwrap();
        // The daemon watches it and says so in the thread, for every window.
        for (words, on) in [(texts().watch_pull, true), (texts().unwatch_pull, false)] {
            assert_eq!(window.rt.state.watches(thread), !on);
            window.command('k');
            window.settle();
            window.press(Key::Text(words.into()));
            window.settle();
            window.press(Key::Enter);
            window.until(|app| app.watches(thread) == on);
        }
    });
}

#[test]
fn the_pull_request_of_the_open_thread_says_its_state_and_checks() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("pull-request"));
    window.frame();
    let pull = |window: &Window| window.rt.elements().into_iter().find(|it| it.path.ends_with("/pull/head"));
    let label = pull(&window).and_then(|it| it.label).expect("the pull request is among the infos");
    let said =
        format!("#42, {}, {}, {}", texts.pull_open, (texts.checks_failed)(1), (texts.checks_passed)(3));
    assert!(label.contains(&said), "{label}");
    assert!(window.rt.elements().iter().any(|it| it.path.ends_with("/state/own-checks-trigger/checks")));
    // What is said about another thread is not shown.
    let open = window.rt.state.open.unwrap();
    let other = *window.rt.state.state.threads.keys().find(|it| **it != open).unwrap();
    let merged = window.rt.state.pull.clone().map(|(_, it)| Pull { state: PullState::Merged, ..it });
    window.rt.update(|app, _| app.pulled(other, merged.clone(), false));
    window.frame();
    assert!(pull(&window).and_then(|it| it.label).is_some_and(|it| it.contains(texts.pull_open)));
    // Once that one is open, its own shows at once as it was last seen, also while the forge cannot be asked.
    let is_merged = |window: &Window| {
        pull(window).and_then(|it| it.label).is_some_and(|it| it.contains(texts.pull_merged))
    };
    window.rt.update(|app, _| app.open(other));
    window.frame();
    assert!(is_merged(&window));
    window.rt.update(|app, _| app.pulled(other, None, false));
    window.frame();
    assert!(is_merged(&window));
    // Without one there is nothing.
    window.rt.update(|app, _| app.pulled(other, None, true));
    window.frame();
    assert!(pull(&window).is_none());
}

#[test]
fn the_palette_opens_the_pull_request_only_where_there_is_one() {
    for (name, offered) in [("pull-request", true), ("windows", false)] {
        let mut window = Window::new(|app| *app = scene(name));
        window.frame();
        window.command('k');
        window.rt.settle_all();
        window.frame();
        window.press(Key::Text("pull request".into()));
        window.frame();
        let open_pull = texts().open_pull;
        let found = window.rt.elements().iter().any(|it| it.text.as_deref() == Some(open_pull));
        assert_eq!(found, offered, "{name}");
    }
}

#[test]
fn the_infos_lead_to_what_fills_the_context_and_from_there_to_the_chat() {
    let mut window = Window::sized((1400.0, 1300.0), |app| {
        *app = scene("context");
        app.toggle_context();
        app.inspected.open = None;
        app.settings.details.set(Detail::Context, true);
    });
    assert!(!window.rt.state.panel.open);
    window.click("/about-context/context");
    assert!(window.rt.state.panel.open && window.rt.state.panel.shown == Tab::Context);
    assert!(window.shows(texts().outside_conversation));
    assert!(!window.shows("release-notes"));

    // A part lists what it is made of, and pressed again it does not.
    window.click("lines/Skills");
    assert!(window.shows("release-notes"));
    window.click("lines/Skills");
    assert!(!window.shows("release-notes"));

    // What was read leads to where it was read, even in a turn that is folded up.
    window.settle();
    window.click("lines/Files");
    window.settle();
    assert_eq!(window.rt.state.inspected.open, Some(Part::Files));
    let read = |it: &&Item| matches!(&it.kind, ItemKind::Tool(it) if it.title == "crates/core/src/decide.rs");
    let item = window.rt.state.chat.items().iter().find(read).unwrap().id.to_string();
    let in_chat = |window: &Window| window.rt.elements().iter().any(|it| it.path.contains(&item));
    assert!(!in_chat(&window));
    window.click("lines/piece-0");
    window.settle();
    assert!(in_chat(&window));

    // The same for one of several steps that are folded into one line.
    let ran = |it: &&Item| matches!(&it.kind, ItemKind::Tool(it) if it.title == "cargo clippy");
    let step = format!("in-{}", window.rt.state.chat.items().iter().find(ran).unwrap().id);
    window.click("lines/Commands");
    window.settle();
    window.click_text("cargo clippy");
    window.settle();
    assert!(window.rt.elements().iter().any(|it| it.path.contains(&step)));

    // Every thread has what is beside it for itself.
    let app = &mut window.rt.state;
    let other = app.state.threads.keys().copied().find(|it| Some(*it) != app.open).unwrap();
    let first = app.open.unwrap();
    app.open(other);
    assert!(!app.panel.open);
    app.open(first);
    assert!(app.panel.open && app.panel.shown == Tab::Context);
    assert_eq!(app.inspected.open, None);
}

#[test]
fn a_changed_file_leads_to_its_change_beside_the_chat() {
    let mut window = Window::new(|app| {
        *app = scene("changed-files");
        app.chat.open_all();
    });
    window.settle();
    window.click("/open-diff");
    let app = &window.rt.state;
    assert!(app.panel.open && app.panel.shown == Tab::Changes);
    // One file is shown among all that the thread changed.
    assert_eq!(app.review.source(), &Source::Thread);
}

#[test]
fn a_branch_that_is_behind_takes_what_the_server_has() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let [root, server, other] = ["project", "server", "other"].map(|it| folder.path().join(it));
        std::fs::create_dir(&root).unwrap();
        git(&root, &["init", "--quiet", "--initial-branch", "main"]);
        git(&root, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
        let [here, there, beside] = [&root, &server, &other].map(|it| it.to_string_lossy().into_owned());
        git(folder.path(), &["clone", "--quiet", "--bare", &here, &there]);
        git(&root, &["remote", "add", "origin", &there]);
        git(&root, &["fetch", "--quiet", "origin"]);
        git(&root, &["branch", "--quiet", "--set-upstream-to", "origin/main"]);
        let mut window = Window::in_project(profile, &root);
        window.send("say done");
        window.until(|app| app.thread().is_some_and(|it| !it.title.is_empty()) && !app.chat.working());
        window.until(|app| app.leaving.as_ref().is_some_and(|it| it.found.upstream.is_some()));
        git(folder.path(), &["clone", "--quiet", &there, &beside]);
        git(&other, &["commit", "--quiet", "--allow-empty", "--message", "second"]);
        git(&other, &["push", "--quiet"]);

        // The row follows what was fetched last.
        git(&root, &["fetch", "--quiet"]);
        window.rt.state.look_at_changes();
        window.until(|app| app.leaving.as_ref().is_some_and(|it| it.found.behind == 1));
        window.rt.update(|app, _| app.take_step(Act::CatchUp));
        window.until(|app| app.leaving.as_ref().is_some_and(|it| !it.busy() && it.found.behind == 0));
        let did = window.rt.state.leaving.as_ref().unwrap().did.clone();
        assert!(matches!(did, Some((Did::CaughtUp { taken: 1, .. }, _))));
        assert_eq!(git(&root, &["log", "-1", "--format=%s"]).trim(), "second");
        assert_eq!(window.rt.state.problem, None);
    });
}

#[test]
fn only_the_servers_the_user_wants_are_offered_to_publish_on() {
    let mut window = Window::new(|app| *app = scene("publish"));
    let app = &mut window.rt.state;
    app.state.repos.offered = Default::default();
    let publishing = |app: &App| app.leaving.as_ref().unwrap().publish.as_ref().unwrap().hosts.clone();
    let all = publishing(app).unwrap();
    assert_eq!(all.len(), 3);
    app.forge_hosts_known(Ok(all));
    let left: Vec<_> = publishing(app).unwrap().into_iter().map(|it| it.kind).collect();
    assert_eq!(left, [crucible_proto::HostKind::Github]);
}

#[test]
fn a_repository_on_no_server_is_published_in_steps() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("publish"));
    window.settle();
    let asked = |window: &Window| {
        let it = window.rt.state.leaving.as_ref().unwrap().publish.as_ref().unwrap();
        (it.chosen.unwrap(), it.name.text.clone(), it.public)
    };
    assert_eq!(asked(&window), (HostKind::Github, "ada/".into(), false));
    window.click("/host-Gitlab");
    window.settle();
    window.click("/buttons/act");
    window.settle();
    window.press(Key::Text("crucible".into()));
    window.settle();
    window.click("/public");
    window.settle();
    assert_eq!(asked(&window), (HostKind::Gitlab, "ada/crucible".into(), true));
    assert!(window.rt.state.leaving.as_ref().unwrap().publish.as_ref().unwrap().is_ready());
    window.press(Key::Escape);
    window.settle();
    assert!(window.rt.state.leaving.as_ref().unwrap().publish.is_none());

    // One that is there already says where.
    let mut window = Window::new(|app| *app = scene("publish-done"));
    window.settle();
    assert!(window.shows(&texts.repository_live.replacen("{}", "main", 1).replacen("{}", "GitHub", 1)));
}

#[test]
fn the_row_for_git_says_what_is_in_the_way() {
    let texts = texts();
    let sized = |name: &'static str| {
        let mut window = Window::sized((1440.0, 900.0), |app| *app = scene(name));
        window.settle();
        window
    };
    let mut window = sized("git-behind");
    assert!(window.names(texts.git_pull));
    window.click("/git-actions-trigger");
    window.settle();
    assert!(window.shows(texts.git_behind));
    assert!(sized("git-apart").names(texts.git_sync));
    assert!(sized("git-detached").shows(texts.git_detached));
}

#[test]
fn the_box_beside_the_chat_leads_to_editor_action_and_commit() {
    let texts = texts();
    let open = |editor| {
        let mut window = Window::sized((1440.0, 900.0), |app| {
            *app = scene("info");
            app.state.turns.clear();
            app.settings.editor = editor;
        });
        window.settle();
        window
    };
    // The editor that was taken last. One that is gone leaves the first that is installed.
    for (last, shown) in
        [(None, "Zed"), (Some(EditorKind::Code), "Visual Studio Code"), (Some(EditorKind::Sublime), "Zed")]
    {
        assert!(open(last).names(&texts.open_with.replace("{}", shown)));
    }

    let mut window = open(None);
    assert!(window.shows("#42") && window.shows("Show the pull request"));
    window.click("/git-actions-trigger");
    window.settle();
    window.click("/rows/commit");
    window.settle();
    assert!(window.shows(texts.commit_changes));
    assert!(window.rt.state.leaving.as_ref().is_some_and(|it| it.commit.is_some()));
}

#[test]
fn files_are_named_in_a_message() {
    let mut window = Window::new(|app| *app = scene("mention"));
    window.settle();
    let offered = |window: &Window| {
        let line = |it: &&ElementInfo| it.role == "option" && it.path.contains("/menu/");
        window.rt.elements().iter().filter(line).filter_map(|it| it.label.clone()).collect::<Vec<_>>()
    };
    let found = ["src/log/", "docs/log.md", "src/log/mod.rs", "src/log/tests.rs", "src/log/writer.rs"];
    assert_eq!(offered(&window), found, "not the one outside of that folder");
    window.click("/line/text/input");
    window.rt.state.draft_mut().set_caret("Warum leert @log".len());
    window.press(Key::Text("/w".into()));
    window.settle();
    assert_eq!(offered(&window), ["src/log/writer.rs"]);
    window.press(Key::Enter);
    window.settle();
    assert_eq!(window.rt.state.written_text(), "Warum leert @src/log/writer.rs ");
    assert!(offered(&window).is_empty());

    // Escape leaves the word as it is, and the next sign offers files again.
    window.press(Key::Text("@".into()));
    window.settle();
    assert_eq!(offered(&window).len(), 5);
    window.press(Key::Down);
    window.press(Key::Escape);
    window.settle();
    assert!(offered(&window).is_empty());
    for typed in [" ", "@", "main"] {
        window.press(Key::Text(typed.into()));
    }
    window.settle();
    window.click("/menu/lines/offer-0");
    assert!(window.rt.state.written_text().ends_with(" @src/main.rs "));
}

#[test]
fn skills_and_pull_requests_are_named_in_the_middle_of_a_message() {
    let mut window = Window::new(|app| *app = scene("harbor-commands"));
    let offered = |window: &mut Window| {
        window.settle();
        let line = |it: &&ElementInfo| it.role == "option" && it.path.contains("/menu/");
        window.rt.elements().iter().filter(line).filter_map(|it| it.label.clone()).collect::<Vec<_>>()
    };
    let write = |window: &mut Window, text: &str| {
        window.rt.state.draft_mut().replace_text("");
        window.press(Key::Text(text.into()));
    };
    window.click("/line/text/input");
    // Commands open a message, skills go anywhere.
    let all = offered(&mut window);
    assert!(all.contains(&"/review".into()) && all.contains(&"release-notes".into()), "{all:?}");
    write(&mut window, "Then /rel");
    assert_eq!(offered(&mut window), ["release-notes"]);
    write(&mut window, "/re");
    assert_eq!(offered(&mut window)[..2], ["/review", "/security-review"]);
    window.rt.state.settings.skills_in_slash = false;
    write(&mut window, "/re");
    assert!(!offered(&mut window).contains(&"release-notes".into()));

    write(&mut window, "Look with $contr");
    assert_eq!(offered(&mut window), ["check-contrast"]);
    window.press(Key::Tab);
    assert_eq!(window.rt.state.written_text(), "Look with $check-contrast ");
    window.press(Key::Text("at #sett".into()));
    assert_eq!(offered(&mut window), ["#42"]);
    window.press(Key::Enter);
    assert_eq!(window.rt.state.written_text(), "Look with $check-contrast at #42 ");
    assert!(offered(&mut window).is_empty());

    // What fits nothing is said, and Enter belongs to the message again.
    window.press(Key::Text("$nothing".into()));
    window.settle();
    assert!(window.shows(texts().no_skill));
    // The arrows go around.
    write(&mut window, "$");
    window.press(Key::Up);
    window.press(Key::Enter);
    assert_eq!(window.rt.state.written_text(), "$release-notes ");
}

/// All the agent said in the open thread. The scripted one also reads out what the app tells it.
fn answers(app: &App) -> Vec<String> {
    let said = app.chat.items().iter().filter_map(|it| match &it.kind {
        ItemKind::Text { text } => Some(text.clone()),
        _ => None,
    });
    said.collect()
}

#[test]
fn a_conversation_goes_back_to_a_message_and_forks_there() {
    with_daemon(|profile| {
        let mut window = Window::connected(profile);
        window.until(|app| !app.accounts.is_empty());
        window.rt.update(|app, _| app.free = true);
        window.settle();
        for text in ["say first answer", "say second answer"] {
            window.send(text);
            window
                .until(|app| app.open.is_some() && app.chat.answer().as_deref() == text.strip_prefix("say "));
        }
        window.settle();
        let reads = |window: &Window, words: &str| {
            let said = |it: &ElementInfo| it.text.as_deref().is_some_and(|it| it.contains(words));
            window.rt.elements().iter().any(|it| !it.exiting && it.path.contains("/transcript/") && said(it))
        };
        let first = window.rt.state.open.unwrap();
        let said = window.rt.state.chat.items();
        let last = said.iter().rfind(|it| matches!(it.kind, ItemKind::User { .. })).unwrap().clone();
        let icon = |key: &str| format!("/{}/#0/about/tools/{key}", last.id);

        // What is taken back leaves the chat, and its words are there to be changed.
        window.click(&icon("rewind"));
        window.until(|app| app.rewound() == Some(last.turn));
        window.settle();
        assert!(reads(&window, "first answer") && !reads(&window, "second answer"));
        assert_eq!(window.rt.state.draft().text, "say second answer");
        assert!(window.shows(&(texts().taken_back)(1)));
        window.click("/rewound/acts/bring-back");
        window.until(|app| app.rewound().is_none());
        window.settle();
        assert!(reads(&window, "second answer") && window.rt.state.draft().text.is_empty());

        // A message sent there takes the place of what was taken back.
        window.click(&icon("rewind"));
        window.until(|app| app.rewound().is_some());
        window.rt.update(|app, _| *app.draft_mut() = TextEdit::new("from"));
        window.rt.state.send();
        window
            .until(|app| !app.chat.working() && answers(app).iter().any(|it| it == "after say first answer"));
        window.settle();
        assert!(window.rt.state.rewound().is_none() && !reads(&window, "second answer"));

        // Another thread goes on from the first answer, and this one stays as it is.
        let said = window.rt.state.chat.items();
        let answered = said.iter().find(|it| matches!(it.kind, ItemKind::Text { .. })).unwrap().id;
        window.click(&format!("/{answered}/#0/about/tools/fork"));
        window.until(|app| app.open != Some(first) && app.chat.answer().as_deref() == Some("first answer"));
        assert_eq!(window.rt.state.draft().text, "");
        assert_eq!(window.rt.state.thread().unwrap().title, "say first answer (2)");
        assert!(window.rt.state.state.threads.contains_key(&first) && window.rt.state.problem.is_none());

        // Once something is finished there, the first one can be told about it.
        window.rt.state.merge_back();
        assert_ne!(window.rt.state.open, Some(first), "there is nothing to tell yet");
        window.send("say third answer");
        window.until(App::can_merge_back);
        window.settle();
        window.click("/merge-back");
        window.until(|app| app.open == Some(first) && app.thread().is_some_and(|it| !it.merged.is_empty()));
        window.settle();
        assert!(window.shows(&texts().merged_back.replacen("{}", "say first answer (2)", 1)));
        window.send("say fourth answer");
        window.until(|app| app.thread().is_some_and(|it| it.merged.is_empty()));
        assert!(window.rt.state.problem.is_none());
    });
}

#[test]
fn files_from_before_a_message_go_along_with_the_conversation() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let idea = folder.path().join("idea");
        git(folder.path(), &["init", "--quiet", "--initial-branch", "main"]);
        git(folder.path(), &["commit", "--quiet", "--allow-empty", "--message", "first"]);
        std::fs::write(&idea, "one").unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.until(|app| app.repository().is_some() && !app.accounts.is_empty());
        for text in ["say done", "say again"] {
            window.send(text);
            window
                .until(|app| app.open.is_some() && app.chat.answer().as_deref() == text.strip_prefix("say "));
        }
        let first = window.rt.state.open.unwrap();
        let turn = *window.rt.state.chat.asked().last().unwrap();
        std::fs::write(&idea, "two").unwrap();
        window.until(App::can_branch_off);
        window.rt.state.go_back(turn);
        window.until(|app| app.open != Some(first) && app.chat.answer().as_deref() == Some("done"));
        assert_eq!(window.rt.state.draft().text, "say again");
        window.rt.state.send();
        window.until(|app| !app.chat.working() && answers(app).iter().any(|it| it == "again"));
        let thread = window.rt.state.thread().unwrap().clone();
        assert_eq!(thread.origin, Some(Origin { thread: first, turn }));
        assert_eq!(std::fs::read_to_string(Path::new(&thread.workdir).join("idea")).unwrap(), "one");
        assert_eq!(std::fs::read_to_string(&idea).unwrap(), "two");
    });
}

#[test]
fn a_branch_goes_from_its_commits_to_a_merged_pull_request() {
    let texts = texts();
    let has = |window: &Window, end: &str| window.rt.elements().iter().any(|it| it.path.ends_with(end));
    let mut window = Window::new(|app| *app = scene("pull-next"));
    window.settle();
    assert!(window.names(texts.create_pull));
    window.rt.update(App::start_pull);
    window.settle();
    let title = |app: &App| app.leaving.as_ref()?.pull.as_ref().map(|it| it.title.text.clone());
    let only = window.rt.state.leaving.as_ref().unwrap().found.beyond[0].title.clone();
    assert_eq!(title(&window.rt.state), Some(only), "a single commit says what it is about");
    window.press(Key::Text("Fix: ".into()));
    assert!(title(&window.rt.state).unwrap().contains("Fix: "), "the title has the keyboard");
    window.click("/buttons/cancel");
    window.settle();
    assert_eq!(title(&window.rt.state), None);

    // A branch started for an issue closes it, which links them on the forge.
    window.rt.update(|app, _| {
        let thread = app.open.unwrap();
        app.state.threads.get_mut(&thread).unwrap().branch = Some("crucible/issue-7-crash-a1b2c3".into());
    });
    window.rt.update(App::start_pull);
    window.settle();
    let body = window.rt.state.leaving.as_ref().unwrap().pull.as_ref().unwrap().body.text.clone();
    assert_eq!(body, "Closes #7");
    window.click("/buttons/cancel");
    window.settle();

    // Nobody is asked to open one that the forge would not take, or that names an agent as an author.
    window.rt.update(|app, _| app.no_pull = None);
    window.rt.update(App::start_pull);
    assert_eq!(title(&window.rt.state), None);
    window.rt.update(|app, _| {
        app.no_pull = app.open;
        app.leaving.as_mut().unwrap().found.beyond[0].credits_agent = true;
    });
    window.rt.update(App::start_pull);
    assert_eq!(title(&window.rt.state), None);

    // An open one is merged after a question, a draft is made ready first.
    let mut window = Window::new(|app| *app = scene("pull-waiting"));
    window.rt.update(|app, _| app.start_merge());
    window.settle();
    assert!(window.shows(&(texts.checks_failed)(1)) && window.shows(texts.merge_squash));
    assert!(window.shows(texts.merge_anyway), "a failed check makes it the unusual way");
    window.click_text(texts.merge_rebase);
    window.settle();
    assert_eq!(window.rt.state.leaving.as_ref().unwrap().merging, Some(Merging::Rebase));
    let thread = window.rt.state.open.unwrap();
    let (_, pull) = window.rt.state.pull.clone().unwrap();
    let merged = Pull { state: PullState::Merged, ..pull.clone() };
    window.rt.update(|app, _| app.acted_on_pull(thread, Ok(Some(merged.clone()))));
    window.settle();
    assert!(!has(&window, "/state/next") && window.rt.state.leaving.as_ref().unwrap().merging.is_none());
    let draft = Pull { state: PullState::Draft, ..pull };
    window.rt.update(|app, _| app.pulled(thread, Some(draft.clone()), false));
    window.settle();
    assert!(window.shows(texts.make_ready) && has(&window, "/state/next"));
}

#[test]
fn the_runs_of_workflows_show_their_jobs_and_a_failed_one_goes_to_an_agent() {
    let texts = texts();
    let mut window = Window::sized((1280.0, 1400.0), |app| *app = scene("runs"));
    window.settle();
    // A failed run can start its failed jobs again, a running one can only be cancelled.
    assert!(
        window.shows(texts.rerun_failed) && window.shows(texts.rerun_all) && !window.shows(texts.cancel_run)
    );
    // A step that passed in a job that failed says nothing new.
    assert!(window.shows("Upload the logs") && !window.shows("Checkout"));
    // Without a link to the daemon nothing goes out.
    window.click("/run-103/detail/actions/rerun-failed");
    window.settle();
    assert!(window.rt.state.runs.acted.is_none());
    window.rt.update(|app, _| {
        app.runs.acted = Some(crate::runs::Acted { run: 103, act: RunAct::RerunFailed, done: None })
    });
    let project = window.rt.state.project().unwrap();
    window.rt.update(|app, _| app.acted_on_run(project, 103, Ok(())));
    window.settle();
    assert!(window.shows(texts.run_started_again));

    window.click("/found/buttons/fix");
    window.settle();
    let draft = window.rt.state.draft().text.clone();
    let asked = texts.fix_job.replacen("{}", "Daemon and CLI (windows-latest)", 1).replacen("{}", "CI", 1);
    assert!(draft.starts_with(&asked), "{draft}");
    assert!(draft.contains("exit code 101"));

    let mut window = Window::sized((1280.0, 1400.0), |app| *app = scene("runs"));
    window.settle();
    window.click("/run-104/line");
    window.settle();
    assert!(window.rt.state.runs.open == Some(104) && window.shows(texts.cancel_run));
}

#[test]
fn a_branch_that_github_guards_is_named_before_anything_is_committed() {
    let texts = texts();
    let mut window = Window::sized((1200.0, 800.0), |app| *app = scene("commit-guarded"));
    window.settle();
    assert!(window.shows(&texts.guarded_pulls_only.replacen("{}", "main", 1)));
    window.rt.update(|app, _| {
        if let Some(leaving) = &mut app.leaving {
            leaving.found.guarded = Some(Guard { pulls_only: false });
        }
    });
    window.settle();
    assert!(window.shows(&texts.guarded_protected.replacen("{}", "main", 1)));
    window.rt.update(|app, _| {
        if let Some(leaving) = &mut app.leaving {
            leaving.found.guarded = None;
        }
    });
    window.settle();
    assert!(!window.shows(&texts.guarded_protected.replacen("{}", "main", 1)));
}

#[test]
fn the_gallery_shows_every_part_of_the_kit() {
    let mut window = Window::sized((1100.0, 1200.0), |app| *app = scene("gallery"));
    window.settle();
    let parts = ["buttons", "chips", "surfaces", "progress", "files", "steps", "blocks"];
    for part in parts {
        assert!(
            window.rt.elements().iter().any(|it| it.path.ends_with(&format!("/gallery/parts/{part}"))),
            "{part}"
        );
    }
    assert!(window.shows("Thinking") && window.shows("placeholder"));
}

#[test]
fn a_thread_is_handed_over_in_steps_and_given_back_when_the_other_side_refuses() {
    let mut window = Window::sized((1200.0, 900.0), |app| *app = scene("hand-over"));
    window.settle();
    let thread = window.rt.state.handing.as_ref().expect("asked").thread;
    // The only computer, project and account there are chosen already.
    window.click("/act");
    window.settle();
    assert!(matches!(window.rt.state.handing.as_ref().unwrap().step, crate::handing::Step::Packing));
    let parcel = crucible_proto::Parcel {
        handover: window.rt.state.handing.as_ref().unwrap().id,
        thread,
        title: "t".into(),
        remote: None,
        branch: Some("crucible/t".into()),
        from: None,
        base: String::new(),
        head: String::new(),
        bundle: crucible_proto::Blob(Vec::new()),
        patch: crucible_proto::Blob(Vec::new()),
        commits: 1,
        files: vec!["src/lib.rs".into()],
        sum: String::new(),
        story: "User: hi".into(),
        model: None,
        effort: None,
        extras: Default::default(),
    };
    window.rt.update(|app, _| app.hear(News::Hand(Ok(crucible_proto::Reply::Parcel(Box::new(parcel))))));
    window.settle();
    assert!(window.shows("src/lib.rs") && window.shows("User: hi"));
    window.click("/act");
    window.settle();
    assert!(matches!(window.rt.state.handing.as_ref().unwrap().step, crate::handing::Step::Taking));
    let refused = Failure::from(Reason::OtherRepository);
    window.rt.update(|app, _| app.hear(News::Hand(Err(refused))));
    window.settle();
    assert!(window.shows(texts().because_other_repository));
    window.click("/cancel");
    window.settle();
    assert!(window.rt.state.handing.is_none());
}

#[test]
fn a_thread_that_went_elsewhere_is_only_read_here() {
    let mut window = Window::sized((1200.0, 900.0), |app| *app = scene("handed-away"));
    window.settle();
    assert!(window.shows(&texts().goes_on_at.replacen("{}", "anna@server", 1)));
    let thread = window.rt.state.open.unwrap();
    assert!(!window.rt.state.can_hand_over(thread));
    window.rt.update(|app, _| app.draft_mut().text = "more".into());
    window.settle();
    assert!(!window.rt.state.can_send());
}

#[test]
fn virtual_machines_are_listed_per_computer_and_only_reverted_after_a_yes() {
    let mut window = Window::sized((1100.0, 2400.0), |app| *app = scene("vms"));
    window.settle();
    assert!(window.shows("builder") && window.shows("windows-11") && window.shows(texts().vm_paused));
    // This computer has no libvirt, so it shows no group.
    assert!(!window.rt.elements().iter().any(|it| it.key.as_deref() == Some("vms-here")));
    let elements = window.rt.elements();
    let revert =
        elements.iter().find(|it| it.path.contains("vm-0-snapshot-0/") && it.path.ends_with("/revert"));
    let revert = revert.expect("a revert button").path.clone();
    window.click(&revert);
    window.settle();
    let asked = window.rt.state.vms.asking.clone().expect("asked first");
    assert_eq!(asked.2, crucible_proto::VmAct::Revert { snapshot: "clean".into() });
    window.rt.update(|app, _| app.vms.asking = None);
    window.settle();
    // A failed order is said below its computer's machines, and what was known stays.
    let server: crate::vms::Home = Some("anna@server".into());
    window.rt.update(|app, _| app.vms.acting = Some((server.clone(), "builder".into())));
    window.rt.update(|app, _| app.hear(News::Vms(server.clone(), Err(Failure::from(Reason::Unknown)), true)));
    window.settle();
    assert!(window.rt.state.vms.acting.is_none() && window.shows("builder"));
    assert!(window.rt.state.vms.failed.is_some());
}

#[test]
fn a_running_machine_is_added_as_a_computer_through_the_one_it_runs_on() {
    let mut window = Window::sized((1100.0, 2400.0), |app| *app = scene("vms"));
    window.settle();
    let elements = window.rt.elements();
    let work = elements
        .iter()
        .filter(|it| it.path.ends_with("/work-on"))
        .map(|it| it.path.clone())
        .collect::<Vec<_>>();
    // Only the one that runs and has an address.
    assert_eq!(work.len(), 1);
    window.click(&work[0]);
    window.settle();
    let said = window.rt.state.others.joining.as_ref().expect("asked for the address").said.text.clone();
    assert_eq!(said, "anna@server,192.168.122.5");
    assert!(crucible_client::ssh::Host::parse(&said).is_some());
}

#[test]
fn the_browser_shows_its_page_beside_the_chat_and_gives_it_that_size() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("browser"));
    window.settle();
    let page = window.rect("page", |it| it.path.ends_with(crate::browser::PAGE));
    let beside = window.rect("beside", |it| it.path.ends_with("/beside"));
    let bar = window.rect("bar", |it| it.path.ends_with("/browser-bar"));
    // Below the bar, and not past the bottom of what is beside the chat.
    assert!(page[1] >= bar[1] + bar[3] - 0.5, "{page:?} {bar:?}");
    assert!(page[1] + page[3] <= beside[1] + beside[3] + 0.5, "{page:?} {beside:?}");
    let (width, height, _) = window.rt.state.browser.size;
    let near = |said: u32, laid: f32| (said as f32 - laid).abs() < 0.6;
    assert!(near(width, page[2]) && near(height, page[3]), "{width} {height} in {page:?}");
    let elements = window.rt.elements();
    let button = |name: &str| {
        let path = format!("/browser-bar/steps/{name}");
        elements.iter().find(|it| it.path.ends_with(&path)).unwrap_or_else(|| panic!("no {name}")).disabled
    };
    // The page came from another, and nothing came after it.
    assert!(!button("back") && button("forward"));
    assert!(window.shows("http://localhost:5173/settings"));
    assert!(window.shows("Writer"));
    // A press on the address takes all of it, so that another can be written at once.
    window.click("/address/written");
    window.settle();
    window.press(Key::Text("localhost:3000".into()));
    assert_eq!(window.rt.state.browser.address.text, "localhost:3000");
    // What was not gone to is given up with the keyboard.
    window.click("/chat");
    window.settle();
    assert!(window.shows("http://localhost:5173/settings"));
    // Agents may not use it, so there is nothing to take over.
    assert!(!window.shows(texts().browser_take_control));
    window.rt.update(|app, _| app.machine.groups_off = Some(Vec::new()));
    window.settle();
    window.click("/browser-control/control");
    window.settle();
    assert!(window.rt.state.browser.controlled && window.shows(texts().browser_held));
}

#[test]
fn a_page_gets_a_size_of_its_own() {
    use crate::browser::{PAGE, View};
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("browser"));
    window.settle();
    window.click("/browser-bar/browser-more-trigger");
    window.settle();
    window.click("/changes/larger");
    window.settle();
    // The menu stays for the next step.
    assert!(window.shows("110 %"));
    window.click("/changes/usual");
    window.click("/devices");
    window.settle();
    assert!(window.shows(texts().browser_responsive));
    window.click("/browser-device-trigger");
    window.settle();
    window.click("/device-0");
    window.settle();
    let points = |window: &Window| (window.rt.state.browser.size.0, window.rt.state.browser.size.1);
    assert_eq!(points(&window), (375, 667));
    // It stands in the middle of its place, no larger than it is, and a press on its corner is on the page's. Its
    // edges have some room below it.
    let place = window.rect("page", |it| it.path.ends_with(PAGE));
    let shown = ((place[3] - 10.0) / 667.0).min(1.0);
    let (x, y) =
        window.rt.state.in_page((place[2] - 375.0 * shown) / 2.0, (place[3] - 10.0 - 667.0 * shown) / 2.0);
    assert!(x.abs() < 0.5 && y.abs() < 0.5, "{x} {y}");
    window.click("/browser-devices/turn");
    window.settle();
    assert_eq!(points(&window), (667, 375));
    // A side that is written counts once it is done. The other follows while the shape is kept.
    window.click("/browser-devices/shape");
    window.click("/width-well/width");
    window.command('a');
    window.press(Key::Text("1334".into()));
    window.settle();
    assert_eq!(points(&window), (667, 375));
    window.press(Key::Enter);
    window.settle();
    assert_eq!(points(&window), (1334, 750));
    window.click("/browser-devices/close");
    window.settle();
    // At twice the size, the page has half the points.
    window.rt.update(|app, _| app.view_browser(View { zoom: 200, ..View::default() }));
    window.settle();
    let place = window.rect("page", |it| it.path.ends_with(PAGE));
    assert_eq!(points(&window).0, (place[2] / 2.0).round() as u32);
}

/// Needs a Chromium: `cargo test -p crucible-desktop -- --ignored a_real_browser`.
#[test]
#[ignore = "starts a Chromium"]
fn a_real_browser_shows_its_page_and_takes_the_pointer_and_the_keys() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.rt.state.browser.start(std::sync::Arc::new(|| {}));
        window.send("hello");
        window.until(|app| app.thread().is_some());
        window.rt.update(|app, tx| app.show_tab(Tab::Browser, tx));
        window.until(|app| app.browser.pixels.size().0 > 0);
        let title = |app: &App| app.browser.live.lock().unwrap().page.title.clone();
        window.rt.update(|app, _| app.browser.address = rune::TextEdit::new(""));
        window.click("/address/written");
        let page = "data:text/html,<title>Ready</title><body style='margin:0;height:100vh' \
                    onmousedown=\"document.title='Pressed'\" onkeydown=\"document.title='Key '+event.key\">";
        window.rt.key(KeyEvent::from(Key::Text(page.into())));
        window.frame();
        window.rt.key(KeyEvent::from(Key::Enter));
        window.until(|app| title(app) == "Ready");
        window.until(|app| app.browser.address.text.starts_with("data:text/html"));
        window.click(&format!("/{}", crate::browser::PAGE));
        window.until(|app| title(app) == "Pressed");
        window.rt.key(KeyEvent::from(Key::Enter));
        window.until(|app| title(app) == "Key Enter");
        // As wide as its place: the window is drawn at one pixel a point.
        let (wide, _) = window.rt.state.browser.pixels.size();
        assert_eq!(wide, window.rt.state.browser.size.0);
        // As a phone in dark colors, then at twice the size: the page sees it.
        let told = "data:text/html,<meta name='viewport' content='width=device-width'><script>const tell = () => document.title = innerWidth + ' ' + \
                    (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light') + ' ' + \
                    navigator.maxTouchPoints; setInterval(tell, 100)</script>";
        window.rt.update(move |app, _| app.browser.send(&BrowserInput::Go { url: told.into() }));
        window.until(|app| title(app).ends_with(" 0"));
        let wide = window.rt.state.browser.size.0;
        let size = crate::browser::size::Size::of(2);
        let phone = crate::browser::View { size, dark: Some(true), zoom: 100 };
        window.rt.update(move |app, _| app.view_browser(phone));
        window.until(|app| title(app) == "390 dark 5");
        let fit = crate::browser::View { size: None, dark: Some(false), zoom: 200 };
        window.rt.update(move |app, _| app.view_browser(fit));
        window.until(|app| title(app).ends_with(" light 0"));
        let seen: u32 = title(&window.rt.state).split(' ').next().unwrap().parse().unwrap();
        assert!(seen.abs_diff(wide / 2) <= 1, "{seen} of {wide}");
        // What the page asks is answered above it, and what the user pastes or copies is on their clipboard.
        let clipboard = rune::clipboard::memory();
        window.rt.use_clipboard(&clipboard);
        clipboard.set_text("pasted");
        let asks = "data:text/html,<title>Asks</title><input autofocus style='position:fixed;inset:0' \
                    oninput=\"document.title = value; setTimeout(() => document.title = prompt('Name?', 'Ada'), 50)\">";
        window.rt.update(move |app, _| app.browser.send(&BrowserInput::Go { url: asks.into() }));
        window.until(|app| title(app) == "Asks");
        window.click(&format!("/{}", crate::browser::PAGE));
        let mac = cfg!(target_os = "macos");
        let mods = Mods { cmd: true, ctrl: !mac, logo: mac, ..Mods::default() };
        window.rt.key(KeyEvent { key: Key::Command('v'), mods });
        window.until(|app| app.browser.live.lock().unwrap().ask.is_some());
        window.rt.update(|app, tx| app.browser_heard(tx));
        window.settle();
        window.command('a');
        window.rt.key(KeyEvent::from(Key::Text("Grace".into())));
        window.settle();
        window.click("/browser-asks/acts/yes");
        window.until(|app| title(app) == "Grace");
        window.click(&format!("/{}", crate::browser::PAGE));
        clipboard.set_text("other");
        window.rt.key(KeyEvent { key: Key::Command('a'), mods });
        window.rt.key(KeyEvent { key: Key::Command('c'), mods });
        window.until(|_| clipboard.text().is_some_and(|it| it.as_str() == "pasted"));
        // As a click on a port of a program opens it: in a new tab, shown at once.
        let opened = "data:text/html,<title>Opened</title>".to_owned();
        window.rt.update(move |app, tx| app.open_in_browser(opened, tx));
        window.until(|app| title(app) == "Opened");
        window.until(|app| app.browser.tabs.len() >= 2);
    });
}

#[test]
fn any_turn_or_commit_is_chosen_and_changes_are_compared_to_any_branch() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("changes-choice"));
    window.settle();
    window.click("/choose-turn");
    window.settle();
    window.click("/turn-13");
    window.settle();
    let source = |window: &Window| window.rt.state.review.source().clone();
    assert!(matches!(source(&window), Source::Turn { number: 13, .. }));
    assert!(window.shows(&texts.turn_number.replacen("{}", "13", 1)));

    window.click("/sources-trigger/#0");
    window.settle();
    window.click("/choose-commit");
    window.settle();
    let place = |window: &Window, end: &str| window.rect(end, |it| it.path.ends_with(end));
    let line = place(&window, "/0a77b21fd4938ce1b65c");
    let link = place(&window, "/page-0a77b21/page");
    // The way to its page is in the line of the commit, at its end.
    assert!(link[1] >= line[1] && link[1] + link[3] <= line[1] + line[3], "{link:?} in {line:?}");
    assert!(link[0] > line[0] + line[2] / 2.0 && link[0] + link[2] <= line[0] + line[2]);
    window.click("/0a77b21fd4938ce1b65c");
    window.settle();
    assert!(matches!(source(&window), Source::Commit(it) if it.title == "Benennt den Schreiber um"));

    window.click("/sources-trigger/#0");
    window.settle();
    window.click("/rows/thread");
    window.settle();
    window.click("/against-trigger/#0");
    window.settle();
    window.press(Key::Text("nex".into()));
    window.settle();
    window.press(Key::Enter);
    window.settle();
    assert_eq!(window.rt.state.against().map(String::as_str), Some("next"));
    assert!(!window.shows(texts.base_remote));
}

#[test]
fn starting_a_server_of_models_pulls_none() {
    let mut window = Window::sized((1280.0, 2000.0), |app| {
        *app = scene("local-models");
        app.machine.local.as_mut().unwrap().as_mut().unwrap().pulling = None;
        app.machine.acting = Some("llama-server".into());
    });
    window.settle();
    assert!(!window.rt.elements().iter().any(|it| it.path.ends_with("/pull/controls/pulling")));
}

#[test]
fn parts_of_a_build_folder_are_chosen_and_deleted_alone() {
    let mut app = scene("storage-parts");
    let whole = app.storage.folders.as_ref().unwrap()[0].path.clone();
    let part = |name: &str| format!("{whole}/{name}");
    let picked = |app: &App| -> Vec<String> {
        app.storage.picked().into_iter().map(|it| it.0.strip_prefix(&whole).unwrap().to_owned()).collect()
    };
    assert_eq!(picked(&app), ["/try"]);
    // The whole stands for all of it, and without one of them the others are left, but none that stays.
    app.storage.choose(&whole);
    assert_eq!(picked(&app), [""]);
    app.storage.choose(&part("try"));
    assert_eq!(picked(&app), ["/alt", "/release"]);
    app.storage.choose(&part("alt"));
    assert_eq!(picked(&app), ["/release"]);

    let free = app.storage.free.unwrap();
    app.storage_cleaned(&part("release"), Ok(()));
    app.storage_cleaned(&part("alt"), Err(Reason::Building.into()));
    let folder = &app.storage.folders.as_ref().unwrap()[0];
    assert_eq!((folder.bytes, folder.parts.len()), (333_400_000_000, 3));
    assert_eq!(folder.parts[0].kept, Some(Reason::Building.into()));
    assert_eq!(app.storage.free, Some(free + 3_000_000_000));
}

#[test]
fn the_days_of_a_rule_are_not_cut_off() {
    let mut window = Window::sized((1280.0, 2000.0), |app| *app = scene("storage"));
    window.settle();
    let elements = window.rt.elements();
    for (field, written) in [("shots-days", "1"), ("states-days", "30")] {
        let field = elements.iter().find(|it| it.path.ends_with(field)).unwrap();
        let digits = rune::text::measure(written, &[], crucible_theme::font::UI, None).0;
        // The kit leaves twelve at each side. With less, larger text loses its end.
        assert!(field.rect[2] >= digits + 24.0, "{}", field.path);
    }
}

#[test]
fn a_measuring_of_the_storage_that_failed_ends_and_can_begin_again() {
    let mut window = Window::sized((1280.0, 2000.0), |app| {
        *app = scene("storage-space");
        app.storage = crate::storage::Storage::default();
    });
    window.settle();
    assert!(window.shows(texts().measuring));
    window
        .rt
        .update(|app, _| app.storage_measured(Err(Failure::new(FailureKind::Conflict, "no such drive"))));
    window.settle();
    assert!(!window.shows(texts().measuring) && window.shows(texts().measure));
}

#[test]
fn a_jump_to_the_tools_of_crucible_unfolds_nothing_of_the_storage() {
    let mut app = scene("settings");
    app.folds.space = false;
    app.unfold_setting("own-tools");
    assert!(!app.folds.space);
    app.unfold_setting("own");
    assert!(app.folds.space);
}

#[test]
fn a_server_that_was_just_added_waits_for_a_check_that_knows_it() {
    use crucible_proto::{McpSign, McpState};
    let mut app = scene("agents");
    let which = ("fresh".to_owned(), None);
    let states = |names: &[&str]| {
        let state = |name: &&str| McpState { name: (*name).into(), project: None, sign: McpSign::Out };
        Ok(Reply::McpStates { states: names.iter().map(state).collect() })
    };
    app.set_up.signs.checking = true;
    app.set_up.signs.next = Some(which.clone());
    app.mcp_signs_said(1, states(&["old"]));
    assert_eq!(app.set_up.signs.next, Some(which), "the check began before it was there");
    app.mcp_signs_said(2, states(&["old", "fresh"]));
    assert_eq!(app.set_up.signs.next, None);
}
