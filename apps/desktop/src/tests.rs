//! The window against a real daemon with a scripted provider, without a display.

#![allow(clippy::unwrap_used)]

mod chat;
mod rows;
mod speed;
mod themes;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crucible_agent::Provider;
use crucible_agent::scripted::Scripted;
use crucible_chat::Part;
use crucible_client::ssh::{Found, Host, Keys, Trouble};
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
use crate::files::EditorKind;
use crate::link::{Link, News};
use crate::notices::{Told, Wanted, Why};
use crate::others::{Reach, Thing};
use crate::overview::{self, Below, Grouping, Only, Shelf, Status};
use crate::project::Listed;
use crate::settings::{Brightness, ChatWidth, Language, Page, Settings};
use crate::shortcuts::Shortcut;
use crate::sorting::Row;
use crate::tabs::Tab;
use crate::usage::{Cause, Measure, Period};
use crate::{demo, window};
use crucible_theme::{Named, size};

const SIZE: (f32, f32) = (1280.0, 820.0);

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

    /// One frame of a screen that shows sixty of them in a second.
    fn frame(&mut self) {
        self.rt.frame(1.0 / 60.0);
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
            // A busy machine needs long to start a shell.
            assert!(start.elapsed() < Duration::from_secs(60), "it took too long, problem: {problem:?}");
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
            assert!(start.elapsed() < Duration::from_secs(20), "no {what} in {:?}", shown());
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

    fn rect(&self, what: &str, found: impl Fn(&ElementInfo) -> bool) -> [f32; 4] {
        let elements = self.rt.elements();
        elements.iter().find(|it| !it.exiting && found(it)).unwrap_or_else(|| panic!("no {what}")).rect
    }

    fn click(&mut self, path: &str) {
        self.press_on(path, |it| it.path.ends_with(path));
    }

    /// Presses the middle of something. A page of the settings may be longer than their window, so it is scrolled
    /// there first.
    fn press_on(&mut self, what: &str, found: impl Fn(&ElementInfo) -> bool) {
        let place = |window: &Self| {
            let elements = window.rt.elements();
            let it = elements.into_iter().find(|it| !it.exiting && found(it));
            let it = it.unwrap_or_else(|| panic!("no {what}"));
            let [x, y, width, height] = it.rect;
            (it.path, x + width / 2.0, y + height / 2.0)
        };
        let (path, mut x, mut y) = place(self);
        let page = self.rt.elements().into_iter().find(|it| {
            !it.exiting && it.path.ends_with("/page") && path.starts_with(&format!("{}/place/", it.path))
        });
        if page.is_some_and(|it| !(it.rect[1]..it.rect[1] + it.rect[3]).contains(&y)) {
            self.rt.update(move |_, tx| tx.scroll_into_view(path));
            self.settle();
            (_, x, y) = place(self);
        }
        self.press_at(x, y);
    }

    /// Opens a list of choices of the settings and takes the one at the given place.
    fn choose(&mut self, setting: &str, at: usize) {
        self.click(&format!("/{setting}-choice-trigger"));
        self.settle();
        self.click(&format!("/{setting}-choice-option-{at}"));
        self.settle();
    }

    fn click_secondary(&mut self, path: &str) {
        let [x, y, width, height] = self.rect(path, |it| it.path.ends_with(path));
        self.rt.pointer_move(x + width / 2.0, y + height / 2.0);
        self.rt.secondary_down(x + width / 2.0, y + height / 2.0);
        self.rt.secondary_up(x + width / 2.0, y + height / 2.0);
        self.settle();
    }

    /// Where a project is set up.
    fn show_project(&mut self, project: ProjectId) {
        self.rt.update(|app, _| app.show_page(Page::Projects));
        self.settle();
        assert!(self.rt.elements().iter().any(|it| it.path.ends_with(&format!("/{project}"))));
    }

    /// An entry of a list that opened.
    fn click_named(&mut self, name: &str) {
        let found = |it: &ElementInfo| it.role == "option" && it.label.as_deref() == Some(name);
        let [x, y, width, height] = self.rect(name, found);
        self.press_at(x + width / 2.0, y + height / 2.0);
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
        assert_eq!(self.rt.state.open, None);
        self.settle();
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
fn scene(name: &str) -> App {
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
        window.click("/yes");
        window.until(|app| app.state.requests.is_empty() && !app.chat.working());
        assert_eq!(window.rt.state.problem, None);

        // Allowed for the session, from the menu beside the buttons.
        window.send("ask make it always");
        window.until(|app| !app.state.requests.is_empty());
        let id = window.rt.state.asked().unwrap().id;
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
fn every_scene_fits_the_smallest_window() {
    // The smallest window follows the size of the text, so the same room is there at each.
    // Words are longer in one language here and in the other one there.
    let ways = [90, 100, 125].map(|size| [Language::German, Language::English].map(|it| (size, it)));
    for (size, language) in ways.into_iter().flatten() {
        for (name, prepare) in demo::SCENES {
            let smallest = Settings { size, ..Settings::default() }.smallest();
            let mut rt = window().headless_runtime(smallest, Env::new(true, 1.0));
            prepare(&mut rt.state);
            rt.state.settings.size = size;
            rt.state.settings.language = language;
            rt.frame(0.0);
            rt.settle_all();
            rt.frame(1.0);
            let elements = rt.elements();
            for key in ["/composer/box", "/controls/send", "/controls/stop", "/yes", "/trust-yes"] {
                for element in elements.iter().filter(|it| it.path.ends_with(key)) {
                    let [x, y, width, height] = element.rect;
                    // The page of a new thread scrolls.
                    let low = y + height > 480.5 && !element.path.contains("/hero/");
                    assert!(
                        x >= 0.0 && y >= 0.0 && x + width <= 720.5 && !low,
                        "{name} at {size} % in {language:?}: {key} reaches out of the window: {:?}",
                        element.rect
                    );
                }
            }
            // Nothing to press lies beside the window, but for what scrolls sideways: code, and the tabs beside the chat.
            let scrolls = |path: &str| path.contains("/scroll-x/") || path.contains("/beside/tabs/list/");
            for element in elements.iter().filter(|it| it.focusable && !it.inert && it.opacity > 0.0) {
                let [x, _, width, _] = element.rect;
                assert!(
                    (x >= -0.5 && x + width <= 720.5) || scrolls(&element.path),
                    "{name} at {size} % in {language:?}: {} reaches out of the window: {:?}",
                    element.path,
                    element.rect
                );
            }
        }
    }
}

#[test]
fn whatever_takes_the_keyboard_has_a_name_in_every_scene() {
    for (name, prepare) in demo::SCENES {
        let mut rt = window().headless_runtime((1280.0, 820.0), Env::new(true, 1.0));
        prepare(&mut rt.state);
        rt.frame(0.0);
        rt.settle_all();
        rt.frame(1.0);
        // A screen reader says the name. Without one it says only "button".
        for element in rt.elements().iter().filter(|it| it.focusable && !it.inert) {
            let named = element.accessible_name.as_deref().is_some_and(|it| !it.trim().is_empty());
            assert!(named, "{name}: {} ({}) has no name", element.path, element.role);
        }
    }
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
fn the_list_is_limited_to_projects_that_are_chosen() {
    let mut window = Window::new(|app| *app = scene("permission"));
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
    assert_eq!((window.rt.state.place(), window.rt.state.scoped().count()), (None, 2));
    assert!(has(&window, format!("/{crucible}/heading")) && has(&window, format!("/{website}/heading")));
    window.press(Key::Escape);
    window.settle();
    assert!(window.rt.state.list.scope.is_none());

    // A thread that is opened from elsewhere is never hidden by the limits.
    window.rt.update(|app, _| app.limit_to(vec![website]));
    window.rt.update(|app, _| app.open(asking.unwrap()));
    window.settle();
    assert_eq!(window.rt.state.scoped().count(), 0);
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
    let mut window = Window::sized((1100.0, 2000.0), |app| *app = scene("agents"));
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
    let mut window = Window::sized((1100.0, 2000.0), |app| *app = scene("agents"));
    window.settle();
    // Only linear waits for a sign-in.
    let buttons = window.rt.elements().into_iter().filter(|it| it.path.ends_with("/sign-in")).count();
    assert_eq!(buttons, 1);
    window.click("/sign-in");
    window.settle();
    let signing = window.rt.state.agents.signing.as_ref().expect("a terminal for signing in");
    assert_eq!((signing.server.as_deref(), signing.claude), (Some("linear"), true));
    assert!(window.shows(texts.server_sign_in_claude));
}

#[test]
fn a_plugin_of_claude_code_is_switched_off_and_on() {
    let texts = texts();
    let mut window = Window::sized((1100.0, 2000.0), |app| *app = scene("agents"));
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
    let mut window = Window::sized((1100.0, 2000.0), |app| *app = scene("environments"));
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
    let mut window = Window::sized((1100.0, 2600.0), |app| *app = scene("environments"));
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

#[test]
fn a_model_is_downloaded_by_its_name() {
    let mut window = Window::sized((1100.0, 2000.0), |app| *app = scene("environments"));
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
    window.click("/rows/pull/controls/pull");
    window.settle();
    assert_eq!(window.rt.state.machine.pull.text, "");
}

#[test]
fn a_model_is_deleted_only_after_a_yes() {
    let mut window = Window::sized((1100.0, 1900.0), |app| *app = scene("environments"));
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
}

#[test]
fn messages_between_agents_are_paused_and_go_on() {
    let texts = texts();
    let mut window = Window::sized((1100.0, 1700.0), |app| *app = scene("environments"));
    assert!(window.shows(texts.agents_talk_detail));
    window.click("/talk/line/switch");
    window.settle();
    assert!(window.rt.state.machine.known.as_ref().unwrap().0.agents_paused);
    assert!(window.shows(texts.agents_paused_detail));
    window.click("/talk/line/switch");
    window.settle();
    assert!(!window.rt.state.machine.known.as_ref().unwrap().0.agents_paused);
}

#[test]
fn the_machine_shows_its_graphics_cards_and_local_models() {
    let texts = texts();
    let window = Window::sized((1100.0, 1700.0), |app| *app = scene("environments"));
    assert!(window.shows("NVIDIA GeForce RTX 4090") && window.shows("ollama.exe"));
    assert!(window.shows(&texts.gpu_memory.replacen("{}", "7.2", 1).replacen("{}", "24.0", 1)));
    assert!(window.shows("qwen2.5-coder:7b") && window.shows(&format!("{} · 100% GPU", texts.model_loaded)));
    // llama-server is installed, in its version.
    let version = window.rt.elements().into_iter().any(|it| it.path.ends_with("llama-server/version"));
    assert!(version && window.shows("b7120"));
}

#[test]
fn an_account_limits_how_many_of_its_subagents_work_at_once() {
    let texts = texts();
    let mut window = Window::sized((1100.0, 2100.0), |app| *app = scene("agents"));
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
fn an_mcp_server_is_set_up_and_removed() {
    let texts = texts();
    let mut window = Window::sized((1100.0, 1400.0), |app| *app = scene("mcp"));
    window.settle();
    assert!(window.shows(texts.mcp_set_servers) && window.shows("npx -y docs-mcp"));
    let names = |window: &Window| {
        window.rt.state.set_up.list.as_ref().unwrap().iter().map(|it| it.name.clone()).collect::<Vec<_>>()
    };
    assert_eq!(names(&window), ["docs", "tracker", "db"]);
    window.rt.update(|app, _| {
        app.set_up.name = rune::TextEdit::new("search");
        app.set_up.command = rune::TextEdit::new(r#"search-mcp --index "C:/my index""#);
        app.set_up.env = rune::TextEdit::new("KEY=v");
    });
    window.settle();
    window.click("/add/rows/go/add");
    window.settle();
    let added = window.rt.state.set_up.list.as_ref().unwrap().last().unwrap().clone();
    assert_eq!((added.name.as_str(), added.command.as_str()), ("search", "search-mcp"));
    assert_eq!(added.args, ["--index", "C:/my index"]);
    assert_eq!((added.env.len(), added.project), (1, None));
    assert!(window.rt.state.set_up.name.text.is_empty());
    let docs =
        window.rect("remove", |it| it.path.contains("/servers/rows/docs-/") && it.path.ends_with("/remove"));
    window.press_at(docs[0] + docs[2] / 2.0, docs[1] + docs[3] / 2.0);
    window.settle();
    assert_eq!(names(&window), ["tracker", "db", "search"]);
}

#[test]
fn a_model_is_put_into_a_class() {
    let texts = texts();
    let mut window = Window::sized((1100.0, 2000.0), |app| *app = scene("agents"));
    window.settle();
    let account = window.rt.state.accounts[0].clone();
    let (first, second) = (account.models[0].id.clone(), account.models[1].id.clone());
    let class_of = |window: &Window, model: &str| {
        let classes = window.rt.state.agents.classes.as_ref().unwrap();
        classes.iter().find(|it| it.account == account.id && it.model == model).map(|it| it.class)
    };
    assert_eq!(class_of(&window, &first), Some(crucible_proto::ModelClass::Strong));
    let row = format!("/model-{}-{}/", account.id, second);
    window.press_on("a class", |it| it.path.contains(&row) && it.text.as_deref() == Some(texts.class_cheap));
    window.settle();
    assert_eq!(class_of(&window, &second), Some(crucible_proto::ModelClass::Cheap));
    let row = format!("/model-{}-{}/", account.id, first);
    window.press_on("no class", |it| it.path.contains(&row) && it.text.as_deref() == Some(texts.class_none));
    window.settle();
    assert_eq!(class_of(&window, &first), None);
}

#[test]
fn an_mcp_server_is_switched_off_for_an_account() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("agents"));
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
    let mut window = Window::new(|app| *app = scene("changes-files"));
    window.settle();
    let letters: Vec<String> = window
        .rt
        .elements()
        .into_iter()
        .filter(|it| it.path.contains("/file-") && it.path.contains("/status"))
        .filter_map(|it| it.text)
        .collect();
    // writer.rs and main.rs were changed, log.rs is new.
    assert_eq!(letters, ["M", "M", "A"]);
    // Each under its folder, with what changed in all of the folder.
    let heads: Vec<String> = window
        .rt
        .elements()
        .into_iter()
        .filter(|it| it.path.contains("/folder-") && it.text.is_some())
        .filter_map(|it| it.text)
        .collect();
    assert_eq!(heads, ["src/log", "+1", "−1", "src", "+3", "−2", "tests", "+7"]);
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
    window.click_text(texts.commits);
    window.settle();
    assert!(!window.rt.state.history.blaming && window.shows(demo::HISTORY[0].1));
}

#[test]
fn the_history_is_limited_to_one_file_and_back() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("history-commit"));
    window.settle();
    let buttons: Vec<_> =
        window.rt.elements().into_iter().filter(|it| it.path.ends_with("/file-history")).collect();
    assert_eq!(buttons.len(), 3, "one for each file of the commit");
    let [x, y, width, height] = buttons[2].rect;
    window.press_at(x + width / 2.0, y + height / 2.0);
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
    assert!(has(&window, "/large/refused") && has(&window, "/large/warned"));
    assert!(window.shows(&format!("{} assets/intro.mp4 (182 MB)", texts.large_refused)));
    // In commits only what GitHub refuses, as nothing else stops the push.
    assert!(window.shows(&format!("{} assets/intro.mp4 (182 MB)", texts.large_in_commits)));
    // Without such files, nothing is said.
    let window = Window::new(|app| *app = scene("commit"));
    assert!(!has(&window, "/large/"));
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
    let shown =
        |window: &Window| mine.iter().filter(|it| window.rt.state.chat.sought() == Some(**it)).count();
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
    assert_eq!(shown(&window), 1);
    let texts = texts();
    window.rt.update(|app, _| app.show_page(Page::Shortcuts));
    window.settle();
    assert!(window.shows(texts.key_next_message) && window.shows(texts.key_previous_message));
}

#[test]
fn the_projects_are_walked_with_the_keyboard() {
    let mut window = Window::new(|app| *app = scene("new"));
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
    let mut window = Window::sized((720.0, 480.0), |app| {
        *app = scene("new");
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
    let mut window = Window::sized((720.0, 480.0), |app| {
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
    let done = titled(&window.rt.state, "Lizenzprüfung in der CI").id;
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
    window.click("/composer/box/write");
    window.frame();
    let field = focused(&window);
    assert!(field.contains("/composer/"), "{field}");
    window.click("/actions/attach");
    window.frame();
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
    let mut window = Window::new(|app| *app = scene("windows-settings"));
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
        if at.contains("/scrolled/pages/") {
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
        ("setup-found", "setup-dialog-dialog", &["/fields", "/buttons"]),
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
fn text_that_goes_on_in_new_lines_is_not_cut_off_at_an_edge() {
    let mut cut = Vec::new();
    let (wide, _) = crate::settings::SMALLEST;
    // In the language with the longer words, and in every scene there is.
    for (name, _) in demo::SCENES {
        let mut window = Window::sized(crate::settings::SMALLEST, |app| {
            *app = scene(name);
            app.settings.language = crate::settings::Language::German;
        });
        for _ in 0..6 {
            window.frame();
        }
        // Laid out wider than what is to be seen of it, or past the edge of the window: it had no width to break at.
        let wider = |it: &&ElementInfo| {
            it.wrap
                && it.visible[2] > 0.5
                && (it.visible[2] < it.rect[2] - 1.0 || it.rect[0] + it.rect[2] > wide + 1.0)
        };
        for it in
            window.rt.elements().iter().filter(|it| it.opacity > 0.01 && it.visible[3] > 0.5).filter(wider)
        {
            cut.push(format!("{name}: {:?}", it.text.as_deref().unwrap_or_default()));
        }
    }
    assert!(cut.is_empty(), "{cut:#?}");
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
fn everything_to_press_has_a_name_to_read_out() {
    use rune::A11yAuditRule::{FocusRoleMismatch, LabelInNameMismatch, SmallTarget};
    // What is left: a control or a picture without a name, and two beside each other with the same one.
    let rules = rune::A11yAuditOptions::new()
        .disable(FocusRoleMismatch)
        .disable(LabelInNameMismatch)
        .disable(SmallTarget);
    let mut found = Vec::new();
    for (name, _) in demo::SCENES {
        let mut window = Window::new(|app| *app = scene(name));
        for _ in 0..6 {
            window.frame();
        }
        for it in window.rt.a11y_audit_with(&rules) {
            found.push(format!("{name}: {} {} {}", it.role, it.key.as_deref().unwrap_or("-"), it.detail));
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn where_no_turn_names_a_price_the_usage_counts_tokens_until_cost_is_chosen() {
    let unpriced = |app: &mut App| {
        *app = scene("usage");
        let (now, mut turns) = app.spending.known.clone().unwrap();
        turns.iter_mut().for_each(|it| it.cost = None);
        app.spending.known = Some((now, turns));
    };
    let mut window = Window::sized((1280.0, 2400.0), unpriced);
    window.settle();
    let texts = texts();
    assert_eq!((window.rt.state.spending.measure, window.rt.state.measure()), (None, Measure::Tokens));
    let total = |window: &Window| {
        let elements = window.rt.elements();
        let total = elements.iter().find(|it| !it.exiting && it.path.ends_with("/summary/sum/total"));
        total.and_then(|it| it.text.clone()).unwrap()
    };
    assert!(total(&window).ends_with(texts.tokens_unit), "{}", total(&window));
    // "Price unknown" stands beside the sum once and needs no second line that says so.
    assert!(window.shows(texts.price_unknown));
    assert!(!window.rt.elements().iter().any(|it| it.path.ends_with("/unpriced")));
    // Who asks for the cost gets it, with what it leaves out.
    let [x, y, width, height] = window.rect("measure", |it| it.path.ends_with("/controls/measure"));
    window.press_at(x + width / 4.0, y + height / 2.0);
    window.settle();
    assert_eq!(window.rt.state.measure(), Measure::Cost);
    assert_eq!(total(&window), texts.price_unknown);
    assert!(window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with("/summary/sum/unpriced")));
    // One turn with a price, and the cost is what the page counts by itself.
    let mut window = Window::sized((1280.0, 2400.0), |app| *app = scene("usage"));
    window.settle();
    assert_eq!(window.rt.state.measure(), Measure::Cost);
}

#[test]
fn a_row_of_the_usage_that_leads_somewhere_says_what_it_caused() {
    // The window takes the language of the system, so the test says which one it compares.
    for (language, turns) in [(Language::German, "49 Anfragen"), (Language::English, "49 requests")] {
        let mut window = Window::new(|app| {
            *app = scene("usage-threads");
            app.settings.language = language;
        });
        window.settle();
        let rows =
            window.rt.elements().into_iter().filter(|it| it.role == "button" && it.path.contains("/cause-"));
        let said: Vec<_> = rows.map(|it| it.label.unwrap_or_default()).collect();
        assert!(said.len() > 3, "{said:?}");
        // The name first, as it stands there, then the turns and what they came to.
        assert!(said.iter().all(|it| it.split(", ").count() >= 3), "{said:?}");
        assert!(
            said[0].starts_with(&format!("Seitenleiste lässt sich nicht verschieben, {turns}")),
            "{said:?}"
        );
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
    window.rt.set_viewport((1620.0, 1080.0), 1.0);
    window.settle();
    assert_eq!(window.rt.state.drawn.get(), 2.25);
    window.rt.set_system_text_scale(1.0);
    window.settle();
    assert_eq!((window.rt.state.drawn.get(), wide(&window)), (1.0, 1620.0));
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
    for name in ["windows", "windows-project", "one-list", "archived", "two-lines", "settled"] {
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
            let own = on.path.ends_with("/terminal/screen");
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
    let mut window = Window::new(|app| *app = scene("windows-settings"));
    window.settle();
    let focused = |window: &Window| window.rt.elements().into_iter().find(|it| it.focused);
    for _ in 0..60 {
        window.press(Key::Tab);
        if focused(&window).is_some_and(|it| it.path.contains("/scrolled/pages/")) {
            break;
        }
    }
    // A list rings none of its rows by itself. Both the page that is shown and the one below it have one.
    for _ in 0..2 {
        let on = focused(&window).expect("a page has the keyboard");
        assert!(on.path.contains("/scrolled/pages/"), "{}", on.path);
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

    // The heading of a project comes below what is pinned. To the left it folds, to the right it unfolds, and it stays where it is.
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
    app.new_thread(None);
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
        using: None,
    };
    let event = |seq, turn: &Turn| News::from(Update::Event { seq, event: Event::Turn(turn.clone()) });
    app.open(thread);
    let (old, new) = (turn(TurnState::Finished), turn(TurnState::Running));
    app.hear(event(5, &old));
    app.hear(event(7, &new));
    assert!(!app.chat.working());
    app.hear(News::Conversation(thread, Conversation { seq: 6, turns: vec![old], items: Vec::new() }));
    assert!(app.chat.working());
}

#[test]
fn a_thread_has_one_state() {
    let app = scene("one-list");
    let status = |title| overview::status(&app, titled(&app, title));
    assert_eq!(status("Pufferung"), Status::Permission);
    assert_eq!(status("Kontaktformular"), Status::Failed);
    assert!(matches!(status("Startseite"), Status::Working(_)));
    assert!(matches!(status("Abhängigkeiten"), Status::Idle(_)));
    // Without what is pinned, only what the user can go on with stands in the list, what works on its own is folded away.
    let (waiting, working) = overview::inbox(&app);
    let titles = |it: Vec<&Thread>| {
        it.into_iter().map(|it| it.title.split(' ').next().unwrap().to_owned()).collect::<Vec<_>>()
    };
    assert_eq!(titles(waiting), ["Seitenleiste", "Abhängigkeiten", "Kontaktformular"]);
    assert_eq!(titles(working), ["Startseite"]);
}

#[test]
fn a_snoozed_thread_comes_back_in_time_or_when_it_works() {
    let mut app = scene("new");
    let id = titled(&app, "Schriften").id;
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
    let span = |seconds: u64| overview::span(1000, 1000 + seconds * 1000);
    assert_eq!(span(59), None);
    assert_eq!(span(60).unwrap(), "1 min");
    assert_eq!(span(7300).unwrap(), "2 h");
    assert_eq!(span(200_000).unwrap(), "2 d");
    assert_eq!(overview::span(5000, 0), None);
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
        window.click("/settled/heading");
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
        assert!(!window.shows("say Hello again"));
        window.click("/archived/heading");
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
        let order = move |app: &App| {
            let threads = overview::pinned_active(app).into_iter().chain(overview::of_project(app, project));
            threads.map(|it| it.id).collect::<Vec<_>>()
        };
        window.until(|app| order(app) == [three, two, one]);
        // By their last work, there is nothing to sort.
        window.drag(&format!("/{one}"), &format!("/{three}"), 0.2);
        assert_eq!(order(&window.rt.state), [three, two, one]);

        // While nothing is pinned, a line above all projects takes the first one and says so.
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
    choose(&mut window, texts().ungroup);
    assert_eq!(window.rt.state.list.grouping, Grouping::Flat);
    assert!(has(&window, "/threads/inbox/rows") && has(&window, "/working/heading"));
    choose(&mut window, texts().group_by_project);
    assert_eq!(window.rt.state.list.grouping, Grouping::Project);

    // The same for the threads of one agent.
    choose(&mut window, &texts().only_agent.replace("{}", "Codex"));
    let only = |window: &Window| window.rt.state.list.only.account.clone();
    assert_eq!(only(&window).as_deref(), Some("codex"));
    choose(&mut window, texts().all_agents);
    assert_eq!(only(&window), None);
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
    let all = overview::of_project(&window.rt.state, project).len();
    let count = |window: &Window| overview::folder(&window.rt.state, project).shown.len();
    let more = format!("/{project}/more");
    assert_eq!(count(&window), 6);
    assert!(window.shows(&(texts().show_more)(all - 6)));
    window.click(&more);
    window.settle();
    assert_eq!(count(&window), all);
    window.click(&more);
    window.settle();
    assert_eq!(count(&window), 6);
    // The open thread is there wherever it stands, also in a folded one. Its heading says how many are hidden.
    let old = overview::folder(&window.rt.state, project).hidden[0].id;
    window.rt.update(|app, _| app.open(old));
    window.settle();
    assert_eq!(count(&window), 7);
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
    assert_eq!(only, Only { projects: website.into_iter().collect(), account: None });
}

#[test]
fn model_and_effort_are_chosen_with_the_keyboard() {
    let mut window = Window::new(|app| *app = scene("new"));
    window.click("/picker-trigger");
    window.settle();
    window.press(Key::Down);
    window.press(Key::Enter);
    assert!(window.rt.state.picker.is_none());
    assert_eq!(window.rt.state.setup().model.as_deref(), Some("sonnet 5.5"));

    // The efforts are in the same window, beside the models.
    window.settle();
    window.click("/picker-trigger");
    window.settle();
    window.press(Key::Right);
    for _ in 0..3 {
        window.press(Key::Down);
    }
    assert_eq!(window.rt.state.setup().effort.as_deref(), Some("high"));
    window.press(Key::Up);
    window.press(Key::Enter);
    window.settle();
    assert_eq!(window.rt.state.setup().effort.as_deref(), Some("medium"));
    assert!(window.rt.state.picker.is_none());
    assert!(window.shows(texts().effort_medium));

    // A search goes through every agent.
    window.click("/picker-trigger");
    window.settle();
    window.press(Key::Text("pickle".into()));
    window.press(Key::Enter);
    let app = &window.rt.state;
    assert_eq!(app.account().unwrap().id, "opencode");
    // This agent has no efforts, so the one chosen before is gone.
    assert_eq!(app.setup().effort, None);
    assert!(app.picker.is_none());
    window.click("/picker-trigger");
    window.settle();
    assert!(!window.rt.elements().iter().any(|it| it.path.ends_with("/effort-list")));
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
    window.click("/picker-trigger");
    window.settle();
    window.press(Key::Right);
    window.press(Key::Down);
    window.press(Key::Down);
    window.press(Key::Enter);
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
        let speed =
            Offer { extra: Extra::Speed, choices: vec![pick("priority", "Fast"), pick("warp", "Warp")] };
        let thinking = Offer { extra: Extra::Thinking, choices: vec![pick("off", "Off")] };
        app.accounts[0].models[0].offers = vec![speed, thinking];
        app.accounts[0].models[1].steady = true;
    });
    let has = |window: &Window, path: &str| window.rt.elements().iter().any(|it| it.path.ends_with(path));
    window.click("/picker-trigger");
    window.settle();
    // From the models to the efforts, the speeds and the thinking.
    window.press(Key::Right);
    window.press(Key::Right);
    window.press(Key::Down);
    window.press(Key::Down);
    assert!(window.shows("Warp"));
    window.press(Key::Right);
    window.press(Key::Down);
    let told = |window: &Window, extra| window.rt.state.setup().extras.get(&extra).cloned();
    assert_eq!(told(&window, Extra::Speed).as_deref(), Some("warp"));
    assert_eq!(told(&window, Extra::Thinking).as_deref(), Some("off"));
    window.press(Key::Left);
    window.press(Key::Up);
    window.settle();
    window.click("/thinking-list/thinking");
    assert_eq!(
        (told(&window, Extra::Speed).as_deref(), told(&window, Extra::Thinking)),
        (Some("priority"), None)
    );
    window.press(Key::Enter);
    window.settle();
    assert!(has(&window, "/picker-trigger/#0/speed"));

    // The next model takes neither, nor an effort.
    window.click("/picker-trigger");
    window.settle();
    window.press(Key::Down);
    window.press(Key::Enter);
    window.settle();
    assert!(window.rt.state.setup().extras.is_empty());
    window.click("/picker-trigger");
    window.settle();
    assert!(!has(&window, "/effort-list") && !has(&window, "/speed-list"));
}

#[test]
fn models_are_found_by_agent_star_and_number() {
    let mut window = Window::new(|app| {
        *app = scene("picker");
        app.hidden.insert(("codex".into(), "gpt-6.2 sol".into()));
    });
    window.settle();
    assert!(window.shows("Haiku 5.5") && !window.shows("GPT-6.3 Astra"));
    window.click("/rail/at-starred");
    window.settle();
    assert!(window.shows(texts().none_starred));

    // What the user left out comes back on request.
    window.click("/rail/at-codex");
    window.settle();
    assert!(window.shows("GPT-6.3 Astra") && !window.shows("GPT-6.2 Sol"));
    window.click("/model-list/more");
    window.settle();
    assert!(window.shows("GPT-6.2 Sol"));

    // Looking around changes nothing. A model does, and the window stays for its effort.
    assert_eq!(window.rt.state.account().unwrap().id, "claude");
    window.click("/model-0/marks/star");
    window.settle();
    window.click("/rail/at-starred");
    window.settle();
    assert!(window.shows("GPT-6.3 Astra") && !window.shows("GPT-6.2 Sol"));
    window.click("/model-0/name");
    window.settle();
    assert_eq!(window.rt.state.account().unwrap().id, "codex");
    assert!(window.rt.state.picker.is_some());
    window.click("/effort-list/effort-low");
    window.settle();
    assert_eq!(window.rt.state.setup().effort.as_deref(), Some("low"));

    // Tab goes on to the next agent, and a number takes the model in that line.
    window.press(Key::Tab);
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
    window.click("/rail/at-codex");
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
        // Signing in starts right away, without asking for anything first.
        window.click("/add/more");
        window.until(|app| app.agents.signing.as_ref().is_some_and(|it| it.pane.is_some()));
        let account = window.rt.state.accounts.iter().find(|it| it.own).unwrap().id.clone();
        assert!(window.shows("Scripted 2"));
        window.rt.state.end_signing();
        window.until(|app| app.agents.signing.is_none() && !app.agents.checking);
        // It is signed in all the same, so it stays.
        assert_eq!(window.rt.state.accounts.len(), 2);
        window.settle();
        // The new account is the one whose details are shown.
        window.click("/name/rename");
        window.settle();
        window.command('a');
        window.press(Key::Text("Work".into()));
        window.press(Key::Enter);
        window.until(|app| app.accounts.iter().any(|it| it.name == "Work"));

        // One that nobody signed in to goes again.
        window.settle();
        window.click("/all/scripted");
        window.frame();
        window.click("/add/more");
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

        // Nothing is wrong with a scripted one, so its button is not there.
        for account in &mut window.rt.state.accounts {
            account.problem = account.own.then(|| "not signed in".to_owned());
        }
        window.click("/Agents");
        window.settle();
        window.click(&format!("/all/{account}"));
        window.frame();
        window.click("/problem/sign-in");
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
        window.click("/remove/remove");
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
        window.click("/model-1/marks/also");
        window.settle();
        window.click("/model-2/marks/also");
        window.settle();
        window.click("/model-1/marks/also");
        window.settle();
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
fn a_waiting_message_can_be_changed_and_removed() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("wait");
        window.until(|app| app.open.is_some_and(|it| app.state.active_turn(it).is_some()));
        window.until(|app| app.chat.working());
        let queue = |app: &App| app.thread().map_or(0, |it| it.queue.len());
        window.send("say later");
        window.until(|app| queue(app) == 1);
        assert!(window.shows("say later"));
        window.click("/actions/edit");
        window.until(|app| queue(app) == 0);
        assert_eq!(window.rt.state.draft().text, "say later");
        window.click("/controls/send");
        window.until(|app| queue(app) == 1);
        window.click("/actions/remove");
        window.until(|app| queue(app) == 0);
        assert_eq!(window.rt.state.draft().text, "");
        window.click("/stop");
        window.until(|app| !app.chat.working());
        assert_eq!(window.rt.state.problem, None);
    });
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
    window.rt.state.list.grouping = Grouping::Flat;
    window.rt.state.list.only.projects = vec![project];
    window.rt.state.sidebar = false;
    // Saved on its own, without closing the window.
    let start = Instant::now();
    while !std::fs::read_to_string(&file).is_ok_and(|it| it.contains("for this one")) {
        assert!(start.elapsed() < Duration::from_secs(20));
        window.frame();
        std::thread::sleep(Duration::from_millis(20));
    }
    drop(window);

    let mut window = remembering();
    assert_eq!(window.rt.state.draft().text, "for a new thread");
    assert!(window.rt.state.list.closed.contains(&project));
    assert_eq!(window.rt.state.list.grouping, Grouping::Flat);
    // The scene makes its projects anew, so this one is no place to be in any more.
    assert_eq!(window.rt.state.list.only.projects, [project]);
    assert_eq!(window.rt.state.place(), None);
    assert!(!window.rt.state.sidebar);
    window.rt.state.open(thread);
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
    assert_eq!(window.rt.state.pulls.viewing, Some(number));
}

#[test]
fn the_palette_opens_threads_and_runs_actions() {
    let mut window = Window::new(|app| *app = scene("new"));
    let wanted = titled(&window.rt.state, "Kontaktformular").id;
    window.command('k');
    window.rt.settle_all();
    window.frame();
    window.press(Key::Text("kontakt".into()));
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
        // The threads come first.
        while !window.rt.elements().iter().any(|it| it.path.ends_with("/entry-0")) {
            window.frame();
        }
        window.press(Key::End);
        for _ in 0..5 {
            window.press(Key::Down);
        }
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
fn the_palette_is_limited_by_its_tabs() {
    let clipboard = rune::clipboard::memory();
    let mut window = Window::new(|app| *app = scene("conversation"));
    window.rt.use_clipboard(&clipboard);
    let open = |window: &mut Window| {
        window.command('k');
        window.settle();
    };
    open(&mut window);
    assert!(window.shows("Kontaktformular") && window.shows(texts().new_thread));

    // Tab leads from everything to the threads and on to the projects.
    window.press(Key::Tab);
    window.settle();
    assert!(window.shows("Kontaktformular") && !window.shows(texts().slash_model_detail));
    window.press(Key::Tab);
    window.press(Key::Text("website".into()));
    window.press(Key::Enter);
    let website = window.rt.state.project().unwrap();
    assert_eq!(window.rt.state.state.projects[&website].name, "website");
    assert!(window.rt.state.open.is_none() && window.rt.state.palette.is_none());

    let mut window = Window::new(|app| *app = scene("conversation"));
    window.rt.use_clipboard(&clipboard);
    for (name, done) in [("antwort kopieren", "copied"), ("umbenennen", "renaming"), ("modell", "picking")] {
        open(&mut window);
        window.click("/tabs/Actions");
        window.press(Key::Text(name.into()));
        window.press(Key::Enter);
        window.settle();
        let app = &window.rt.state;
        let happened = match done {
            "copied" => clipboard.text().is_some_and(|it| it.starts_with("Behoben.")),
            "renaming" => app.list.renaming.as_ref().map(|it| it.0) == app.open,
            _ => app.picker.is_some(),
        };
        assert!(happened, "{name}");
    }
}

#[test]
fn the_field_of_a_new_thread_stands_where_the_window_has_room() {
    let top = |high: f32| {
        let mut window = Window::sized((1100.0, high), |app| *app = scene("project"));
        window.settle();
        let question = window.rect("the question", |it| it.path.ends_with("/question"));
        let field = window.rect("the field", |it| it.path.ends_with("/composer/box"));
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
        actions: Vec::new(),
        setup: None,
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
    let mut window = Window::sized((1280.0, 2000.0), |app| *app = scene("storage"));
    assert_eq!(window.rt.state.storage.picked().count(), 2);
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
    assert_eq!((window.rt.state.storage.picked().count(), window.rt.state.storage.chosen.len()), (1, 2));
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
        window.click("/leave-worktrees/switch");
        window.until(|app| app.state.terms.worktrees);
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
        window.rt.state.toggle_review();
        window.until(|app| app.leaving.as_ref().is_some_and(|it| it.found.uncommitted));

        // The title is only a suggestion.
        let message = |window: &Window| {
            window.rt.state.leaving.as_ref().unwrap().message.as_ref().unwrap().text.clone()
        };
        window.click("/commit/status/write");
        assert_eq!(message(&window), "say done");
        window.rt.settle_all();
        window.frame();
        window.rt.key(KeyEvent::from(Key::Text(" now".into())));
        window.frame();
        let wanted = message(&window);
        assert!(wanted.contains(" now"), "{wanted}");
        window.click("/commit/actions/both");
        window.until(|app| {
            let leaving = app.leaving.as_ref().unwrap();
            !leaving.busy && !leaving.found.uncommitted && leaving.found.commits.is_empty()
        });
        let there = git(server.path(), &["log", "-1", "--format=%an: %s", "main"]);
        assert_eq!(there.trim(), format!("Test: {wanted}"));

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
        window.until(|app| !app.chat.working());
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
        window.click("/rewound/files");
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
        window.rt.state.toggle_review();
        window.until(|app| app.review.totals() == Some((1, 0)) || app.review.totals() == Some((2, 0)));
        window.rt.state.look_at_changes();
        window.until(|app| app.review.totals() == Some((2, 0)));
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
        window.rt.state.toggle_review();

        // What is not saved is shown before it is lost.
        std::fs::write(tree.join("draft"), "").unwrap();
        window.rt.state.show_page(Page::Storage);
        window.until(|app| app.storage.worktrees.len() == 1);
        window.click("/action/remove");
        window.until(|app| app.unsaved.is_some());
        assert!(window.shows("draft"));
        window.click("/buttons/cancel");
        assert!(window.rt.state.unsaved.is_none() && tree.join("draft").exists());
        window.rt.state.remove_worktree(thread.id);
        window.until(|app| app.unsaved.is_some());
        window.click("/buttons/act");
        window.until(|app| matches!(app.list.notice, Some(Notice::WorktreeRemoved)));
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
        window.click("/header/changes");
        assert!(window.shows("Alle Änderungen") || window.shows("All changes"));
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
        assert!(!window.shows("2 / 2") && window.rt.state.reviewing);

        // The menu leads to a file.
        window.rt.state.review.open_files();
        window.click("/bar/split");
        window.settle();
        assert!(window.rt.elements().iter().any(|it| it.path.ends_with("/file-0")));
        window.press(Key::Escape);
        window.settle();
        window.rt.state.review.set_split(false);

        // A single section goes back, and comes back like a file.
        let notes = || std::fs::read_to_string(folder.path().join("notes")).unwrap();
        window.click("/discard-section");
        window.until(|app| matches!(app.list.notice, Some(Notice::Discarded(..))));
        assert_eq!(notes(), "one\n");
        window.until(|app| app.review.totals() == Some((0, 0)));
        window.click("/notice/undo");
        window.until(|app| app.review.totals() == Some((2, 0)));
        assert_eq!(notes(), "one\ntwo\nthree\n");
        // What was changed meanwhile is not touched, but shown.
        std::fs::write(folder.path().join("notes"), "one\ntwo\nfour\nthree\n").unwrap();
        window.click("/discard-section");
        window.until(|app| app.review.totals() == Some((3, 0)));
        assert_eq!(window.rt.state.problem.take().and_then(|it| it.reason), Some(Reason::Moved));
        std::fs::write(folder.path().join("notes"), "one\ntwo\nthree\n").unwrap();

        // What changes while nobody works is seen the next time the changes are opened.
        std::fs::write(folder.path().join("new"), "file\n").unwrap();
        window.click("/tabs/close");
        window.command('d');
        window.until(|app| app.review.totals() == Some((3, 0)));
        window.click("/bar/split");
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
        (has("/header/place"), has("/modes-trigger/#0/word"), has("/picker-trigger/#0/effort"))
    };
    assert_eq!(shown(1000.0), (true, true, true));
    assert_eq!(shown(760.0), (true, true, true));
    assert_eq!(shown(680.0), (true, false, false));
}

#[test]
fn the_changes_cover_the_chat_if_there_is_no_room_for_both() {
    let chat = |size| {
        let mut window = Window::sized(size, |app| *app = scene("changes"));
        window.frame();
        (window.rect("chat", |it| it.path.ends_with("/chat"))[2], window)
    };
    let (beside, _) = chat((1280.0, 820.0));
    assert!((400.0..500.0).contains(&beside), "{beside}");
    let (covered, mut window) = chat((1000.0, 700.0));
    assert!(covered > 650.0, "{covered}");
    window.click("/tabs/close");
    assert!(!window.rt.state.reviewing);
    window.command('d');
    assert!(window.rt.state.reviewing);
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
    window.choose("motion", 1);
    window.click("/type/rows/more/head");
    window.settle();
    window.click("/ligatures/choice");
    window.click("/cards/row-1/Ocean/foot");
    let settings = window.rt.state.settings;
    assert_eq!(
        settings,
        Settings {
            language: demo::language().unwrap_or_default(),
            brightness: Brightness::Light,
            theme: crate::themes::both(Named::Ocean),
            chat_width: ChatWidth::Wide,
            lively: true,
            ligatures: true,
            ..Settings::default()
        }
    );
    assert!(!settings.dark(true));
    assert_eq!(window.rt.state.list.grouping, Grouping::Flat);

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
    assert_eq!((asked.min, asked.max), ((900.0, 600.0), None));
    assert_eq!(window.rt.state.settings.smallest(), (900.0, 600.0));
    window.rt.state.save();

    let mut next = App::new();
    next.remember(dir.path()).unwrap();
    assert_eq!(next.settings, window.rt.state.settings);
    assert_eq!(next.list.grouping, Grouping::Flat);
}

#[test]
fn the_composer_keeps_its_height_until_more_is_written() {
    let mut window = Window::new(|app| *app = scene("conversation"));
    let box_of = |window: &Window| window.rect("box", |it| it.path.ends_with("/composer/box"));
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
    assert!(window.rt.state.open.is_none() && writes(&mut window, "new"), "after a new thread");
    window.command('1');
    assert!(window.rt.state.open.is_some() && writes(&mut window, "first"), "after its number");
    // A click on the button for a new one does the same.
    window.click("/tools/new");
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
    window.click("/head/toggle");
    window.settle();
    assert!(has(&window, "/toggle/asks") && !has(&window, "/options"));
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
        window.rect("box", |it| it.path.ends_with("/composer/box"))[1]
    };
    let known = top(|_| {});
    assert_eq!(top(|app| app.repositories.clear()), known);
    assert_eq!(top(|app| app.repositories.values_mut().for_each(|it| *it = None)), known);
}

#[test]
fn viewed_files_stay_so_while_another_thread_is_open() {
    let mut window = Window::new(|app| *app = scene("changes"));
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
        assert!(window.shows("Behoben.") && !window.shows("cargo clippy"));
        window.click(&format!("/worked-{turn}/#0"));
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
    assert!(window.shows("Der Schreiber puffert"));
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
    window.rt.update(|app, _| app.settings.below = Below::Branch);
    window.settle();
    assert!(window.shows("ui/sidebar"));
    window.rt.update(|app, _| app.settings.below = Below::Nothing);
    window.settle();
    assert_eq!(height(&window, listed[0]), size::THREAD_LOW);
    assert!(!window.shows("ui/sidebar"));
    let asking = window.rt.state.open.unwrap();
    assert!(has(&window, format!("/{asking}/top/end/state/glyph")));
    let unread = titled(&window.rt.state, "Seitenleiste").id;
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
    window.click("/two-lines/choice");
    window.settle();
    window.choose("below", 1);
    assert_eq!(window.rt.state.settings.below, Below::Branch);
    window.press(Key::Escape);
    window.settle();
    assert_eq!(height(&window, listed[0]), size::THREAD);
}

#[test]
fn a_thread_under_the_pointer_shows_its_card() {
    let mut window = Window::new(|app| *app = scene("permission"));
    window.settle();
    let id = titled(&window.rt.state, "Seitenleiste").id;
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
    let thread = titled(&next.rt.state, "Kontaktformular").id;
    next.rt.state.open(thread);
    next.settle();
    // The one that was set last counts.
    next.command('b');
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
    assert!(window.shows(&texts.task_from.replacen("{}", &title, 1)));
    let given = window.rt.elements().into_iter().filter(|it| it.path.contains("/tasks/lines/task-")).count();
    assert!(given >= 2, "{given}");
    // It may ask an advisor, until that is switched off.
    assert!(window.rt.state.advised.as_ref().unwrap().contains(&open));
    window.click("/tasks/lines/advisor/switch");
    window.settle();
    assert!(!window.rt.state.advised.as_ref().unwrap().contains(&open));
    // It works as a team with a template, and alone again.
    assert_eq!(window.rt.state.teams.get(&open), None);
    assert!(window.shows(texts.team_alone));
    window.click("/tasks/lines/team-trigger");
    window.settle();
    window.click("/thorough");
    window.settle();
    assert_eq!(window.rt.state.teams.get(&open), Some(&crucible_proto::Team::Thorough));
    assert!(window.shows(texts.team_thorough));
    window.click("/tasks/lines/team-trigger");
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
    window.click("/tasks/lines/team-trigger");
    window.settle();
    window.click("/own-Nachts");
    window.settle();
    assert_eq!(window.rt.state.teams.get(&open), Some(&crucible_proto::Team::Frugal));
    assert_eq!(window.rt.state.templated.get(&open).map(String::as_str), Some("Nachts"));
    assert!(window.shows("Nachts"));
    window.click("/tasks/lines/team-trigger");
    window.settle();
    window.click("/alone");
    window.settle();
    assert_eq!(window.rt.state.templated.get(&open), None);
    window.click("/tasks/lines/from");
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
        app.show_tab(crate::tabs::Tab::Browser, tx);
    });
    window.settle();
    assert_eq!(window.rt.state.browser.place.as_ref().map(|(_, (_, thread))| *thread), Some(Some(child)));
    assert!(window.shows(texts().browser_own_profile));
    // Once the user shares the logins, it uses the project's.
    window.rt.update(|app, tx| {
        app.machine.groups_off = Some(Vec::new());
        app.show_tab(crate::tabs::Tab::Browser, tx);
        app.open_browser();
    });
    window.settle();
    assert_eq!(window.rt.state.browser.place.as_ref().map(|(_, (_, thread))| *thread), Some(None));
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
    assert!(window.rt.state.reviewing && window.rt.state.tab == crate::tabs::Tab::Browser);
}

#[test]
fn what_is_known_about_a_thread_stands_beside_the_chat_or_in_a_menu() {
    let open = |size| Window::sized(size, |app| *app = scene("info"));
    let mut wide = open((1440.0, 900.0));
    let column = wide.rect("the column", |it| it.path.ends_with("/info-side/info"));
    assert_eq!(column[2], 280.0);
    assert!(wide.shows("fix/logger-flush") && wide.shows("2/4") && wide.shows("src/log/tests.rs"));
    assert!(wide.shows("123k") && wide.shows("200k"));
    assert!(wide.shows("cargo watch -x test") && wide.shows("npm run dev"));
    // A server says where it listens. The other one was not started as a task.
    assert!(wide.shows(":5173") && wide.shows("postgres") && wide.shows(":5432") && !wide.shows("node"));
    let [bar, used] =
        ["/context/bar", "/context/bar/used"].map(|path| wide.rect(path, |it| it.path.ends_with(path)));
    assert!((used[2] / bar[2] - 0.617).abs() < 0.01, "{used:?} of {bar:?}");
    // The changes take its place, and it moves into the menu.
    wide.click("/git/changes");
    wide.settle();
    let lists = |window: &Window| window.rt.elements().iter().any(|it| it.path.contains("/todos"));
    assert!(wide.rt.state.reviewing && !lists(&wide));

    let mut narrow = open((1180.0, 820.0));
    assert!(!lists(&narrow));
    narrow.click("/info-menu-trigger");
    narrow.settle();
    assert!(narrow.rt.state.info && lists(&narrow));
    narrow.press(Key::Escape);
    assert!(!narrow.rt.state.info);
}

fn on_screen(app: &App, text: &str) -> bool {
    app.pane.as_ref().is_some_and(|it| it.1.text().contains(text))
}

#[test]
fn a_terminal_runs_beside_the_chat() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("say done");
        window.until(|app| app.thread().is_some());
        window.command('j');
        window.until(|app| {
            app.shown_terminal().is_some() && app.pane.as_ref().is_some_and(|it| it.1.room().is_some())
        });
        window.settle();
        assert!(window.rt.state.pane.as_ref().unwrap().1.is_focused());

        // What is typed goes to the shell, and not into the message.
        window.press(Key::Text("echo one".into()));
        window.press(Key::Enter);
        window.until(|app| on_screen(app, "\none\n"));
        assert_eq!(window.rt.state.draft().text, "");

        // Larger letters leave it less room, and it hears of that at once.
        let room = |window: &Window| window.rt.state.pane.as_ref().and_then(|it| it.1.room()).unwrap();
        let before = room(&window);
        window.rt.update(|app, _| app.settings.code_size = 18);
        window.settle();
        assert!(room(&window).0 < before.0 && room(&window).1 < before.1);
        window.rt.update(|app, _| app.settings.code_size = 13);
        window.settle();
        assert_eq!(room(&window), before);

        // It goes on while something else is shown. The keys for that are the terminal's as long as it has the keyboard.
        window.rt.update(|app, _| app.toggle_changes());
        window.frame();
        assert!(
            window.rt.state.tab == Tab::Changes
                && window.rt.state.reviewing
                && window.rt.state.pane.is_none()
        );
        window.command('j');
        window.until(|app| on_screen(app, "\none\n"));

        // A second one has a screen of its own, and the first one comes back when it is closed.
        let first = window.rt.state.tab;
        window.click("/new-terminal-trigger");
        window.settle();
        window.click("/own");
        window.until(|app| app.terminals.len() == 2 && app.shown_terminal().is_some());
        window.settle();
        assert!(window.rt.state.tab != first && !on_screen(&window.rt.state, "\none\n"));
        let Tab::Terminal(second) = window.rt.state.tab else { panic!("no second terminal") };
        window.click(&format!("/tab-{second}/close"));
        window.until(|app| app.terminals.len() == 1);
        assert_eq!(window.rt.state.tab, first);

        // Its program decides when it ends.
        window.settle();
        window.click("/terminal/screen");
        window.press(Key::Text("exit".into()));
        window.press(Key::Enter);
        window.until(|app| app.terminals.is_empty());
        assert!(window.rt.state.tab == Tab::Changes && window.rt.state.reviewing);
        assert_eq!(window.rt.state.problem, None);
    });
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

            // Its folders are looked through in the window, because the system's dialog only knows this computer.
            let root = folder.path().to_string_lossy().into_owned();
            window.rt.update(|app, _| app.browse("server".into(), root.clone()));
            let seen = |app: &App, name: &str| {
                let folder = app.others.browsing.as_ref().and_then(|it| it.folder.as_ref()?.as_ref().ok());
                folder.is_some_and(|it| it.path.ends_with(name))
            };
            let name = folder.path().file_name().unwrap().to_string_lossy().into_owned();
            window.until(|app| seen(app, &name));
            window.settle();
            window.click("/folders/folder-0");
            window.until(|app| seen(app, "api"));
            window.settle();
            window.click("/buttons/act");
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
            window.click("/machine-0/line/remove");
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
fn a_provider_shows_its_mcp_servers_and_skills() {
    let texts = texts();
    let mut window = Window::sized((1280.0, 1600.0), |app| *app = scene("agents"));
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
fn another_computer_is_added_step_by_step() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("machine-address"));
    let host = Host::parse("anna@server").unwrap();
    window.settle();
    assert!(window.shows(texts.machine_address_wrong));
    let found = |daemon: Option<&str>| Found { daemon: daemon.map(Into::into), ..Found::default() };
    let hear = |window: &mut Window, news: News| {
        window.rt.update(|app, _| app.hear(news));
        window.settle();
    };
    // A key that changed is never passed over, and one that is not known is only confirmed by the user.
    hear(&mut window, News::Looked(host.clone(), Err(Trouble::Changed)));
    assert!(window.shows(texts.machine_key_changed) && !window.shows(texts.machine_trust));
    let keys = Keys { lines: String::new(), prints: vec!["SHA256:abc (ED25519)".into()] };
    hear(&mut window, News::Keys(host.clone(), Ok(keys)));
    assert!(window.shows("SHA256:abc (ED25519)") && window.shows(texts.machine_trust));
    hear(&mut window, News::Looked(host.clone(), Ok(found(None))));
    assert!(window.shows(texts.machine_by_hand) && window.rt.state.others.all.is_empty());
    // What is said about another address is too late.
    hear(&mut window, News::Looked(Host::parse("other").unwrap(), Ok(found(Some("1.0.0")))));
    assert!(window.rt.state.others.all.is_empty());
    hear(&mut window, News::Looked(host, Ok(found(Some("1.0.0")))));
    assert!(window.rt.state.others.joining.is_none());
    assert_eq!(&*window.rt.state.others.all[0].address, "anna@server");
}

#[test]
fn what_only_this_computer_can_do_is_not_offered_elsewhere() {
    let there = |it: &Window| it.rt.elements().iter().any(|it| it.path.ends_with("/place/open"));
    let mut window = Window::new(|app| {
        *app = scene("elsewhere");
        app.open = app.state.threads.values().find(|it| it.workdir.starts_with("/srv")).map(|it| it.id);
        app.info = true;
    });
    window.settle();
    assert!(window.rt.state.elsewhere().is_some() && !there(&window));
    window.rt.update(|app, _| app.attach_files(&["notes.txt".into()]));
    let problem = window.rt.state.problem.take();
    assert_eq!(problem.and_then(|it| it.reason), Some(Reason::OtherMachine));
    window.rt.update(|app, _| {
        app.open = app.state.threads.keys().copied().find(|it| app.machine_of(Thing::Thread(*it)).is_none())
    });
    window.settle();
    assert!(window.rt.state.elsewhere().is_none() && there(&window));
}

#[test]
fn how_many_subagents_work_at_once_is_chosen_for_the_computer() {
    let mut window = Window::sized((1100.0, 1700.0), |app| *app = scene("environments"));
    window.settle();
    window.click("/at-once/line/choice-trigger");
    window.settle();
    window.click("/choice-option-3");
    window.settle();
    assert_eq!(window.rt.state.machine.known.as_ref().unwrap().0.tasks_at_once, 3);
}

#[test]
fn the_shell_of_the_terminals_is_chosen_where_the_computer_is() {
    let mut window = Window::new(|app| *app = scene("environments"));
    window.settle();
    assert_eq!(window.rt.state.own_shell().as_deref(), Some("pwsh"));
    window.click("/shell/line/choice-trigger");
    window.settle();
    // Shells only: an agent has a terminal of its own.
    let offered =
        |id: &str| window.rt.elements().iter().any(|it| it.path.ends_with(&format!("/choice-option-{id}")));
    assert!(offered("system") && offered("pwsh") && offered("cmd") && !offered("claude"));
    window.click("/choice-option-system");
    window.settle();
    assert_eq!(window.rt.state.shell, None);
    window.click("/shell/line/choice-trigger");
    window.settle();
    window.click("/choice-option-cmd");
    assert_eq!(window.rt.state.own_shell().as_deref(), Some("cmd"));
    // One that is gone is not asked for, and the shell of the system starts.
    window.rt.state.programs.retain(|it| it.id != "cmd");
    assert_eq!(window.rt.state.own_shell(), None);
}

#[test]
fn a_terminal_starts_the_shell_that_was_chosen() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("say done");
        window.until(|app| app.thread().is_some() && app.programs.iter().any(|it| !it.agent));
        let chosen = window.rt.state.programs.iter().find(|it| !it.agent).unwrap().id.clone();
        window.rt.state.shell = Some(chosen.clone());
        window.command('j');
        window.until(|app| app.shown_terminal().is_some());
        let shown = window.rt.state.shown_terminal().unwrap().clone();
        assert!(!shown.ended && window.rt.state.problem.is_none(), "{chosen}: {shown:?}");
    });
}

#[test]
fn the_shown_tab_stays_in_view_also_when_its_title_grows() {
    let mut window = Window::new(|app| {
        *app = scene("terminal");
        let last = app.terminals.len() - 1;
        app.terminals[0].title = "a title that is as long as a path".into();
        app.tab = Tab::Terminal(app.terminals[last].id);
    });
    let in_view = |window: &mut Window| {
        window.settle();
        let Tab::Terminal(shown) = window.rt.state.tab else { panic!("no terminal") };
        let close = format!("/tab-{shown}/close");
        let [x, _, width, _] = window.rect("its button", |it| it.path.ends_with(&close));
        let [left, _, room, _] = window.rect("the tabs", |it| it.path.ends_with("/tabs/list"));
        assert!(left <= x && x + width <= left + room, "{x} is not in {left} and {room}");
    };
    in_view(&mut window);
    window.rt.update(|app, _| {
        app.terminals.last_mut().unwrap().title = "another title as long as a path".into();
    });
    in_view(&mut window);
    // Also after the tabs were gone in between.
    window.command('j');
    window.settle();
    window.command('j');
    in_view(&mut window);
}

#[test]
fn two_terminals_share_a_tab() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("say done");
        window.until(|app| app.thread().is_some());
        window.command('j');
        window.until(|app| app.pane.as_ref().is_some_and(|it| it.1.room().is_some()));
        window.settle();
        let room = |window: &Window| window.rt.state.pane.as_ref().unwrap().1.room().unwrap();
        let (columns, rows) = room(&window);
        window.click("/new-terminal-trigger");
        window.settle();
        window.click("/split");
        window.until(|app| app.below.as_ref().is_some_and(|it| it.1.room().is_some()));
        window.settle();
        assert!(room(&window).0 == columns && room(&window).1 < rows);
        assert!(!window.rt.state.can_split());
        let tabs = |window: &Window| window.rt.state.tab_terminals().count();
        assert_eq!((tabs(&window), window.rt.state.terminals.len()), (1, 2));

        // The new one has the keyboard, and the other one its own output.
        window.press(Key::Text("echo lower".into()));
        window.press(Key::Enter);
        window.until(|app| app.below.as_ref().is_some_and(|it| it.1.text().contains("\nlower\n")));
        assert!(!on_screen(&window.rt.state, "lower"));

        // Both are still there after something else was shown.
        window.rt.update(|app, _| app.toggle_changes());
        window.frame();
        assert!(window.rt.state.pane.is_none() && window.rt.state.below.is_none());
        window.command('j');
        window.until(|app| app.below.as_ref().is_some_and(|it| it.1.text().contains("\nlower\n")));

        // If the upper one ends, the lower one takes its place.
        window.settle();
        window.click("/terminal/screen");
        window.press(Key::Text("exit".into()));
        window.press(Key::Enter);
        window.until(|app| app.terminals.len() == 1);
        assert!(window.rt.state.below.is_none() && window.rt.state.can_split());
        window.until(|app| on_screen(app, "\nlower\n"));
        assert_eq!(tabs(&window), 1);
    });
}

