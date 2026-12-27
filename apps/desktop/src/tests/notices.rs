//! What the user hears of outside of the open thread, what they are asked before, and the keys that quit.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crucible_client::Update;
use crucible_proto::*;
use rune::{Key, KeyEvent, Mods, QuitKeyEvent, QuitKeyResponse, Shell};

use super::{Window, scene, texts};
use crate::app::App;
use crate::notices::{Say, Tells, Told, Wanted, Why};
use crate::quitting::Quits;
use crate::settings::{Hours, Page, Settings};
use crate::sounds::Sound;
use crate::sure::{Doubt, Sure};
use crate::toasts::Tone;

/// What a window would tell the system.
fn listen(app: &mut App) -> Rc<RefCell<Vec<Say>>> {
    let said = Rc::new(RefCell::new(Vec::new()));
    let log = said.clone();
    app.teller = Some(Box::new(move |it| log.borrow_mut().push(it)));
    said
}

fn hear(app: &mut App, event: Event) {
    app.hear(Update::Event { seq: 20, event }.into());
}

/// A thread at work, with no message waiting, that is brought to its end again and again.
struct Working {
    turn: Turn,
    title: String,
}

impl Working {
    fn new(app: &mut App) -> Self {
        let thread = app.open.unwrap();
        app.state.threads.get_mut(&thread).unwrap().queue.clear();
        Self { turn: app.state.turns[&thread].clone(), title: app.thread().unwrap().title.clone() }
    }

    fn end(&self, app: &mut App, state: TurnState) {
        app.state.turns.insert(self.turn.thread, self.turn.clone());
        let event = Event::Turn(Turn { state, ..self.turn.clone() });
        // The second time nothing changes any more.
        hear(app, event.clone());
        hear(app, event);
    }

    fn told(&self, why: Why) -> Told {
        Told { thread: self.turn.thread, title: self.title.clone(), why }
    }
}

#[test]
fn the_system_tells_what_the_user_does_not_see() {
    let mut app = scene("working");
    let said = listen(&mut app);
    let work = Working::new(&mut app);
    let thread = work.turn.thread;

    for page in [None, Some(Page::Storage)] {
        app.page = page;
        work.end(&mut app, TurnState::Finished);
        assert!(said.take().is_empty(), "the user is at the window");
    }
    app.focus(false);
    for (state, why) in [
        (TurnState::Finished, Why::Done),
        (TurnState::Failed, Why::Failed),
        (TurnState::Interrupted, Why::Interrupted),
    ] {
        work.end(&mut app, state);
        assert_eq!(said.take(), [Say::Show(work.told(why))]);
    }
    work.end(&mut app, TurnState::Stopped);
    assert!(said.take().is_empty(), "the user did that");

    // Back at the window, what the system still shows is old.
    app.focus(true);
    assert_eq!(said.take(), [Say::Forget(vec![thread])]);
    app.focus(false);
    app.focus(true);
    assert!(said.take().is_empty());
}

/// Everything as the daemon would say it anew.
fn anew(app: &App) -> Overview {
    let state = &app.state;
    Overview {
        projects: state.projects.values().cloned().collect(),
        threads: state.threads.values().cloned().collect(),
        turns: state.turns.values().cloned().collect(),
        requests: state.requests.values().cloned().collect(),
        terms: state.terms,
        defaults: state.defaults.clone(),
        trees: state.trees.clone(),
        repos: state.repos.clone(),
    }
}

#[test]
fn what_happened_while_the_connection_was_lost_is_told_after_it() {
    let mut app = scene("working");
    let said = listen(&mut app);
    let work = Working::new(&mut app);
    let thread = work.turn.thread;
    app.settings.notices.threads = Tells::Both;
    app.focused = false;
    let mut back = |change: &dyn Fn(&mut Overview)| {
        app.state.turns.insert(thread, work.turn.clone());
        let mut overview = anew(&app);
        change(&mut overview);
        app.hear(Update::Snapshot { seq: 30, overview }.into());
        said.take()
    };
    let end = |overview: &mut Overview, unread: bool| {
        let turn = overview.turns.iter_mut().find(|it| it.thread == thread).unwrap();
        turn.state = TurnState::Finished;
        overview.threads.iter_mut().find(|it| it.id == thread).unwrap().unread = unread;
    };
    assert!(back(&|_| ()).is_empty(), "nothing happened");
    assert!(back(&|it| end(it, false)).is_empty(), "it was read somewhere else");
    assert_eq!(back(&|it| end(it, true)), [Say::Play(Sound::Done), Say::Show(work.told(Why::Done))]);
    // Another turn began and ended meanwhile.
    let another = back(&|it| {
        end(it, true);
        it.turns.iter_mut().find(|it| it.thread == thread).unwrap().id = TurnId::new();
    });
    assert_eq!(another.len(), 2);
}

