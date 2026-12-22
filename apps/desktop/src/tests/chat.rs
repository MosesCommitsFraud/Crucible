//! What can be set about the chat and about changes, and what that does.

use crucible_chat::Calls;
use crucible_proto::*;
use rune::{Key, Mods};

use super::{Window, scene, speak, texts};
use crate::aloud::Aloud;
use crate::app::App;
use crate::sending::{Enter, Follows, Sends};
use crate::settings::{Page, Settings};

fn written(text: &str) -> App {
    let mut app = scene("working");
    app.draft_mut().insert(text);
    app
}

#[test]
fn the_keys_that_send_are_a_choice() {
    let alone = Mods::default();
    let control = Mods { ctrl: true, ..alone };
    let shift = Mods { shift: true, ..alone };
    let both = Mods { shift: true, ..control };
    let send = |it| Some(Enter::Send(it));
    let mut app = written("one");
    assert_eq!(app.enter(alone), None, "the field sends by itself");
    assert_eq!(app.delivery(false), Delivery::Steer);
    assert_eq!(app.enter(control), send(Delivery::Queue));
    app.settings.follows = Follows::Queue;
    assert_eq!((app.delivery(false), app.enter(control)), (Delivery::Queue, send(Delivery::Steer)));

    app.settings = Settings { sends: Sends::WithControl, ..Settings::default() };
    assert_eq!(app.enter(alone), Some(Enter::Line));
    assert_eq!(app.enter(shift), None, "that is always a new line");
    assert_eq!((app.enter(control), app.enter(both)), (send(Delivery::Steer), send(Delivery::Queue)));

    app.settings.sends = Sends::EnterInOneLine;
    assert_eq!((app.enter(alone), app.enter(control)), (None, send(Delivery::Queue)));
    app.draft_mut().insert("\ntwo");
    assert_eq!((app.enter(alone), app.enter(control)), (Some(Enter::Line), send(Delivery::Steer)));
    assert_eq!(app.enter(both), send(Delivery::Queue));

    // Without words it is about what waits.
    let mut app = scene("working");
    let waiting = Queued { turn: TurnId::new(), text: "next".into(), attachments: Vec::new(), fresh: false };
    let thread = app.open.unwrap();
    app.state.threads.get_mut(&thread).unwrap().queue = vec![waiting.clone()];
    assert_eq!(app.enter(control), Some(Enter::Now(waiting.turn)));
}

#[test]
fn enter_begins_a_line_where_the_control_key_sends() {
    let mut window = Window::new(|app| {
        *app = scene("conversation");
        app.settings.sends = Sends::WithControl;
    });
    window.settle();
    window.click("/line/text/input");
    for key in [Key::Text("one".into()), Key::Enter, Key::Text("two".into())] {
        window.press(key);
        window.frame();
    }
    assert_eq!(window.rt.state.draft().text, "one\ntwo");
}

#[test]
fn a_screen_reader_hears_what_is_new() {
    let texts = texts();
    let mut app = scene("working");
    app.language = rune::system_languages().into_iter().next();
    speak(&mut app);
    app.clock = || 0;
    let thread = app.open.unwrap();
    app.state.threads.get_mut(&thread).unwrap().queue.clear();
    app.settings.aloud = Aloud::Everything;
    assert!(app.unheard().is_empty(), "to open a thread is no news");
    let turn = app.state.turns[&thread].clone();
    let mut seq = 50;
    let mut happen = |app: &mut App, event| {
        seq += 1;
        app.hear(crucible_client::Update::Event { seq, event }.into());
    };
    let item = |kind| Item { id: ItemId::new(), thread, turn: turn.id, started: None, ended: None, kind };
    let said = |text: &str| Event::Item(item(ItemKind::Text { text: text.into() }));

    // What it writes is read once it goes on with something else, without the marks.
    happen(&mut app, said("## First\n\nI look at `main.rs`."));
    assert!(app.unheard().is_empty());
    happen(&mut app, said("Now I know."));
    assert_eq!(app.unheard(), ["First I look at main.rs."]);
    assert!(app.unheard().is_empty(), "nothing is said twice");
    happen(&mut app, Event::Item(item(ItemKind::Thinking { text: String::new(), done: false })));
    assert_eq!(app.unheard(), ["Now I know."], "a step waits for the last one");
    app.clock = || 5_000;
    assert_eq!(app.unheard(), [texts.thinking]);

    let end = |state| Event::Turn(Turn { state, ..turn.clone() });
    happen(&mut app, end(TurnState::Finished));
    assert_eq!(app.unheard(), [texts.says_done]);
    // With only the status, the rest stays silent.
    app.settings.aloud = Aloud::Status;
    assert!(app.unheard().is_empty());
    let next = Turn { id: TurnId::new(), state: TurnState::Running, ..turn.clone() };
    happen(&mut app, Event::Turn(next.clone()));
    assert_eq!(app.unheard(), [texts.says_working]);
    let kind = ItemKind::Text { text: "a".into() };
    happen(&mut app, Event::Item(Item { turn: next.id, ..item(kind) }));
    assert!(app.unheard().is_empty());
    happen(&mut app, Event::Turn(Turn { state: TurnState::Failed, ..next }));
    assert_eq!(app.unheard(), [texts.failed]);
}

#[test]
fn the_window_is_called_after_the_thread() {
    let texts = texts();
    let mut app = scene("permission");
    let title = app.thread().unwrap().title.clone();
    let named = app.window_title(texts);
    assert!(named.ends_with(&format!(" / {title}")), "{named}");
    app.settings.title_says = true;
    let named = app.window_title(texts);
    assert!(named.starts_with(&format!("{}: {title} - ", texts.says_permission)), "{named}");
    app.new_thread(None);
    assert_eq!(app.window_title(texts), "Crucible");
}

#[test]
fn what_is_chosen_about_the_chat_and_changes_is_used() {
    let mut window = Window::sized((1200.0, 1400.0), |app| {
        *app = scene("conversation");
        app.show_page(Page::Chat);
    });
    window.settle();
    window.choose("sends", 2);
    window.choose("follows", 0);
    window.choose("calls", 3);
    window.choose("aloud", 1);
    window.click("/title-says/choice");
    window.settle();
    let now = window.rt.state.settings;
    assert_eq!((now.sends, now.follows, now.calls), (Sends::WithControl, Follows::Queue, Calls::Zen));
    assert!(now.aloud == Aloud::Messages && now.title_says);

    window.rt.update(|app, _| app.show_page(Page::Diffs));
    window.settle();
    assert!(window.rt.state.review.ignores_space());
    window.choose("layout", 1);
    window.click("/space/choice");
    window.choose("folded", 0);
    window.choose("colours", 1);
    let app = &window.rt.state;
    assert!(app.review.is_split() && app.pulls.files.is_split() && !app.review.ignores_space());
    assert!(!app.settings.hides_space && !app.settings.folds_files && app.settings.blue_orange);
    // Each of them can be put back.
    window.click("/colours/about/named/reset");
    window.settle();
    assert!(!window.rt.state.settings.blue_orange);
}