#[test]
fn a_terminal_of_the_project_is_there_in_all_of_its_threads() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("say one");
        window.until(|app| app.thread().is_some());
        window.command('j');
        window.until(|app| app.terminals.len() == 1);
        let own = window.rt.state.tab;
        window.settle();
        window.click("/new-terminal-trigger");
        window.settle();
        window.click("/project");
        window.until(|app| app.terminals.len() == 2 && app.shown_terminal().is_some());
        let shared = window.rt.state.tab;
        assert!(shared != own);

        let first = window.rt.state.open;
        // With the keyboard in a terminal, the same keys open another one.
        window.command('n');
        window.until(|app| app.terminals.len() == 3);
        window.rt.update(|app, _| app.turn_to(shared));
        window.new_thread();
        window.send("say two");
        window.until(|app| app.thread().is_some() && app.open != first);
        let Tab::Terminal(id) = shared else { panic!("no terminal of the project") };
        let own: Vec<_> = window.rt.state.own_terminals().map(|it| it.id).collect();
        assert_eq!(own, [id]);
    });
}

#[test]
fn selected_text_of_a_terminal_goes_into_the_message() {
    let mut window = Window::new(|app| *app = scene("terminal"));
    let [x, y, ..] = window.rect("the screen", |it| it.path.ends_with("/terminal/screen"));
    // The second line.
    window.rt.pointer_move(x + 1.0, y + 25.0);
    window.rt.pointer_down(x + 1.0, y + 25.0);
    window.rt.pointer_move(x + 900.0, y + 25.0);
    window.rt.pointer_up(x + 900.0, y + 25.0);
    window.settle();
    window.click("/foot/quote");
    window.settle();
    window.press(Key::Text("Why?".into()));
    assert_eq!(window.rt.state.draft().text, "```\n   Compiling logger v0.3.1\n```\n\nWhy?");
}