#[test]
fn nobody_hears_of_what_is_out_of_the_way() {
    let mut app = scene("working");
    let said = listen(&mut app);
    let work = Working::new(&mut app);
    let thread = work.turn.thread;
    app.focused = false;
    let change = |app: &mut App, change: fn(&mut Thread)| {
        let it = app.state.threads.get_mut(&thread).unwrap();
        let before = it.clone();
        change(it);
        before
    };
    let quiet: [fn(&mut Thread); 3] = [
        |it| it.state = ThreadState::Archived,
        |it| it.snoozed_until = Some(Time::MAX),
        // It goes on by itself.
        |it| {
            it.queue.push(Queued {
                turn: TurnId::new(),
                text: "go on".into(),
                attachments: Vec::new(),
                fresh: false,
            })
        },
    ];
    for it in quiet {
        let before = change(&mut app, it);
        work.end(&mut app, TurnState::Finished);
        assert!(said.take().is_empty());
        work.end(&mut app, TurnState::Failed);
        assert_eq!(said.take().len(), 1, "that needs the user");
        app.state.threads.insert(thread, before);
    }
    app.settings.notices.needed = true;
    work.end(&mut app, TurnState::Finished);
    assert!(said.take().is_empty(), "nobody has to do anything");
    work.end(&mut app, TurnState::Failed);
    assert_eq!(said.take().len(), 1);
    app.settings.notices.threads = Tells::Off;
    work.end(&mut app, TurnState::Failed);
    assert!(said.take().is_empty());
}

#[test]
fn a_request_of_a_subagent_is_told_of_the_thread_that_started_it() {
    let mut app = scene("permission");
    let said = listen(&mut app);
    app.focused = false;
    let request = app.state.requests.values().next().unwrap().clone();
    let asks = Event::RequestOpened(request.clone());
    hear(&mut app, asks.clone());
    assert!(said.take().is_empty(), "it is known, and only told again with a better title");
    app.state.requests.clear();
    let about = |said: &RefCell<Vec<Say>>| match said.take().as_slice() {
        [Say::Show(it)] => (it.thread, it.why),
        other => panic!("{other:?}"),
    };
    hear(&mut app, asks.clone());
    assert_eq!(about(&said), (request.thread, Why::Permission));
    let parent = *app.state.threads.keys().find(|it| **it != request.thread).unwrap();
    app.tasks.insert(request.thread, parent);
    app.state.requests.clear();
    hear(&mut app, asks);
    assert_eq!(about(&said), (parent, Why::Permission));
}

#[test]
fn a_sound_is_heard_whatever_the_user_looks_at() {
    let mut app = scene("working");
    let said = listen(&mut app);
    let work = Working::new(&mut app);
    app.settings.notices.threads = Tells::Sound;
    work.end(&mut app, TurnState::Finished);
    assert_eq!(said.take(), [Say::Play(Sound::Done)]);
    app.focused = false;
    work.end(&mut app, TurnState::Failed);
    assert_eq!(said.take(), [Say::Play(Sound::Asks)]);
    app.settings.notices.threads = Tells::Both;
    work.end(&mut app, TurnState::Finished);
    assert_eq!(said.take(), [Say::Play(Sound::Done), Say::Show(work.told(Why::Done))]);
}