#[test]
fn without_changes_beside_the_chat_is_searched() {
    let mut window = Window::new(|app| {
        *app = scene("changes");
        app.review.show(Some(Changes::default()));
    });
    window.settle();
    assert!(window.shows(texts().no_changes));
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
fn a_search_goes_up_in_what_the_terminal_has_shown() {
    let mut window = Window::new(|app| *app = scene("terminal"));
    let selected = |window: &Window| window.rt.state.pane.as_ref().unwrap().1.selected();
    window.command('f');
    window.settle();
    window.press(Key::Text("LOG".into()));
    assert!(window.shows("9 / 9"));
    window.press(Key::Enter);
    assert!(window.shows("8 / 9"));
    window.press(Key::Text("ger v".into()));
    assert!(window.shows("1 / 1"));
    assert_eq!(selected(&window).as_deref(), Some("logger v"));
    window.press(Key::Escape);
    window.settle();
    assert!(!window.shows("1 / 1"));
    assert!(selected(&window).is_some(), "it stays selected");
    assert!(window.rt.state.pane.as_ref().unwrap().1.is_focused());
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
        window.click(&format!("/attached/{shown}/shown"));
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
        window.click(&format!("/attached/{fake}/remove"));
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
    assert!(clipboard.text().unwrap().starts_with("Der Logger verliert"));
    window.click(&format!("/{answered}/#0/about/tools/copy"));
    assert!(clipboard.text().unwrap().starts_with("Behoben. Der Logger"));
}

#[test]
fn nothing_lies_under_the_buttons_of_a_window_on_windows() {
    let scenes = ["windows", "windows-changes", "windows-settings", "windows-new"];
    for (scene, width) in scenes.into_iter().flat_map(|it| [(it, 1280.0), (it, 720.0)]) {
        let mut window = Window::sized((width, 820.0), |app| *app = self::scene(scene));
        window.settle();
        let elements = window.rt.elements();
        let covered: Vec<_> = elements
            .iter()
            .filter(|it| !it.exiting && !it.path.contains("/caption"))
            // Without room for both, the changes cover the chat.
            .filter(|it| width > 2.0 * size::PANE_MIN || !it.path.contains("/split-first/"))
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
    app.edit_queued(waiting.turn);
    assert_eq!(app.attached(), waiting.attachments);
    assert!(app.draft().text.starts_with(&waiting.text));
}

#[test]
fn the_system_tells_what_the_user_does_not_see() {
    let mut app = scene("working");
    let told = Rc::new(RefCell::new(Vec::new()));
    let log = told.clone();
    app.teller = Some(Box::new(move |it| log.borrow_mut().push(it)));
    let thread = app.open.unwrap();
    app.state.threads.get_mut(&thread).unwrap().queue.clear();
    let title = app.thread().unwrap().title.clone();
    let turn = app.state.turns[&thread].clone();
    let end = |app: &mut App, state| {
        app.state.turns.insert(thread, turn.clone());
        let event = Event::Turn(Turn { state, ..turn.clone() });
        // The second time nothing changes any more.
        for seq in [20, 21] {
            app.hear(Update::Event { seq, event: event.clone() }.into());
        }
        told.take()
    };
    let notice = |why| vec![Told { thread, title: title.clone(), why }];

    assert!(end(&mut app, TurnState::Finished).is_empty(), "the thread is in front of the user");
    app.focused = false;
    assert_eq!(end(&mut app, TurnState::Finished), notice(Why::Done));
    assert_eq!(end(&mut app, TurnState::Failed), notice(Why::Failed));
    assert!(end(&mut app, TurnState::Stopped).is_empty(), "the user did that");
    app.focused = true;
    app.page = Some(Page::Storage);
    assert_eq!(end(&mut app, TurnState::Interrupted), notice(Why::Interrupted));

    app.settings.notices = Wanted { failed: false, ..Wanted::default() };
    assert!(end(&mut app, TurnState::Failed).is_empty());
    let waiting = Queued { turn: TurnId::new(), text: "go on".into(), attachments: Vec::new() };
    app.state.threads.get_mut(&thread).unwrap().queue.push(waiting);
    assert!(end(&mut app, TurnState::Finished).is_empty(), "it goes on by itself");

    let mut asking = scene("permission");
    let request = asking.state.requests.values().next().unwrap().clone();
    let log = told.clone();
    asking.teller = Some(Box::new(move |it| log.borrow_mut().push(it)));
    asking.focused = false;
    asking.hear(Update::Event { seq: 20, event: Event::RequestOpened(request) }.into());
    assert_eq!(told.take()[0].why, Why::Permission);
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
        window.command('s');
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
        window.command('s');
        window.until(|app| app.files.edits().is_empty());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "pub /* mine */ fn one() {}\n");

        // Another file of another thread does not take it along.
        window.press(Key::Text("half ".into()));
        let thread = window.rt.state.open.unwrap();
        window.new_thread();
        assert!(window.rt.state.files.edits().is_empty());
        window.rt.state.open(thread);
        assert_eq!(window.rt.state.files.edits().len(), 1);
    });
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
    let changed = |window: &Window| window.rt.elements().iter().any(|it| it.path.ends_with("/file-bar/save"));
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
    assert!(window.rt.state.reviewing && window.rt.state.tab == Tab::Files);

    let mut window = Window::new(|app| *app = scene("changes"));
    window.click("/open-file");
    assert!(window.rt.state.files.opened().is_some() && window.rt.state.tab == Tab::Files);
}

#[test]
fn a_large_file_is_still_fast() {
    let text: String =
        (0..40_000).map(|it| format!("    let value_{it} = compute({it}); // a line\n")).collect();
    let mut window = Window::new(|app| {
        *app = scene("file");
        let content = Content::Text { text, version: "9".into() };
        app.hear(News::File(app.open.unwrap(), "src/log/writer.rs".into(), Ok(content)));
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
        window.click("/file-bar/back");
        window.until_shown("a Needle");
        window.click("/find-file/contents");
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

        window.click("/search/text/sidebar-search");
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
    });
}

#[test]
fn a_thread_without_a_project_gets_an_empty_folder() {
    with_daemon(|profile| {
        let mut window = Window::connected(profile);
        window.click("/aside/without");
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
fn the_actions_of_a_project_are_kept_and_started() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("say done");
        window.until(|app| app.thread().is_some());
        let project = window.rt.state.thread().unwrap().project.unwrap();
        window.show_project(project);
        window.click("/edit-actions");
        window.settle();
        window.click("/name-0");
        window.press(Key::Text("Mark".into()));
        window.press(Key::Enter);
        assert!(window.rt.state.editing.is_some(), "nothing to run yet");
        window.click("/command-0");
        window.press(Key::Text("echo > marked".into()));
        window.press(Key::Enter);
        window.until(|app| app.editing.is_none() && app.actions().len() == 1);

        window.act(2);
        assert!(window.rt.state.terminals.is_empty());
        window.act(1);
        window.wait("file", |_| folder.path().join("marked").exists());
        window.until(|app| app.own_terminals().count() == 1);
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
        window.click("/inbox/center/middle/notices/notice-1/actions/done");
        window.settle();
        // It waits beneath the list until it is brought back or the forge hears of it.
        assert!(window.rt.state.unread_notices() == 1 && window.rt.state.inbox.leaving.is_some());
        window.click("/inbox/center/middle/leaving/undo");
        window.settle();
        assert!(window.shows("Checks failed") && window.rt.state.inbox.leaving.is_none());
        window.click("/inbox/center/middle/notices/notice-2");
        window.settle();
        let app = &window.rt.state;
        assert!(!app.inbox.shown && app.issues.viewing == Some(7) && app.listed == Some(Listed::Issues));
        assert_eq!(app.unread_notices(), 1);
        // It is closed and so not among the open ones, but what is known of it is enough to show it.
        window.rt.update(|app, _| {
            let project = app.project().unwrap();
            app.issues_known(project, false, "", Ok(Vec::new()));
            let issue = Issue { number: 7, title: "Crash".into(), closed: true, ..Issue::default() };
            let detail = IssueDetail {
                issue: Some(Box::new(issue)),
                body: "It stops.".into(),
                ..IssueDetail::default()
            };
            app.issue_detail_known(project, 7, Ok(detail));
        });
        window.settle();
        assert!(window.shows("It stops.") && window.shows(texts().issue_reopen));
    });
}