#[test]
fn whoever_wanted_no_notices_still_hears_none() {
    let read = |file: &str| serde_json::from_str::<Settings>(file).unwrap().notices;
    let none = r#"{"notices":{"done":false,"asks":false,"failed":false,"forge":false}}"#;
    assert_eq!(read(none), Wanted { threads: Tells::Off, needed: false, inside: false, forge: false });
    assert_eq!(read(r#"{"notices":{"done":false,"asks":true,"failed":true}}"#), Wanted::default());
    let now = Settings {
        notices: Wanted { threads: Tells::Both, needed: false, inside: true, forge: false },
        ..Settings::default()
    };
    assert_eq!(read(&serde_json::to_string(&now).unwrap()), now.notices);
}

thread_local! {
    static NOW: Cell<Time> = const { Cell::new(0) };
}

fn set_clock(app: &mut App) {
    NOW.set(crate::demo::NOW);
    app.clock = || NOW.get();
}

fn pass(window: &mut Window, time: Time) {
    NOW.set(NOW.get() + time);
    window.frame();
    window.settle();
}

/// A window that shows another thread than the one that ends.
fn elsewhere() -> (Window, Working) {
    let mut working = None;
    let mut window = Window::new(|app| {
        *app = scene("working");
        set_clock(app);
        app.settings.notices.inside = true;
        let work = Working::new(app);
        app.open = app.state.threads.keys().copied().find(|it| *it != work.turn.thread);
        working = Some(work);
    });
    window.settle();
    (window, working.unwrap())
}

#[test]
fn the_window_tells_of_other_threads_for_a_while() {
    let (mut window, work) = elsewhere();
    let done = texts().told_done;
    window.rt.update(|app, _| work.end(app, TurnState::Finished));
    window.settle();
    assert!(window.shows(done));
    pass(&mut window, 4_900);
    assert!(window.shows(done));
    pass(&mut window, 200);
    assert!(!window.shows(done), "its time is over");

    // Under the pointer it stays.
    window.rt.update(|app, _| work.end(app, TurnState::Failed));
    window.settle();
    let [x, y, ..] = window.rect("the toast", |it| it.path.ends_with("/toasts"));
    window.rt.pointer_move(x + 20.0, y + 10.0);
    window.frame();
    pass(&mut window, 60_000);
    assert!(window.shows(texts().told_failed));
    window.click("/content/open");
    assert_eq!(window.rt.state.open, Some(work.turn.thread));
    window.settle();
    assert!(!window.shows(texts().told_failed), "the user is there now");

    window.rt.update(|app, _| work.end(app, TurnState::Finished));
    window.settle();
    assert!(!window.shows(done), "that is in front of the user");
}

#[test]
fn toasts_go_when_they_are_closed_or_unwanted() {
    let (mut window, work) = elsewhere();
    window.rt.update(|app, _| work.end(app, TurnState::Finished));
    window.settle();
    window.click("/close");
    window.settle();
    assert!(window.rt.state.toasts.entries().is_empty());

    // Of one thread there is only the latest.
    window.rt.update(|app, _| work.end(app, TurnState::Finished));
    window.rt.update(|app, _| work.end(app, TurnState::Failed));
    window.settle();
    assert_eq!(window.rt.state.toasts.entries().len(), 1);
    window.rt.state.settings.notices.inside = false;
    window.frame();
    assert!(window.rt.state.toasts.entries().is_empty());
    window.rt.update(|app, _| work.end(app, TurnState::Finished));
    assert!(window.rt.state.toasts.entries().is_empty());
}

#[test]
fn a_toast_takes_no_more_room_than_it_needs_for_a_success() {
    let mut window = Window::new(|app| {
        *app = scene("working");
        set_clock(app);
    });
    let part = |window: &Window, end: &str| {
        let toast = window.rt.state.toasts.entries().last().unwrap().id;
        let end = format!("/toast-{toast}{end}");
        window.rect(&end, |it| it.path.ends_with(&end))
    };
    window.rt.update(|app, _| app.say("Saved".into(), None, Tone::Good));
    window.settle();
    let [left, top, short, high] = part(&window, "");
    assert!(short < 180.0, "{short}");
    // What closes it is a part of its line.
    let [x, y, wide, tall] = part(&window, "/content/close");
    assert!(x > left && x + wide < left + short && y >= top && y + tall <= top + high);

    window.rt.update(|app, _| app.say("Not saved".into(), Some("The disk is full".into()), Tone::Warning));
    window.settle();
    let [other, _, whole, _] = part(&window, "");
    assert!(whole > 300.0, "{whole}");
    assert!((other + whole - left - short).abs() < 1.0, "both end at the same edge");
    let [title, about] = ["title", "about"].map(|it| part(&window, &format!("/content/said/{it}")));
    assert_eq!(title[0], about[0], "the second line stands beside the sign too");
}

#[test]
fn escape_closes_the_toast_that_has_the_keyboard() {
    let (mut window, work) = elsewhere();
    window.rt.update(|app, _| work.end(app, TurnState::Finished));
    window.settle();
    window.press(Key::Escape);
    window.settle();
    assert_eq!(window.rt.state.toasts.entries().len(), 1, "the keyboard is elsewhere");
    window.rt.update(|_, tx| tx.focus_in("toasts", "close", true));
    window.settle();
    window.press(Key::Escape);
    window.settle();
    assert!(window.rt.state.toasts.entries().is_empty());
}

#[test]
fn asks_before_something_goes_only_as_far_as_wanted() {
    let mut app = scene("conversation");
    let pinned = app.state.threads.values().find(|it| it.pinned).unwrap().id;
    let other = app.state.threads.values().find(|it| !it.pinned).unwrap().id;
    app.pin(pinned);
    app.archive(other);
    assert_eq!(app.doubt, None, "neither asks unless the user wants that");
    app.list.notice = None;

    app.settings.sure = Sure { unpin: true, archive: true, delete: false, terminal: true };
    app.pin(other);
    assert_eq!(app.doubt, None, "to pin something is no loss");
    app.pin(pinned);
    assert_eq!(app.doubt, Some(Doubt::Unpin(vec![pinned])));
    app.archive_all(vec![pinned, other]);
    assert_eq!(app.doubt, Some(Doubt::Archive(vec![pinned, other])));
    assert!(app.list.notice.is_none(), "nothing happened so far");

    app.ask_to_delete(vec![other]);
    assert_eq!(app.deleting, None, "it went at once");
}

#[test]
fn a_terminal_that_runs_is_not_closed_by_a_slip() {
    let mut window = Window::new(|app| *app = scene("terminal"));
    window.settle();
    let id = window.rt.state.terminals[0].id;
    window.rt.update(|app, _| app.close_terminal(id));
    window.settle();
    assert!(window.shows(&texts().close_named.replace("{}", "cargo test")));
    window.click("/buttons/cancel");
    assert_eq!(window.rt.state.doubt, None);

    window.rt.state.terminals[0].ended = true;
    window.rt.update(|app, _| app.close_terminal(id));
    assert_eq!(window.rt.state.doubt, None, "there is nothing to lose");
}

#[test]
fn archiving_waits_for_a_yes() {
    let mut window = Window::new(|app| {
        *app = scene("conversation");
        app.settings.sure.archive = true;
    });
    window.settle();
    let id = window.rt.state.open.unwrap();
    window.rt.update(|app, _| app.archive(id));
    window.settle();
    assert_eq!(window.rt.state.open, Some(id));
    window.click("/buttons/act");
    assert_eq!((window.rt.state.open, window.rt.state.doubt.clone()), (None, None));
}

/// Whether the window asked to quit since it was asked last.
fn quits(window: &mut Window) -> bool {
    window.rt.take_shell_request() == Some(Shell::Quit)
}

#[test]
fn the_keys_that_quit_say_what_they_take() {
    let mut window = Window::new(|app| {
        *app = scene("conversation");
        set_clock(app);
    });
    window.settle();
    let [held, again] =
        [texts().quit_held, texts().quit_again].map(|it| it.replace("{}", &crate::quitting::keys(texts())));
    window.command('q');
    window.settle();
    assert!(window.shows(&held));
    window.rt.key_up(KeyEvent { key: Key::Command('q'), mods: Mods { cmd: true, ..Mods::default() } });
    window.frame();
    pass(&mut window, 1_100);
    assert!(window.shows(&held));
    pass(&mut window, 200);
    assert!(!window.shows(&held));

    window.rt.state.settings.quits = Quits::Twice;
    window.command('q');
    window.settle();
    assert!(window.shows(&again));
    window.command('k');
    window.settle();
    assert!(!window.shows(&again), "another key means something else");
    assert!(!quits(&mut window));

    window.command('q');
    window.command('q');
    assert!(quits(&mut window));
}

#[test]
fn the_menu_of_the_program_quits_as_the_keys_do() {
    let mut window = Window::new(|app| {
        *app = scene("conversation");
        set_clock(app);
    });
    window.settle();
    assert_eq!(window.rt.quit_key(QuitKeyEvent::Pressed), QuitKeyResponse::Consume);
    pass(&mut window, 600);
    window.rt.quit_key(QuitKeyEvent::Cancelled);
    pass(&mut window, 2_000);
    assert!(!quits(&mut window), "let go too early");
    window.rt.quit_key(QuitKeyEvent::Pressed);
    pass(&mut window, 1_300);
    assert!(!quits(&mut window));
    window.rt.quit_key(QuitKeyEvent::Released);
    assert!(quits(&mut window));
}

#[test]
fn the_clock_is_a_choice() {
    let half = |app: &App| !app.texts(Some("en")).half_days.is_empty();
    let mut app = App::new();
    assert!(half(&app));
    app.hour_cycle = Some(rune::HourCycle::H24);
    assert!(!half(&app), "as the system has it");
    app.settings.hours = Hours::Twelve;
    assert!(half(&app));
    app.settings.hours = Hours::TwentyFour;
    app.hour_cycle = Some(rune::HourCycle::H12);
    assert!(!half(&app));
}

#[test]
fn the_inbox_opens_from_wherever_the_user_is() {
    let mut window = Window::new(|app| {
        *app = scene("conversation");
        app.inbox.held = true;
        let notice = Notice {
            id: "1".into(),
            unread: true,
            why: NoticeWhy::Mention,
            kind: NoticeKind::Other,
            title: "Someone asks for you".into(),
            repository: "anna/project".into(),
            project: None,
            number: None,
            updated: None,
            url: String::new(),
        };
        app.inbox_known(false, false, Ok(vec![notice]));
    });
    window.settle();
    let thread = window.rt.state.open;
    assert!(thread.is_some() && !window.shows("Someone asks for you"));
    let press = |window: &mut Window| {
        window.click("/ways/inbox");
        window.settle();
        window.shows("Someone asks for you")
    };
    assert!(press(&mut window), "a thread was open");
    // The second press leads back to it.
    assert!(!press(&mut window) && window.rt.state.open == thread);
    for before in [
        (|app, _| app.toggle_settings()) as fn(&mut App, &mut rune::Tx),
        |app, _| app.show_settled(),
        |app, tx| app.go_to_pulls(tx),
        // The settings were opened while it was in front.
        |app, _| {
            app.show_inbox();
            app.toggle_settings();
        },
    ] {
        window.rt.update(before);
        window.settle();
        assert!(press(&mut window) && window.rt.state.page.is_none());
        window.rt.update(move |app, _| app.open(thread.unwrap()));
        window.settle();
        assert!(!window.shows("Someone asks for you"));
    }
}

#[test]
fn what_a_lost_connection_left_open_is_said_once_it_is_back() {
    let mut window = Window::new(|app| *app = scene("conversation"));
    let (thread, project) = (window.rt.state.open.unwrap(), ProjectId::new());
    let lost = |window: &mut Window, call: Call, sent| {
        window.rt.update(|app, _| app.hear(Update::Unanswered { call: Box::new(call), sent }.into()));
        window.settle();
    };
    let commit = || Call::Commit { thread, message: "Sort the list".into(), write: false };
    let within = Call::Within { repository: "lib".into(), ask: Box::new(commit()) };
    // It went out the first time, whatever became of the second.
    lost(&mut window, within, true);
    lost(&mut window, commit(), false);
    lost(&mut window, Call::Push { thread }, false);
    // Whoever only asked misses nothing.
    lost(&mut window, Call::Repository { project }, true);
    lost(&mut window, Call::Accounts, false);
    assert!(window.rt.state.toasts.entries().is_empty(), "there is nothing to look at yet");
    window.rt.update(|app, _| app.hear(Update::Resumed.into()));
    window.settle();
    let texts = texts();
    let about = [(texts.perhaps_done, texts.commit), (texts.never_sent, texts.push)]
        .map(|(words, what)| words.replacen("{}", what, 1))
        .join("\n");
    assert!(window.shows(texts.was_lost) && window.shows(&about));
    assert_eq!(window.rt.state.toasts.entries().len(), 1);

    // It is said once, and stays until it is closed.
    window.rt.update(|app, _| app.hear(Update::Resumed.into()));
    window.settle();
    assert_eq!(window.rt.state.toasts.entries().len(), 1);
    window.click("/close");
    window.settle();
    assert!(window.rt.state.toasts.entries().is_empty());
}

#[test]
fn a_lost_connection_without_anything_open_needs_no_word() {
    let mut window = Window::new(|app| *app = scene("conversation"));
    for update in [Update::Disconnected { reason: "gone".into() }, Update::Resumed] {
        window.rt.update(|app, _| app.hear(update.into()));
        window.settle();
    }
    assert!(window.rt.state.toasts.entries().is_empty());
}