#[test]
fn a_new_issue_starts_from_a_template_of_the_project() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        git(root, &["init", "--quiet", "--initial-branch", "main"]);
        let templates = root.join(".github").join("ISSUE_TEMPLATE");
        std::fs::create_dir_all(&templates).unwrap();
        let bug = "---\nname: Bug report\nabout: Something is broken\ntitle: \"[Bug] \"\n---\n\n## Steps\n";
        std::fs::write(templates.join("bug.md"), bug).unwrap();
        let mut window = Window::in_project(profile, root);
        window.rt.update(|app, _| {
            let project = app.project().unwrap();
            app.issues_of(project);
            app.issues_known(project, false, "", Ok(Vec::new()));
        });
        window.settle();
        window.click("/issues/controls/new");
        // The templates are read from the folder by the daemon, without the forge.
        window.until(|app| !app.issues.templates.is_empty());
        window.click("/issue-page/scroll/center/middle/form/templates/template-0");
        window.settle();
        let writing = window.rt.state.issues.writing.as_ref().unwrap();
        assert_eq!((writing.0.text.as_str(), writing.1.text.as_str()), ("[Bug] ", "## Steps"));
    });
}

#[test]
fn an_issue_is_read_and_work_on_it_starts_in_a_worktree() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        git(root, &["init", "--quiet", "--initial-branch", "main"]);
        git(root, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
        let mut window = Window::in_project(profile, root);
        window.until(|app| app.repository().is_some());
        // The forge is not asked here: what it would say comes in directly.
        window.rt.update(|app, _| {
            let project = app.project().unwrap();
            app.issues_of(project);
            let issue = Issue {
                number: 7,
                title: "Crash on start".into(),
                labels: vec!["bug".into()],
                ..Issue::default()
            };
            app.issues_known(project, false, "", Ok(vec![issue]));
        });
        window.settle();
        assert!(window.shows("Crash on start") && window.shows("bug"));
        window.click("/issues/issue-7");
        window.rt.update(|app, _| {
            let project = app.project().unwrap();
            let remark =
                Remark { author: "anna".into(), at: 0, body: "Also **here**".into(), review: None, on: None };
            let detail =
                IssueDetail { body: "It stops.".into(), remarks: vec![remark], ..IssueDetail::default() };
            app.issue_detail_known(project, 7, Ok(detail));
        });
        window.settle();
        assert!(window.shows("It stops.") && window.shows("anna") && window.shows("here"));
        // Renaming asks for the new title first.
        window.click("/issue/meta/rename-button");
        window.settle();
        assert_eq!(
            window.rt.state.issues.renaming.as_ref().map(|it| it.text.as_str()),
            Some("Crash on start")
        );
        window.click("/issue/title/cancel");
        window.settle();
        window.click("/issue/meta/work");
        window.settle();
        let app = &window.rt.state;
        assert!(app.apart && app.issues.viewing.is_none() && app.open.is_none());
        assert_eq!(app.draft().text, "Issue #7: Crash on start\n\nIt stops.");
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
        window.click("/form/actions/cancel");
        window.settle();
        assert!(!window.rt.state.releases.form.open && window.shows("Bold"));
    });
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
        window.click("/folder/move");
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
                window.click("/tools/scope-trigger/scope");
                window.settle();
                window.click_named(texts().add_project);
            }
            window.settle();
            window.click(way);
            window.settle();
            window.rt.state.making.as_mut().unwrap().parent = dir.path().to_owned();
            window.press(Key::Text(said.into()));
            window.press(Key::Enter);
            assert!(window.rt.state.making.is_none());
        };
        begin(&mut window, "/clone", from.to_str().unwrap());
        // The project may be told of just before the answer that ends the clone.
        window.until(|app| on(app, "tool") && app.clones.is_empty());
        assert_eq!(std::fs::read_to_string(dir.path().join("tool/file")).unwrap(), "one");
        // Somebody else's code is not trusted just because it is here.
        assert!(window.rt.state.untrusted().is_some());

        begin(&mut window, "/empty", "new one");
        window.until(|app| on(app, "new one"));
        assert!(dir.path().join("new one/.git").is_dir());

        // Nothing is written over.
        begin(&mut window, "/empty", "tool");
        window.until(|app| app.problem.is_some());
        assert_eq!(window.rt.state.problem.take().unwrap().reason, Some(Reason::FolderTaken));
        assert!(dir.path().join("tool/file").exists());
    });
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
    window.rt.update(|app, _| app.hear(News::Clones(running.clone())));
    window.settle();
    assert!(!shown(&window));
    // A lost connection ends only the waiting for it, and the daemon still names it afterwards.
    window.rt.update(|app, _| app.hear(News::from(Update::Resumed)));
    window.rt.update(|app, _| app.hear(News::Clones(running)));
    window.settle();
    assert!(shown(&window));
}

#[test]
fn marked_code_goes_into_the_message_with_its_place() {
    let mut window = Window::new(|app| *app = scene("file"));
    window.settle();
    assert!(!window.rt.elements().iter().any(|it| it.path.ends_with("/file-bar/quote")));
    let mut window = Window::new(|app| *app = scene("file-quote"));
    window.settle();
    window.click("/file-bar/quote");
    window.settle();
    let draft = &window.rt.state.draft().text;
    assert!(draft.starts_with("`src/log/writer.rs:21-25`\n```\n    pub fn line("), "{draft}");
    assert!(draft.ends_with("\n    }\n```\n\n"), "{draft}");
    window.press(Key::Text("Warum?".into()));
    assert!(window.rt.state.draft().text.ends_with("```\n\nWarum?"));
}

#[test]
fn an_image_is_shown_and_read_again_once_it_is_another() {
    let mut window = Window::new(|app| *app = scene("file-image"));
    window.settle();
    let shown = |window: &Window| window.rect("the image", |it| it.path.ends_with("/image/picture"));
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
        window.click("/file-bar/back");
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
        app.hear(News::File(app.open.unwrap(), "src/log/writer.rs".into(), Ok(content)));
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
fn files_and_addresses_in_a_terminal_open_with_the_command_key() {
    let mut window = Window::new(|app| {
        *app = scene("terminal");
        let pane = crucible_terminal::Pane::default();
        let output = b"see https://example.com/a.\r\n  --> log/writer.rs:3:5\r\n".to_vec();
        pane.sink(|| {})(TerminalData::Start { columns: 64, rows: 36, output });
        app.pane = app.pane.take().map(|it| (it.0, pane));
        app.files.list(Files { paths: vec!["src/log/writer.rs".into()], cut: false });
    });
    let [x, y, ..] = window.rect("the screen", |it| it.path.ends_with("/terminal/screen"));
    let lines =
        |window: &Window| window.rt.elements().iter().filter(|it| it.path.contains("/screen/link-")).count();
    window.rt.physical_input(rune::PhysicalInput::Modifiers(Mods { cmd: true, ..Mods::default() }));
    window.rt.pointer_move(x + 60.0, y + 8.0);
    window.frame();
    assert_eq!(lines(&window), 1);
    window.press_at(x + 60.0, y + 8.0);
    assert_eq!(window.rt.take_url_requests(), ["https://example.com/a"]);
    window.press_at(x + 70.0, y + 25.0);
    assert_eq!(window.rt.state.files.opened(), Some("src/log/writer.rs"));
    assert!(window.rt.state.tab == Tab::Files);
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
    let [x, y, _, height] =
        window.rect("the path", |it| it.text.as_deref().is_some_and(|it| it.contains("src/main.rs:4")));
    // Behind the sign of the file.
    window.press_at(x + 40.0, y + height / 2.0);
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

        let thread = window.rt.state.open.unwrap();
        window.rt.state.archive(thread);
        window.until(|app| app.state.threads[&thread].state == ThreadState::Archived);
        remove(&mut window);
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
        window.until(|app| !app.chat.working());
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
        let is_line = |key: &str| key.rsplit('/').next().is_some_and(|it| it.starts_with("slash-"));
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
    let mut window = Window::new(|app| *app = scene("agents"));
    window.settle();
    let ([list_x, list_y, ..], [detail_x, detail_y, ..]) =
        (place(&window, "/both/list"), place(&window, "/both/detail"));
    assert!(detail_x > list_x && detail_y == list_y, "beside it while there is room");
    // The first one is chosen until another is pressed.
    assert!(window.rt.elements().iter().any(|it| it.path.ends_with("/detail/login/rows/add")));
    let work = window.rt.state.accounts.iter().find(|it| it.own).unwrap().id.clone();
    window.click(&format!("/all/{work}"));
    window.settle();
    let has = |window: &Window, line: &str| window.rt.elements().iter().any(|it| it.path.ends_with(line));
    assert!(has(&window, "/state/rows/problem") && has(&window, "/login/rows/name"));
    assert!(has(&window, "/login/rows/remove") && !has(&window, "/login/rows/add"));
    // A model leaves the choice with its switch.
    let models = window.rt.state.accounts.iter().find(|it| it.id == work).unwrap().models.clone();
    window.click(&format!("/model-{work}-{}/choice", models[0].id));
    assert!(window.rt.state.hidden.contains(&(work.clone(), models[0].id.clone())));

    let mut narrow = Window::sized((900.0, 1600.0), |app| *app = scene("agents"));
    narrow.settle();
    let ([list_x, list_y, ..], [detail_x, detail_y, ..]) =
        (place(&narrow, "/both/list"), place(&narrow, "/both/detail"));
    assert!(detail_x == list_x && detail_y > list_y, "below it in a narrow window");
}

#[test]
fn settings_are_sorted_by_kind_and_put_back_to_the_usual() {
    let mut window = Window::sized((1280.0, 1400.0), |app| *app = scene("settings-changed"));
    window.settle();
    // Every page stands below the word for its kind, the first and the last kind need none.
    let top = |window: &Window, key: &str| window.rect(key, |it| it.path.ends_with(&format!("/{key}")))[1];
    let order = [
        "group-General/Appearance",
        "group-Agents/heading",
        "group-Agents/Agents",
        "group-Code/heading",
        "group-Code/Projects",
        "group-Code/SourceControl",
        "group-Connections/heading",
        "group-Connections/Environments",
        "group-Program/About",
    ];
    let places: Vec<_> = order.iter().map(|it| top(&window, it)).collect();
    assert!(places.windows(2).all(|it| it[0] < it[1]), "{places:?}");
    assert!(!window.rt.elements().iter().any(|it| it.path.ends_with("/group-General/heading")));

    // Only what differs from the usual offers to be put back.
    let offered = |window: &Window, line: &str| {
        window
            .rt
            .elements()
            .iter()
            .any(|it| !it.exiting && it.path.ends_with(&format!("/{line}/about/named/reset")))
    };
    assert!(offered(&window, "size") && offered(&window, "chat-width") && offered(&window, "motion"));
    assert!(!offered(&window, "brightness") && !offered(&window, "ligatures"));
    window.click("/size/about/named/reset");
    window.click("/motion/about/named/reset");
    window.settle();
    let settings = window.rt.state.settings;
    assert_eq!((settings.size, settings.lively, settings.chat_width), (100, false, ChatWidth::Wide));
    assert!(!offered(&window, "size") && offered(&window, "chat-width"));
}

#[test]
fn the_computer_says_what_it_brings_along() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.rt.state.show_page(Page::SourceControl);
        window.until(|app| app.machine.known.is_some());
        window.settle();
        let (status, tools) = window.rt.state.machine.known.clone().unwrap();
        // The tests themselves need Git.
        let git = tools.iter().find(|it| it.id == "git").and_then(|it| it.version.clone()).unwrap();
        assert!(window.shows("Git") && window.shows(&git));
        window.rt.update(|app, _| app.page = None);
        window.settle();
        window.rt.update(|app, _| app.show_page(Page::Environments));
        window.settle();
        assert_eq!(window.rt.state.page, Some(Page::Environments));
        assert!(window.shows(&status.version) && window.shows(texts().connected));
    });
}

#[test]
fn usage_is_split_by_what_caused_it() {
    let mut window = Window::sized((1280.0, 2400.0), |app| *app = scene("usage"));
    window.settle();
    let texts = texts();
    let causes = |window: &Window| {
        let elements = window.rt.elements();
        let rows = elements.iter().filter(|it| !it.exiting && it.path.contains("/causes/rows/cause-"));
        rows.filter(|it| it.path.rsplit('/').next().is_some_and(|it| it.starts_with("cause-"))).count()
    };
    let pick = |window: &mut Window, control: &str, parts: f32, choice: f32| {
        let [x, y, width, height] = window.rect(control, |it| it.path.ends_with(control));
        window.press_at(x + width / parts * (choice + 0.5), y + height / 2.0);
        window.frame();
    };
    // A sum of costs says what it is and what it leaves out.
    assert!(window.shows(texts.cost_estimate) && window.shows("Claude Code") && window.shows("Codex"));
    let unpriced = window.rt.elements().iter().any(|it| it.path.ends_with("/summary/sum/unpriced"));
    assert!(unpriced, "one agent names no price");
    assert_eq!(causes(&window), 2);
    for kind in ["input", "cache-read", "cache-write", "output"] {
        window.rect(kind, |it| it.path.ends_with(&format!("/parts/rows/{kind}")));
    }
    let bars = |window: &Window| {
        window
            .rt
            .elements()
            .iter()
            .filter(|it| !it.exiting && it.path.contains("/chart/bars/") && it.path.ends_with("/bar"))
            .count()
    };
    assert_eq!(bars(&window), 7);
    pick(&mut window, "/controls/period", 4.0, 0.0);
    assert_eq!((window.rt.state.spending.period, bars(&window)), (Period::Day, 24));

    pick(&mut window, "/controls/measure", 2.0, 1.0);
    assert_eq!(window.rt.state.spending.measure, Some(Measure::Tokens));
    assert!(!window.shows(texts.cost_estimate));
    // Tokens count every turn. What is left out belongs to the price beside them.
    let noted = |window: &Window, part: &str| {
        let ends = format!("/summary/{part}/unpriced");
        window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(&ends))
    };
    assert!(noted(&window, "beside") && !noted(&window, "sum"));

    // A thread that used something leads to itself.
    pick(&mut window, "/controls/period", 4.0, 3.0);
    pick(&mut window, "/by/cause", 5.0, 4.0);
    assert_eq!(window.rt.state.spending.cause, Cause::Thread);
    assert_eq!(causes(&window), window.rt.state.state.threads.len());
    window.click("/causes/rows/cause-0");
    window.settle();
    let app = &window.rt.state;
    assert!(app.page.is_none() && app.open.is_some());
}

#[test]
fn a_project_gone_to_from_its_usage_is_in_sight_in_the_list() {
    let mut window = Window::sized((1280.0, 620.0), |app| {
        *app = scene("usage");
        // Many projects, and those that used something stand last, below what the list shows.
        let known: Vec<ProjectId> = overview::projects(app).iter().map(|it| it.id).collect();
        let one = app.state.projects[&known[0]].clone();
        let mut order = Vec::new();
        for number in 0..24 {
            let id = ProjectId::new();
            let name = format!("project {number}");
            app.state.projects.insert(id, crucible_proto::Project { id, name, ..one.clone() });
            order.push(id);
        }
        order.extend(known);
        app.list.projects = order;
        app.list.order = overview::Order::Own;
        app.spending.cause = Cause::Project;
    });
    window.settle();
    window.rt.update(|_, tx| tx.scroll_into_view("cause-0"));
    window.settle();
    window.click("/causes/rows/cause-0");
    window.settle();
    let app = &window.rt.state;
    let chosen = app.in_front();
    let chosen = chosen.expect("the row led to its project");
    let place = overview::projects(&window.rt.state).iter().position(|it| it.id == chosen);
    assert!(place.is_some_and(|it| it >= 24), "{place:?}");
    let room = window.rect("projects", |it| it.path.ends_with("/column/full/threads"));
    let tile = window.rect("heading", |it| it.path.ends_with(&format!("/{chosen}/heading")));
    assert!(tile[1] >= room[1] && tile[1] + tile[3] <= room[1] + room[3], "{tile:?} in {room:?}");
}

#[test]
fn usage_counts_a_turn_towards_the_model_it_was_asked_with() {
    let mut window = Window::sized((1280.0, 2400.0), |app| {
        *app = scene("usage");
        app.spending.cause = Cause::Model;
    });
    window.settle();
    let texts = texts();
    let rows = |window: &Window| {
        let elements = window.rt.elements();
        let rows = elements.iter().filter(|it| !it.exiting && it.path.contains("/causes/rows/cause-"));
        rows.filter(|it| it.path.rsplit('/').next().is_some_and(|it| it.starts_with("cause-"))).count()
    };
    let before = rows(&window);
    assert!(!window.shows(texts.usage_by_model_detail), "every turn knows its model");

    // One turn was asked with a model that no thread has now.
    let set = |window: &mut Window, using: Option<Using>| {
        window.rt.update(|app, _| app.spending.known.as_mut().unwrap().1.last_mut().unwrap().using = using);
        window.settle();
    };
    set(&mut window, Some(Using { model: Some("another".to_owned()), effort: None }));
    assert_eq!(rows(&window), before + 1);

    // One from before its model was kept goes with its thread, and the page says so.
    set(&mut window, None);
    assert_eq!(rows(&window), before);
    assert!(window.shows(texts.usage_by_model_detail));

    // The same goes for how hard it was asked to think.
    window.rt.update(|app, _| app.spending.cause = Cause::Effort);
    window.settle();
    let before = rows(&window);
    assert!(window.shows(texts.usage_by_effort_detail) && !window.shows(texts.usage_by_model_detail));
    set(&mut window, Some(Using { model: None, effort: Some("unheard".to_owned()) }));
    assert_eq!(rows(&window), before + 1);
    assert!(window.shows("unheard") && !window.shows(texts.usage_by_effort_detail));
}

#[test]
fn the_choice_of_a_cause_never_covers_its_name() {
    for width in [1280.0, 820.0, 720.0] {
        let mut window = Window::sized((width, 2400.0), |app| *app = scene("usage"));
        window.settle();
        let name =
            window.rect("name", |it| it.path.contains("/by/") && it.path.ends_with("/about/named/name"));
        let choice = window.rect("choice", |it| it.path.ends_with("/by/cause"));
        let below = choice[1] >= name[1] + name[3];
        assert!(below || choice[0] >= name[0] + name[2], "{width}: {name:?} {choice:?}");
        assert!(choice[0] + choice[2] <= width, "{width}: {choice:?}");
    }
}

#[test]
fn the_smallest_window_shows_every_choice_of_the_settings_whole() {
    let inside = |width: f32, it: [f32; 4]| it[0] >= 0.0 && it[0] + it[2] <= width;
    // What is spent: both choices stay in sight, and neither covers the other.
    let mut window = Window::sized((720.0, 2400.0), |app| *app = scene("usage"));
    window.settle();
    let width = 720.0;
    let period = window.rect("period", |it| it.path.ends_with("/controls/period"));
    let measure = window.rect("measure", |it| it.path.ends_with("/measure"));
    assert!(inside(width, period) && inside(width, measure), "{period:?} {measure:?}");
    let apart = measure[1] >= period[1] + period[3] || measure[0] >= period[0] + period[2];
    assert!(apart, "{period:?} {measure:?}");
    let sum = window.rect("sum", |it| it.path.ends_with("/summary/sum"));
    let beside = window.rect("beside", |it| it.path.ends_with("/summary/beside"));
    assert!(
        inside(width, beside) && (beside[1] >= sum[1] + sum[3] || beside[0] >= sum[0] + sum[2]),
        "{sum:?} {beside:?}"
    );

    // The themes: fewer in a row, none over another.
    for (width, in_a_row) in [(720.0, 2), (1280.0, 3)] {
        let mut window = Window::sized((width, 1500.0), |app| *app = scene("windows-settings"));
        window.settle();
        let tile = |name: &str| window.rect(name, |it| it.path.ends_with(&format!("/cards/row-0/{name}")));
        let row: Vec<[f32; 4]> = ["Crucible", "Orchid", "Grove", "Ocean", "Ember", "Iris"]
            .into_iter()
            .filter(|name| window.rt.elements().iter().any(|it| it.path.ends_with(&format!("/row-0/{name}"))))
            .map(tile)
            .collect();
        assert_eq!(row.len(), in_a_row, "{width}");
        assert!(row.windows(2).all(|it| it[1][0] >= it[0][0] + it[0][2]), "{width}: {row:?}");
        assert!(row.iter().all(|it| inside(width, *it)), "{width}: {row:?}");

        // The colours of one's own theme: neither column covers the other.
        let mut window = Window::sized((width, 1500.0), |app| *app = scene("theme-own"));
        window.settle();
        let left = window.rect("left", |it| it.path.ends_with("/editor/colors/left"));
        let right = window.rect("right", |it| it.path.ends_with("/editor/colors/right"));
        assert!(
            right[1] >= left[1] + left[3] || right[0] >= left[0] + left[2],
            "{width}: {left:?} {right:?}"
        );
        assert!(inside(width, left) && inside(width, right), "{width}: {left:?} {right:?}");
    }
}

#[test]
fn usage_without_any_says_so() {
    let mut window = Window::new(|app| *app = scene("usage-empty"));
    window.settle();
    assert!(window.shows(texts().usage_none));
    assert!(!window.rt.elements().iter().any(|it| it.path.ends_with("/summary")));
}

#[test]
fn what_a_thread_used_is_asked_from_the_daemon() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.new_thread();
        window.send("say one two three");
        window
            .until(|app| app.open.is_some_and(|it| app.state.turns.contains_key(&it)) && !app.chat.working());
        let thread = window.rt.state.open.unwrap();
        window.click("/ways/usage");
        window.until(|app| app.spending.known.as_ref().is_some_and(|it| !it.1.is_empty()));
        assert_eq!(window.rt.state.page, Some(Page::Usage));
        let (_, turns) = window.rt.state.spending.known.clone().unwrap();
        assert!(turns.iter().all(|it| it.thread == thread && it.input > 0));
        window.settle();
        // The scripted agent names no price, and the page does not make one up.
        assert!(window.shows(texts().price_unknown));
    });
}

#[test]
fn settings_are_found_by_their_name() {
    let mut window = Window::sized((1280.0, 500.0), |app| *app = scene("settings"));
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
    window.press(Key::Escape);
    assert_eq!(window.rt.state.page, None);
}

#[test]
fn every_line_the_search_of_the_settings_leads_to_exists() {
    for page in Page::ALL {
        let window = Window::sized((1280.0, 6000.0), |app| {
            *app = scene("settings");
            app.show_page(page);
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
    window.press(Key::Text("puffer".into()));
    window.settle();
    // The answer at the end comes first, then what is further up.
    assert!(window.shows("2 / 2") && !window.shows("Der Schreiber puffert"));
    // The words are marked where they stand, not what holds them.
    let marks =
        |window: &Window| window.rt.elements().iter().filter(|it| !it.exiting && it.role == "mark").count();
    assert!(marks(&window) >= 1);
    window.press(Key::Enter);
    window.settle();
    assert!(window.shows("1 / 2") && window.shows("Der Schreiber puffert"));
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
    let written = |window: &Window| window.rt.state.draft().text.clone();
    window.click("/line/text/input");
    window.press(Key::Text("review".into()));
    window.press(Key::Enter);
    assert_eq!(written(&window), "/code-review ");
    window.press(Key::Text("main".into()));
    assert_eq!(written(&window), "/code-review main");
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
fn the_first_start_offers_what_the_agents_know_and_can_be_skipped() {
    let folder = tempfile::tempdir().unwrap();
    let remembering = || {
        Window::new(|app| {
            *app = scene("start");
            app.remember(folder.path()).unwrap();
        })
    };
    let mut window = remembering();
    assert!(window.shows("notizen") && window.shows("Codex is not signed in"));
    window.click("/opencode/line/install");
    window.click("/buttons/skip");
    assert!(!window.shows("notizen"));
    window.rt.state.save();
    assert!(!remembering().shows("notizen"), "it only comes once");
}

#[test]
fn projects_the_agents_know_are_added_as_chosen() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let roots = ["a", "b", "c"].map(|it| folder.path().join(it));
        roots.iter().for_each(|it| std::fs::create_dir(it).unwrap());
        let mut window = Window::linked(profile);
        window.rt.state.start.wanted = true;
        // The scripted agent has not worked anywhere.
        window.until(|app| app.start.known.as_ref().is_some_and(Vec::is_empty));
        let known = |it: &PathBuf| KnownProject { root: it.to_string_lossy().into(), agents: Vec::new() };
        window.rt.state.start.known = Some(roots.iter().map(known).collect());
        // Set from outside, which draws nothing by itself.
        window.command('b');
        window.click("/every/check");
        window.until(|app| app.start.chosen.len() == 3);
        window.rt.state.start.chosen.pop_first();
        window.click("/buttons/add");
        window.until(|app| app.state.projects.len() == 2);
        let name = |app: &App| app.state.projects.get(&app.project().unwrap()).unwrap().name.clone();
        assert_eq!(name(&window.rt.state), "b");
        assert_eq!(window.rt.state.problem, None);
        assert!(!window.rt.state.start.wanted);
    });
}

#[test]
fn what_is_pressed_is_large_enough_to_hit() {
    let mut found = std::collections::BTreeSet::new();
    for (name, _) in demo::SCENES {
        let mut window = Window::new(|app| *app = scene(name));
        for _ in 0..6 {
            window.frame();
        }
        let shown = |it: &&rune::ElementInfo| it.visible[2] > 0.5 && it.visible[3] > 0.5 && !it.disabled;
        for it in window.rt.elements().iter().filter(shown) {
            let pressed =
                matches!(it.role, "button" | "link" | "tab" | "checkbox" | "switch" | "menuitem" | "radio");
            // A line of code is lower than a target, and what stands in one is as high as the line.
            let in_code = it.path.contains("/rows/") || it.path.contains("/line/gutter/");
            // The kit draws the button that closes a dialog, alone in its corner.
            let of_kit = it.path.ends_with("-dialog/header/close");
            let [_, _, wide, high] = it.rect;
            let least = size::TARGET - 0.5;
            if pressed && !in_code && !of_kit && (wide < least || high < least) {
                let end: Vec<_> = it.path.rsplit('/').take(2).collect();
                found.insert(format!("{name}: {} {wide:.0}x{high:.0} {}", it.role, end.join(" in ")));
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn the_usage_shows_the_limits_a_subscription_reported_last() {
    let mut window = Window::new(|app| *app = scene("usage"));
    window.settle();
    let texts = texts();
    assert!(window.shows(texts.limit_five_hours) && window.shows("84 %") && window.shows(texts.limit_pace));
    assert!(window.shows(&format!("{}, Opus", texts.limit_week)));
    assert!(!window.shows(texts.limits_unknown));
    // Long after, the windows have started over, and what was reported then is not shown as now.
    window.rt.update(|app, _| app.spending.known.as_mut().unwrap().0 += 4 * 24 * 60 * 60 * 1000);
    window.settle();
    let old = window.rt.elements().into_iter().any(|it| {
        it.path.contains("/settings/inside/main/") && it.text.is_some_and(|it| it.contains("84 %"))
    });
    assert!(window.shows(texts.limit_old) && !old);
    // Where no agent reported any, the page says so.
    window
        .rt
        .update(|app, _| app.spending.known.as_mut().unwrap().1.iter_mut().for_each(|it| it.limits.clear()));
    window.settle();
    assert!(window.shows(texts.limits_unknown) && !window.shows(texts.limit_five_hours));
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
    let with = window.rt.elements().into_iter().filter(|it| it.path.contains("/used-up/with-")).count();
    assert!(with >= 1, "another agent is offered");
    let project = window.rt.state.thread().and_then(|it| it.project);
    window.click("/used-up/with-codex");
    window.settle();
    let app = &window.rt.state;
    assert!(app.open.is_none() && app.project() == project);
    assert_eq!(app.account().map(|it| it.id.as_str()), Some("codex"));
    // Codex has not used up its own, so nothing is offered there.
    assert!(!window.rt.elements().iter().any(|it| it.path.ends_with("/used-up")));
}

#[test]
fn a_new_thread_takes_another_agent_at_a_limit_only_where_that_is_wanted() {
    for wanted in [false, true] {
        let mut app = scene("used-up");
        let project = app.thread().and_then(|it| it.project);
        app.new_thread(project);
        app.account = Some("claude".into());
        app.settings.switch_on_limit = wanted;
        app.switch_if_used_up();
        let now = app.account().map(|it| it.id.clone());
        assert_eq!(now.as_deref(), Some(if wanted { "codex" } else { "claude" }));
    }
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
    assert!(label("at-claude").contains(&format!("{}: 84 %", texts.limits_used)), "{}", label("at-claude"));
    assert!(label("at-codex").contains("46 %"), "{}", label("at-codex"));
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
fn the_usage_says_what_is_used_of_every_limit_or_what_is_left() {
    let mut window = Window::sized((1280.0, 2400.0), |app| *app = scene("limits"));
    window.settle();
    let texts = texts();
    assert!(window.shows("84 %") && window.shows("46 %"));
    assert!(window.shows(&format!("{}, Opus", texts.limit_week)));
    window.click_text(texts.limits_left);
    window.settle();
    assert!(window.rt.state.settings.limits_left);
    assert!(window.shows("16 %") && window.shows("54 %") && !window.shows("84 %"));
}

#[test]
fn what_an_account_said_last_about_its_limits_counts() {
    let mut app = scene("limits");
    let codex =
        |app: &App| app.reported().into_iter().find(|it| it.account == "codex").map(|it| it.limits[0].used);
    assert_eq!(codex(&app), Some(Some(0.12)));
    // A turn after it was looked at said something newer.
    let thread = app.state.threads.values().find(|it| it.account == "codex").map(|it| it.id);
    let thread = thread.unwrap_or_else(|| {
        let first = app.state.threads.values_mut().next().unwrap();
        first.account = "codex".into();
        first.id
    });
    let at = app.accounts.iter().find(|it| it.id == "codex").unwrap().limits_at.unwrap() + 1;
    let limit = Limit {
        window: "five_hour".into(),
        lasts: None,
        used: Some(0.5),
        resets: None,
        warned: false,
        reached: false,
    };
    let turns = &mut app.spending.known.as_mut().unwrap().1;
    turns.push(SpentTurn { thread, at, limits: vec![limit], ..turns[0].clone() });
    assert_eq!(codex(&app), Some(Some(0.5)));
    // It did not name the week, which is still known from before.
    let week = |app: &App| app.reported().iter().any(|it| it.account == "codex" && it.limits.len() == 2);
    assert!(week(&app));
    // Without anything said, nothing is shown, and the line keeps what a day cost.
    app.spending.known = None;
    app.accounts.iter_mut().for_each(|it| it.limits.clear());
    assert!(app.reported().is_empty());
}

#[test]
fn the_palette_watches_a_pull_request_for_the_agent() {
    let mut window = Window::new(|app| *app = scene("pull-request"));
    window.settle();
    let thread = window.rt.state.open.unwrap();
    assert!(!window.rt.state.watches(thread));
    window.command('k');
    window.settle();
    window.press(Key::Text(texts().watch_pull.into()));
    window.settle();
    window.press(Key::Enter);
    window.settle();
    // The daemon watches it and says so in the thread, for every window.
    window.rt.update(|app, _| {
        let watching = Some(crucible_proto::Watching::default());
        app.state.threads.get_mut(&thread).unwrap().watching = watching;
    });
    assert!(window.rt.state.watches(thread));
}

#[test]
fn limits_that_are_told_only_when_asked_are_asked_again_now_and_then() {
    let mut app = scene("limits");
    let start = 1_000_000;
    app.recall_limits(start);
    assert_eq!(app.limits_asked, Some(start), "the start asks anyway");
    app.recall_limits(start + crate::limits::AGAIN - 1);
    assert_eq!(app.limits_asked, Some(start));
    app.recall_limits(start + crate::limits::AGAIN);
    assert_eq!(app.limits_asked, Some(start + crate::limits::AGAIN));
    // Without such an account there is nothing to ask.
    let mut app = scene("limits");
    app.accounts.iter_mut().for_each(|it| it.limits_at = None);
    app.recall_limits(start);
    assert_eq!(app.limits_asked, None);
}

#[test]
fn everything_to_press_is_big_enough_to_hit() {
    use rune::A11yAuditRule::SmallTarget;
    // In a line of code a button is as high as the line: its neighbours are lines, not other buttons (WCAG 2.5.8).
    // The one that puts a setting back has as much room around it. A text field is hit over the whole field, the audit measures only its line. The strip of the hue comes
    // from the kit at a fixed height. The parts of a time stand in one field, and only some languages have the last.
    let time = ["snooze-time-hour", "snooze-time-minute", "snooze-time-period"];
    let spared = [&["plus", "discard-section", "hue", "reset"][..], &time].concat();
    let mut found = Vec::new();
    // The gallery also shows the smallest size there is, which only stands where nothing else is near.
    for (name, _) in demo::SCENES.iter().filter(|it| it.0 != "gallery") {
        let mut window = Window::new(|app| *app = scene(name));
        for _ in 0..6 {
            window.frame();
        }
        let small = window.rt.a11y_audit_with(&rune::A11yAuditOptions::new()).into_iter();
        for it in small.filter(|it| {
            it.rule == SmallTarget && !it.role.contains("input") && !it.role.contains("combo-box")
        }) {
            let key = it.key.as_deref().unwrap_or("-");
            if !spared.contains(&key) {
                found.push(format!("{name}: {} {key} {}", it.role, it.detail));
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn the_pull_request_of_the_open_thread_says_its_state_and_checks() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("pull-request"));
    window.frame();
    let pull =
        |window: &Window| window.rt.elements().into_iter().find(|it| it.path.ends_with("/git/pull-line"));
    let label = pull(&window).and_then(|it| it.label).expect("the pull request is among the infos");
    let said =
        format!("#42, {}, {}, {}", texts.pull_open, (texts.checks_failed)(1), (texts.checks_passed)(3));
    assert!(label.contains(&said), "{label}");
    assert!(
        window
            .rt
            .elements()
            .iter()
            .any(|it| it.path.contains("/git/pull-line/") && it.path.ends_with("/checks"))
    );
    // What is said about another thread, and what was said once another one is open, is not shown.
    let open = window.rt.state.open.unwrap();
    let other = *window.rt.state.state.threads.keys().find(|it| **it != open).unwrap();
    let merged = window.rt.state.pull.clone().map(|(_, it)| Pull { state: PullState::Merged, ..it });
    window.rt.update(|app, _| app.pulled(other, merged.clone(), false));
    window.frame();
    assert!(pull(&window).and_then(|it| it.label).is_some_and(|it| it.contains(texts.pull_open)));
    window.rt.update(|app, _| app.open(other));
    window.frame();
    assert!(pull(&window).is_none());
    // Without one there is nothing.
    window.rt.update(|app, _| app.pulled(other, None, false));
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
fn the_ring_leads_to_what_fills_the_context_and_from_there_to_the_chat() {
    let mut window = Window::sized((1400.0, 1300.0), |app| {
        *app = scene("context");
        app.toggle_context();
        app.inspected.open = None;
    });
    assert!(!window.rt.state.reviewing);
    window.click("header/context");
    assert!(window.rt.state.reviewing && window.rt.state.tab == Tab::Context);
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

    // Whoever looks at it in one thread sees it in the next one too.
    let app = &mut window.rt.state;
    let other = app.state.threads.keys().copied().find(|it| Some(*it) != app.open).unwrap();
    app.open(other);
    assert_eq!(app.tab, Tab::Context);
    assert_eq!(app.inspected.open, None);
    window.click("header/context");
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
    assert!(app.reviewing && app.tab == Tab::Changes);
    // One file is shown among all that the thread changed.
    assert_eq!(app.review.source(), &Source::Thread);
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
        assert!(open(last).shows(&texts.open_with.replace("{}", shown)));
    }

    let mut window = open(None);
    assert!(window.shows("#42") && window.shows("Show the pull request"));
    window.click("/git/commit");
    window.settle();
    let app = &window.rt.state;
    assert!(app.reviewing && app.tab == Tab::Changes);
    assert!(app.leaving.as_ref().is_some_and(|it| it.message.is_some()));
}

#[test]
fn files_are_named_in_a_message() {
    let mut window = Window::new(|app| *app = scene("mention"));
    window.settle();
    let offered = |window: &Window| {
        let line = |it: &&ElementInfo| it.role == "option" && it.path.contains("/mentions/");
        window.rt.elements().iter().filter(line).filter_map(|it| it.label.clone()).collect::<Vec<_>>()
    };
    assert_eq!(offered(&window)[0], "docs/log.md");
    assert_eq!(offered(&window).len(), 4, "not the one outside of that folder");
    window.click("/line/text/input");
    window.rt.state.draft_mut().set_caret("Warum leert @log".len());
    window.press(Key::Text("/w".into()));
    window.settle();
    assert_eq!(offered(&window), ["src/log/writer.rs"]);
    window.press(Key::Enter);
    window.settle();
    assert_eq!(window.rt.state.draft().text, "Warum leert @src/log/writer.rs ");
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
    window.click("/mentions/lines/mention-0");
    assert!(window.rt.state.draft().text.ends_with(" @src/main.rs "));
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
        window.click("/rewound/bring-back");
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
fn what_ran_without_crucible_is_counted_once_it_is_allowed() {
    let texts = texts();
    let mut window = Window::sized((1280.0, 2400.0), |app| *app = scene("usage-ask"));
    window.settle();
    assert!(window.shows(texts.elsewhere_ask) && window.shows(texts.elsewhere_detail));
    let top = |window: &Window, name: &str| window.rect(name, |it| it.path.ends_with(name))[1];
    assert!(top(&window, "/elsewhere") < top(&window, "/overview"), "a question comes first");
    window.rect("allow", |it| it.path.ends_with("/of-claude/line/answer/allow"));

    let mut window = Window::sized((1280.0, 2400.0), |app| *app = scene("usage-elsewhere"));
    window.settle();
    assert!(window.shows(texts.elsewhere) && !window.shows(texts.elsewhere_ask));
    assert!(top(&window, "/elsewhere") > top(&window, "/overview"));
    window.rect("outside", |it| it.path.ends_with("/summary/beside/outside"));
    // A folder without a project stands for itself, and one in a project counts for it.
    assert!(window.shows("werkstatt") && window.shows("crucible"));
    for (cause, shown) in [(Cause::Model, "Opus 5.5"), (Cause::Thread, texts.elsewhere)] {
        window.rt.update(|app, _| app.spending.cause = cause);
        window.settle();
        let rows = window.rt.elements();
        let mut rows = rows.iter().filter(|it| it.path.contains("/causes/rows/cause-"));
        assert!(rows.any(|it| it.text.as_deref() == Some(shown)), "{shown}");
    }
}

/// The scripted agent with records of its own.
struct Recorded(PathBuf);

impl Provider for Recorded {
    fn account(&self) -> crucible_proto::Account {
        Scripted.account()
    }

    fn history(&self) -> Option<crucible_agent::history::History> {
        use crucible_agent::history::{Answer, Found, History, Reader, Tokens, key};
        struct Lines;
        impl Reader for Lines {
            fn marks(&self) -> &'static [&'static str] {
                &["answer"]
            }

            fn read(&mut self, line: &str, found: &mut Found) {
                let at = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64 - 60_000;
                let tokens = Tokens { output: 70, ..Tokens::default() };
                let (session, model) = ("s".into(), "claude-opus-5-5".into());
                let (effort, folder) = (None, Some("/code/elsewhere".into()));
                found.add(Answer {
                    key: key(line),
                    session,
                    at,
                    model,
                    effort,
                    folder,
                    tokens,
                    fast: false,
                    cost: None,
                    asked: 1,
                });
            }
        }
        Some(History { folders: vec![self.0.clone()], reader: || Box::new(Lines), price: |_| Some(2.0) })
    }

    fn open(
        &self,
        spec: &crucible_agent::SessionSpec,
        events: crucible_agent::Events,
    ) -> anyhow::Result<Box<dyn crucible_agent::Session>> {
        Scripted.open(spec, events)
    }
}

#[test]
fn records_are_read_when_the_person_allows_it_and_no_longer_when_not() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("records");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("one.jsonl"), "answer 1\nanswer 2\n").unwrap();
    with_agent(Profile::new(dir.path().join("data")), Arc::new(Recorded(folder)), |profile| {
        let mut window = Window::connected(profile);
        window.click("/ways/usage");
        window.until(|app| !app.accounts.is_empty() && app.spending.elsewhere.is_some());
        window.settle();
        let uses = |app: &App| app.spending.elsewhere.as_ref().map_or(0, |it| it.uses.len());
        assert_eq!(uses(&window.rt.state), 0, "nobody allowed it");
        window.click("/of-scripted/line/answer/allow");
        window.until(|app| uses(app) == 1);
        window.settle();
        assert!(window.shows(texts().elsewhere));
        let sum = &window.rt.state.spending.elsewhere.as_ref().unwrap().uses[0];
        assert_eq!((sum.turns, sum.output, sum.cost), (2, 140, Some(4.0)));
        // It stands at the end now, below what is in sight.
        window.rt.update(|_, tx| tx.scroll_into_view("of-scripted"));
        window.settle();
        window.click("/of-scripted/line/choice");
        window.until(|app| uses(app) == 0);
        let records = &window.rt.state.spending.elsewhere.as_ref().unwrap().records;
        assert_eq!(records[0].allowed, Some(false));
    });
}

#[test]
fn a_branch_goes_from_its_commits_to_a_merged_pull_request() {
    let texts = texts();
    let has = |window: &Window, end: &str| window.rt.elements().iter().any(|it| it.path.ends_with(end));
    let mut window = Window::new(|app| *app = scene("pull-next"));
    window.settle();
    assert!(window.shows(&(texts.without_pull)(1)));
    window.click("/commit/status/pull");
    window.settle();
    let title = |app: &App| app.leaving.as_ref()?.pull.as_ref().map(|it| it.title.text.clone());
    let only = window.rt.state.leaving.as_ref().unwrap().found.beyond[0].title.clone();
    assert_eq!(title(&window.rt.state), Some(only), "a single commit says what it is about");
    window.press(Key::Text("Fix: ".into()));
    assert!(title(&window.rt.state).unwrap().contains("Fix: "), "the title has the keyboard");
    window.click("/actions/cancel");
    window.settle();
    assert!(!has(&window, "/actions/open") && window.shows(&(texts.without_pull)(1)));

    // A branch started for an issue closes it, which links them on the forge.
    window.rt.update(|app, _| {
        let thread = app.open.unwrap();
        app.state.threads.get_mut(&thread).unwrap().branch = Some("crucible/issue-7-crash-a1b2c3".into());
    });
    window.click("/commit/status/pull");
    window.settle();
    let body = window.rt.state.leaving.as_ref().unwrap().pull.as_ref().unwrap().body.text.clone();
    assert_eq!(body, "Closes #7");
    window.click("/actions/cancel");
    window.settle();

    // Nobody is asked to open one that the forge would not take, or that names an agent as an author.
    window.rt.update(|app, _| app.no_pull = None);
    window.settle();
    assert!(!has(&window, "/commit/status/pull"));
    window.rt.update(|app, _| {
        app.no_pull = app.open;
        app.leaving.as_mut().unwrap().found.beyond[0].credits_agent = true;
    });
    window.settle();
    assert!(!has(&window, "/commit/status/pull"));

    // An open one is merged after a question, a draft is made ready first.
    let mut window = Window::new(|app| *app = scene("pull-waiting"));
    window.settle();
    window.click("/commit/status/merge");
    window.settle();
    assert!(window.shows(&(texts.checks_failed)(1)) && window.shows(texts.merge_squash));
    window.click_text(texts.merge_rebase);
    window.settle();
    assert_eq!(window.rt.state.leaving.as_ref().unwrap().merging, Some(Merging::Rebase));
    let thread = window.rt.state.open.unwrap();
    let (_, pull) = window.rt.state.pull.clone().unwrap();
    let merged = Pull { state: PullState::Merged, ..pull.clone() };
    window.rt.update(|app, _| app.acted_on_pull(thread, Ok(Some(merged.clone()))));
    window.settle();
    assert!(!has(&window, "/commit") && window.rt.state.leaving.as_ref().unwrap().merging.is_none());
    let draft = Pull { state: PullState::Draft, ..pull };
    window.rt.update(|app, _| app.pulled(thread, Some(draft.clone()), false));
    window.settle();
    assert!(window.shows(texts.pull_ready) && !has(&window, "/commit/status/merge"));
}

#[test]
fn a_pull_request_has_a_page_with_what_was_said_its_checks_and_files() {
    let texts = texts();
    let mut window = Window::sized((1280.0, 1000.0), |app| *app = scene("pulls-detail"));
    window.settle();
    window.click("/pull-42/detail/actions/page");
    window.settle();
    assert_eq!(window.rt.state.pulls.viewing, Some(42));
    assert!(window.shows("#42") && window.shows("Does this also hold if the disk is full?"));
    assert!(!window.shows("Daemon and CLI (macos-latest)"));
    window.click("/pull-page/head/tabs/checks-tab");
    window.settle();
    assert!(
        window.shows("Daemon and CLI (macos-latest)")
            && !window.shows("Does this also hold if the disk is full?")
    );
    // Without a daemon the files are not asked for, and nothing else comes in their place.
    window.click("/pull-page/head/tabs/files-tab");
    window.settle();
    assert_eq!(window.rt.state.pulls.tab, crate::pulls::PullTab::Files);
    let project = window.rt.state.pulls_project().unwrap();
    let changes = Changes { patch: crate::demo::CHANGES.into(), ..Changes::default() };
    window.rt.update(|app, _| app.pull_diff_known(project, 41, Ok(changes.clone())));
    window.settle();
    assert!(window.rt.state.pulls.files.totals().is_none());
    window.rt.update(|app, _| app.pull_diff_known(project, 42, Ok(changes)));
    window.settle();
    assert!(window.rt.state.pulls.files.totals().is_some());
    // Only the changes of a thread can be chosen from.
    assert!(!window.shows(texts.changes_all));
    window.click("/pull-page/head/back");
    window.settle();
    assert_eq!(window.rt.state.pulls.viewing, None);
    assert!(window.shows("Keep what was typed"));
}

#[test]
fn the_head_of_a_pull_request_copies_its_branches_and_leads_to_its_checks() {
    let clipboard = rune::clipboard::memory();
    let mut window = Window::sized((1280.0, 1000.0), |app| *app = scene("pull-page"));
    window.rt.use_clipboard(&clipboard);
    window.settle();
    let meta = "/pull-page/head/meta";
    window.click(&format!("{meta}/branches/head/copy"));
    assert_eq!(clipboard.text().unwrap().as_str(), "fix/logger-flush");
    window.click(&format!("{meta}/branches/base/copy"));
    assert_eq!(clipboard.text().unwrap().as_str(), "main");
    assert!(window.shows(&(texts().checks_failed)(1)));
    window.click(&format!("{meta}/actions/checks-summary"));
    window.settle();
    assert_eq!(window.rt.state.pulls.tab, crate::pulls::PullTab::Checks);
}

#[test]
fn a_review_of_a_pull_request_is_written_beside_its_changes() {
    let texts = texts();
    let mut window = Window::sized((1280.0, 900.0), |app| *app = scene("pull-files"));
    window.settle();
    // With nothing said only an approval can be sent.
    assert!(window.shows(texts.review_send) && !window.rt.state.can_send_review());
    window.rt.update(|app, _| app.pulls.verdict = Verdict::Approve);
    assert!(window.rt.state.can_send_review());
    window.rt.update(|app, _| {
        app.pulls.verdict = Verdict::Comment;
        app.pulls.files.set_comments(vec![crate::demo::remark_on_line()]);
    });
    window.settle();
    assert!(window.rt.state.can_send_review() && window.shows(&(texts.comments)(1)));
    // Without a link to the daemon nothing goes out.
    window.click("/review/line/send");
    window.settle();
    assert!(!window.rt.state.pulls.sending);
    let project = window.rt.state.pulls_project().unwrap();
    window.rt.update(|app, _| app.reviewed(project, 41, Ok(())));
    window.settle();
    assert!(!window.shows(texts.review_sent));
    window.rt.update(|app, _| app.reviewed(project, 42, Err(Reason::NoForgeLogin.into())));
    window.settle();
    assert_eq!(window.rt.state.pulls.files.comments().len(), 1);
    window.rt.update(|app, _| app.reviewed(project, 42, Ok(())));
    window.settle();
    assert!(window.shows(texts.review_sent) && window.rt.state.pulls.files.comments().is_empty());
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
fn discussions_on_lines_are_answered_and_settled_on_the_page_of_a_pull_request() {
    let texts = texts();
    let mut window = Window::sized((1280.0, 1200.0), |app| *app = scene("pull-page"));
    window.settle();
    // Settled ones wait behind the filter, and a remark on a line is said only in its discussion.
    assert!(window.shows("Good catch") && !window.shows("flush_on_exit"));
    let said = |window: &Window, text: &str| {
        window
            .rt
            .elements()
            .iter()
            .filter(|it| it.text.as_deref().is_some_and(|it| it.contains(text)))
            .count()
    };
    assert_eq!(said(&window, "Flush before the lock goes."), 1);
    window.rt.update(|app, _| app.pulls.settled_too = true);
    window.settle();
    assert!(window.shows("flush_on_exit") && window.shows(texts.discussion_reopen));

    window.click("/discussion-T1/acts/to-answer");
    window.settle();
    assert_eq!(window.rt.state.pulls.answering.as_ref().map(|it| it.0.as_str()), Some("T1"));
    window.rt.key(KeyEvent::from(Key::Text("Moved.".into())));
    window.settle();
    assert_eq!(window.rt.state.pulls.answering.as_ref().unwrap().1.text, "Moved.");
    let project = window.rt.state.pulls_project().unwrap();
    window.rt.update(|app, _| app.discussed(project, 42, "T1", Err(Reason::NoForgeLogin.into())));
    window.settle();
    // What failed is said there, and the answer stays to be sent again.
    assert!(window.rt.elements().iter().any(|it| it.path.ends_with("/discussion-T1/failed")));
    assert!(window.rt.state.pulls.answering.is_some());
    window.rt.update(|app, _| app.discussed(project, 42, "T1", Ok(())));
    window.settle();
    assert!(window.rt.state.pulls.answering.is_none() && window.rt.state.pulls.discussed.is_none());
}

#[test]
fn reviewers_assignees_labels_and_the_milestone_are_chosen_on_the_page_of_a_pull_request() {
    let texts = texts();
    let mut window = Window::sized((1280.0, 1200.0), |app| *app = scene("pull-page"));
    window.settle();
    assert!(window.shows(texts.facet_reviewers) && window.shows("v0.5") && window.shows(texts.facet_none));
    // Without a link to the daemon the options are not asked for, and the choice still opens.
    window.click("/facets/labels/choose-labels-trigger/change");
    window.settle();
    assert_eq!(window.rt.state.pulls.choosing, Some(PullFacet::Labels));
    let project = window.rt.state.pulls_project().unwrap();
    let options = PullOptions {
        people: vec!["ana".into(), "bob".into()],
        labels: vec!["docs".into(), "bug".into()],
        milestones: vec!["v0.5".into()],
    };
    window.rt.update(|app, _| app.pull_options_known(project, Ok(options)));
    window.settle();
    assert!(window.shows("docs"));
    window.click_text("docs");
    window.settle();
    // Nothing went out, so nothing waits.
    assert!(!window.rt.state.pulls.editing);
    window.rt.update(|app, _| app.pulls.editing = true);
    window.rt.update(|app, _| app.pull_edited(project, 42, Err(Reason::NoForgeLogin.into())));
    window.settle();
    assert!(!window.rt.state.pulls.editing);
    assert!(window.rt.elements().iter().any(|it| it.path.ends_with("/facets/failed")));
}

#[test]
fn a_pull_request_is_merged_from_its_page_after_the_user_says_yes() {
    let texts = texts();
    let mut window = Window::sized((1280.0, 1600.0), |app| *app = scene("pull-page"));
    window.settle();
    assert!(window.shows(texts.merge_clean) && window.shows(texts.delete_branch_after));
    // A merge is not taken back, so the first click only asks.
    window.click("/rows/merge-actions/merge");
    window.settle();
    assert!(window.rt.state.pulls.confirming);
    assert!(window.shows(&texts.merge_into.replacen("{}", "#42", 1).replacen("{}", "main", 1)));
    window.click("/rows/merge-actions/cancel");
    window.settle();
    assert!(!window.rt.state.pulls.confirming);
    // Its branch is kept if the user says so.
    window.click_text(texts.delete_branch_after);
    window.settle();
    assert!(window.rt.state.pulls.keep_branch);
    // What comes back from the daemon: a failure is said, a merge leaves the page as merged.
    let project = window.rt.state.pulls_project().unwrap();
    let act = MergeAct::Merge { how: Merging::Squash, delete: false };
    window.rt.update(|app, _| app.pulls.merging = Some(act));
    window.rt.update(|app, _| app.merged_on_page(project, 42, act, Err(Reason::NoForgeLogin.into())));
    window.settle();
    assert!(window.rt.state.pulls.merging.is_none());
    assert!(window.rt.elements().iter().any(|it| it.path.ends_with("/merge/rows/failed")));
    window.rt.update(|app, _| app.merged_on_page(project, 42, act, Ok(())));
    window.settle();
    assert!(window.shows(texts.pull_merged) && !window.shows(texts.merge_clean));
    // Blocked, it can only be merged by itself, and behind, its branch can be updated.
    window.rt.update(|app, _| {
        if let Some(Ok(known)) = &mut app.pulls.known {
            known.iter_mut().for_each(|it| it.state = PullState::Open);
        }
        if let Some((_, Ok(detail))) = &mut app.pulls.detail
            && let Some(merge) = &mut detail.merge
        {
            (merge.state, merge.can_update) = (MergeState::Behind, true);
        }
    });
    window.settle();
    assert!(
        window.shows(texts.update_branch)
            && window.shows(texts.merge_auto)
            && !window.shows(texts.merge_clean)
    );
    window.rt.update(|app, _| {
        if let Some((_, Ok(detail))) = &mut app.pulls.detail
            && let Some(merge) = &mut detail.merge
        {
            (merge.state, merge.auto) = (MergeState::Blocked, Some(Merging::Rebase));
        }
    });
    window.settle();
    assert!(window.shows(&texts.merge_auto_on.replacen("{}", texts.merge_rebase, 1)));
    assert!(window.shows(texts.merge_auto_off) && !window.shows(texts.update_branch));
}

#[test]
fn a_branch_that_github_guards_is_named_before_anything_is_committed() {
    let texts = texts();
    let mut window = Window::sized((1200.0, 800.0), |app| *app = scene("commit-guarded"));
    window.settle();
    assert!(window.shows(&texts.guarded_pulls_only.replacen("{}", "main", 1)));
    // The thread has a branch of its own already, so there is nowhere else to go.
    assert!(!window.shows(texts.guarded_branch_off));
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
fn the_log_of_a_failed_check_is_shown_and_handed_to_an_agent() {
    let texts = texts();
    let mut window = Window::sized((1280.0, 1400.0), |app| *app = scene("pulls-detail"));
    window.settle();
    // Only the failed check of GitHub Actions has one.
    assert!(window.shows(texts.show_log));
    window.click("/check-0/log");
    window.settle();
    // Without a link to the daemon nothing is asked, and nothing waits.
    assert!(window.rt.state.pulls.log.is_none());

    let mut window = Window::sized((1280.0, 1400.0), |app| *app = scene("pulls-log"));
    window.settle();
    assert!(window.shows(texts.hide_log) && window.shows(texts.fix_with_agent));
    window.rt.update(|app, _| app.log_known("https://other", Ok("not this".into())));
    window.settle();
    assert!(!window.shows("not this"));
    window.click("/found/buttons/fix");
    window.settle();
    let draft = window.rt.state.draft().text.clone();
    assert!(draft.contains("Daemon and CLI (windows-latest)") && draft.contains("#42"), "{draft}");
    assert!(draft.contains("Process completed with exit code 101."));
    assert!(window.rt.state.open.is_none() && window.rt.state.page.is_none());
}

#[test]
fn filters_are_chips_and_the_chosen_one_counts_what_it_shows() {
    let mut window = Window::sized((1000.0, 900.0), |app| *app = scene("issues"));
    window.settle();
    let count = |window: &Window, at: usize| {
        let end = format!("/controls/state/chip-{at}/count");
        window.rt.elements().into_iter().find(|it| it.path.ends_with(&end)).and_then(|it| it.text)
    };
    assert_eq!(count(&window, 0).as_deref(), Some("3"));
    assert_eq!(count(&window, 1), None);
    window.click("/controls/state/chip-1");
    window.settle();
    assert!(window.rt.state.issues.closed);
    // The closed ones are not known yet, so nothing is counted.
    assert_eq!((count(&window, 0), count(&window, 1)), (None, None));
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
fn a_computer_is_shut_down_only_after_asking_and_says_which_agents_stop() {
    let mut window = Window::sized((1000.0, 2400.0), |app| *app = scene("environments"));
    window.settle();
    let texts = texts();
    // Only one that answers can be shut down.
    let found = |window: &Window, end: &str| {
        window
            .rt
            .elements()
            .into_iter()
            .filter(|it| it.path.ends_with(end))
            .map(|it| it.path)
            .collect::<Vec<_>>()
    };
    let downs = found(&window, "/shut-down");
    assert_eq!(downs.len(), 1);
    assert!(downs[0].contains("machine-0") && found(&window, "/restart").len() == 1);
    window.click(&downs[0]);
    window.settle();
    assert!(window.shows(&format!("{}: anna@server", texts.shut_down_machine)));
    assert!(!window.shows(&(texts.turns_broken_off)(1)));
    window.click(&found(&window, "/cancel")[0]);
    window.settle();
    assert!(!window.shows(&format!("{}: anna@server", texts.shut_down_machine)));
    // An agent starts to work there. Shutting down now stops it, and the dialog says so.
    let thread = *window
        .rt
        .state
        .state
        .threads
        .keys()
        .find(|it| {
            window.rt.state.working_on("anna@server") == 0 && {
                let homes = &window.rt.state.others.homes;
                homes.of(crate::others::Thing::Thread(**it)).as_deref() == Some("anna@server")
            }
        })
        .unwrap();
    let turn = Turn {
        at: None,
        id: TurnId::new(),
        thread,
        state: TurnState::Running,
        started: window.rt.state.now,
        ended: None,
        usage: None,
        error: None,
        on_its_own: false,
        shared: false,
        compacts: false,
        using: None,
    };
    let event = Box::new(Update::Event { seq: 2, event: Event::Turn(turn) });
    window.rt.update(|app, _| app.hear(News::Other("anna@server".into(), event)));
    assert_eq!(window.rt.state.working_on("anna@server"), 1);
    window.settle();
    window.click(&found(&window, "/restart")[0]);
    window.settle();
    assert!(window.shows(&format!("{}: anna@server", texts.restart_machine)));
    assert!(window.shows(&(texts.turns_broken_off)(1)));
}

#[test]
fn a_computer_that_sleeps_is_woken_by_hand_or_by_what_is_sent_to_it() {
    let mut window = Window::sized((1000.0, 2500.0), |app| *app = scene("environments"));
    window.settle();
    let laptop = |window: &Window| {
        window.rt.state.others.all.iter().find(|it| &*it.address == "laptop").unwrap().reach.clone()
    };
    assert!(matches!(laptop(&window), Reach::Lost(_)));
    // Only the one that sleeps can be woken.
    let wakes: Vec<_> = window.rt.elements().into_iter().filter(|it| it.path.ends_with("/wake")).collect();
    assert_eq!(wakes.len(), 1);
    assert!(wakes[0].path.contains("machine-1"));
    let path = wakes[0].path.clone();
    window.click(&path);
    assert_eq!(laptop(&window), Reach::Connecting);
    window.settle();
    assert!(!window.rt.elements().iter().any(|it| it.path.ends_with("/wake")));
    // It falls asleep again before it was reached. Sending to it wakes it too.
    let reason = "gone".to_owned();
    window
        .rt
        .update(|app, _| app.hear(News::Other("laptop".into(), Box::new(Update::Disconnected { reason }))));
    let other = window.rt.state.others.all.iter().find(|it| &*it.address == "laptop").unwrap();
    assert!(App::wakeable(other).is_some());
}

#[test]
fn each_computer_says_how_busy_it_is_and_keeps_saying_it_while_away() {
    let mut window = Window::sized((1000.0, 1600.0), |app| *app = scene("environments"));
    window.settle();
    let texts = texts();
    assert!(window.shows(&texts.load_cpu.replacen("{}", "12", 1)) && window.shows("Windows 11 Pro"));
    assert!(window.shows(&texts.load_cpu.replacen("{}", "64", 1)) && window.shows("Linux (Debian 13)"));
    // The server goes away. What it said last stays, with the address that wakes it.
    let server: std::sync::Arc<str> = "anna@server".into();
    let reason = "gone".to_owned();
    window
        .rt
        .update(|app, _| app.hear(News::Other(server.clone(), Box::new(Update::Disconnected { reason }))));
    window.rt.update(|app, _| app.hear(News::OtherLoad(server.clone(), Err(Reason::Unknown.into()))));
    window.settle();
    let woken = texts.woken_by.replacen("{}", "a8:a1:59:12:34:56", 1);
    assert!(window.shows("Linux (Debian 13)") && window.shows(&woken));
    assert!(!window.shows(&texts.load_cpu.replacen("{}", "64", 1)));
    let other = window.rt.state.others.all.iter().find(|it| it.address == server).unwrap();
    assert_eq!(other.load.as_ref().unwrap().wake, ["a8:a1:59:12:34:56"]);
}

#[test]
fn the_pull_requests_of_a_project_are_listed_on_its_page() {
    let texts = texts();
    let mut window = Window::sized((1280.0, 1400.0), |app| *app = scene("pulls"));
    window.settle();
    assert!(window.shows("Keep what was typed") && window.shows(texts.review_approved));
    assert!(window.shows(&texts.pull_conflicts.replace("{}", "main")));
    let project = window.rt.state.project().unwrap();
    window.click("/pull-42/line");
    assert_eq!(window.rt.state.pulls.open, Some(42));
    let detail = |body: &str| PullDetail { body: body.into(), ..PullDetail::default() };
    window.rt.update(|app, _| app.pull_detail_known(project, 41, Ok(detail("about another one"))));
    window.settle();
    assert!(!window.shows("about another one"));
    window.rt.update(|app, _| app.pull_detail_known(project, 42, Ok(detail("why it is so"))));
    window.settle();
    assert!(window.shows("why it is so"));
    window.click("/pull-42/line");
    window.settle();
    assert!(!window.shows("why it is so"));
    // An answer for the other kind does not end up in this one.
    window.rt.update(|app, _| app.pulls_known(project, true, Ok(Vec::new())));
    window.settle();
    assert!(window.shows("Keep what was typed"));
    window.click("/controls/state/chip-1");
    window.rt.update(|app, _| app.pulls_known(project, true, Ok(Vec::new())));
    window.settle();
    assert!(window.shows(texts.no_ended_pulls) && !window.shows("Keep what was typed"));

    // One button leads there from a conversation.
    let mut window = Window::new(|app| *app = scene("windows-project"));
    window.settle();
    window.click("/ways/pulls");
    window.settle();
    assert!(window.rt.state.open.is_none() && window.rt.state.listed == Some(Listed::Pulls));
    window.rect("the list", |it| it.path.ends_with("/project/pulls"));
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
        let path = format!("/browser-bar/{name}");
        elements.iter().find(|it| it.path.ends_with(&path)).unwrap_or_else(|| panic!("no {name}")).disabled
    };
    // The page came from another, and nothing came after it.
    assert!(!button("back") && button("forward"));
    assert!(window.shows("http://localhost:5173/settings"));
    assert!(window.shows("Writer"));
    // Agents may not use it, so there is nothing to take over.
    assert!(!window.shows(texts().browser_take_control));
    window.rt.update(|app, _| app.machine.groups_off = Some(Vec::new()));
    window.settle();
    window.click("/browser-bar/control");
    window.settle();
    assert!(window.rt.state.browser.controlled && window.shows(texts().browser_held));
    // As a phone: the page is that wide, stands in the middle, and a press at its left edge is at 0.
    window.click("/browser-bar/browser-view-trigger");
    window.settle();
    assert!(window.shows(texts().browser_dark) && window.shows("125 %"));
    window.click("/width-phone");
    window.settle();
    assert_eq!(window.rt.state.browser.size.0, 390);
    let place = window.rect("page", |it| it.path.ends_with(crate::browser::PAGE));
    let (x, _) = window.rt.state.in_page((place[2] - 390.0) / 2.0, 10.0);
    assert!(x.abs() < 0.5, "{x}");
    // At twice the size, the page has half the points.
    window.rt.update(|app, _| {
        app.view_browser(crate::browser::View { zoom: 2.0, ..crate::browser::View::default() })
    });
    window.settle();
    assert_eq!(window.rt.state.browser.size.0, (place[2] / 2.0).round() as u32);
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
        window.rt.update(|app, tx| app.show_tab(crate::tabs::Tab::Browser, tx));
        window.until(|app| app.browser.pixels.size().0 > 0);
        let title = |app: &App| app.browser.live.lock().unwrap().page.title.clone();
        window.rt.update(|app, _| app.browser.address = rune::TextEdit::new(""));
        window.click("/browser-address");
        let page = "data:text/html,<title>Ready</title><body style='margin:0;height:100vh' \
                    onmousedown=\"document.title='Pressed'\" onkeydown=\"document.title='Key '+event.key\">";
        window.rt.key(KeyEvent::from(Key::Text(page.into())));
        window.frame();
        window.rt.key(KeyEvent::from(Key::Enter));
        window.until(|app| title(app) == "Ready");
        assert!(window.rt.state.browser.address.text.starts_with("data:text/html"));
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
        let phone = crate::browser::View { width: crate::browser::Width::Phone, dark: Some(true), zoom: 1.0 };
        window.rt.update(move |app, _| app.view_browser(phone));
        window.until(|app| title(app) == "390 dark 5");
        let fit = crate::browser::View { width: crate::browser::Width::Fit, dark: Some(false), zoom: 2.0 };
        window.rt.update(move |app, _| app.view_browser(fit));
        window.until(|app| title(app).ends_with(" light 0"));
        let seen: u32 = title(&window.rt.state).split(' ').next().unwrap().parse().unwrap();
        assert!(seen.abs_diff(wide / 2) <= 1, "{seen} of {wide}");
        // As a click on a port of a program opens it: in a new tab, shown at once.
        let opened = "data:text/html,<title>Opened</title>".to_owned();
        window.rt.update(move |app, tx| app.open_in_browser(opened, tx));
        window.until(|app| title(app) == "Opened");
        window.until(|app| app.browser.tabs.len() >= 2);
    });
}
