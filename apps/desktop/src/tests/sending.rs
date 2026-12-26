//! Keys that send a message and lead on to somewhere else.

use crucible_proto::{Queued, TurnId};
use rune::{Key, KeyEvent, Mods, TextEdit};

use super::{Window, scene, texts};
use crate::sending::Sends;
use crate::shortcuts::Shortcut;

fn send(window: &mut Window, mods: Mods) {
    window.press(Key::Text("Look at the log".into()));
    window.rt.key(KeyEvent { key: Key::Enter, mods });
    window.settle();
}

fn control() -> Mods {
    Mods { ctrl: !cfg!(target_os = "macos"), cmd: cfg!(target_os = "macos"), ..Mods::default() }
}

#[test]
fn the_effort_goes_up_and_down_by_key() {
    let mut window = Window::new(|app| *app = scene("harbor-new"));
    window.settle();
    let mods = Mods { ctrl: true, shift: true, ..Mods::default() };
    let mut step = |key: char| {
        window.rt.key(KeyEvent { key: Key::Command(key), mods });
        window.settle();
        window.rt.state.setup().effort
    };
    let (up, higher) = (step('.'), step('.'));
    assert!(up.is_some() && up != higher);
    assert_eq!(step(','), up);
}

#[test]
fn a_new_thread_starts_behind_the_next_one() {
    let mut window = Window::new(|app| *app = scene("harbor-new"));
    window.rt.update(|app, tx| {
        app.apart = true;
        app.write(tx);
    });
    window.settle();
    send(&mut window, control());
    let app = &window.rt.state;
    assert!(app.open.is_none() && app.apart && app.draft().text.is_empty());
    assert!(window.shows(texts().told_started));
}

#[test]
fn a_thread_at_rest_is_left_with_what_was_sent() {
    let started = |sends| {
        let mut window = Window::new(|app| *app = scene("harbor"));
        window.rt.update(|app, tx| {
            app.settings.sends = sends;
            app.write(tx);
        });
        window.settle();
        window
    };
    let mut window = started(Sends::Enter);
    let before = window.rt.state.open;
    send(&mut window, control());
    assert!(window.rt.state.open.is_some() && window.rt.state.open != before);

    let mut window = started(Sends::Enter);
    send(&mut window, Mods { alt: true, ..control() });
    assert_eq!(window.rt.state.open, None);

    // Where that key is what sends, the other way takes Shift as well.
    let mut window = started(Sends::WithControl);
    let before = window.rt.state.open;
    send(&mut window, control());
    assert_eq!(window.rt.state.open, before);
    assert!(window.rt.state.draft().text.is_empty());
    send(&mut window, Mods { shift: true, ..control() });
    assert_ne!(window.rt.state.open, before);
}

#[test]
fn a_shortcut_sends_the_other_way_while_the_agent_works() {
    let sent = |sends, words: &str, mods: Mods, waits: bool| {
        let mut window = Window::new(|app| *app = scene("working"));
        window.rt.update(|app, tx| {
            app.settings.sends = sends;
            if waits {
                let turn = TurnId::new();
                let one = Queued { turn, text: "next".into(), attachments: Vec::new(), fresh: false };
                app.state.threads.get_mut(&app.open.unwrap()).unwrap().queue = vec![one];
            }
            app.draft_mut().insert(words);
            app.write(tx);
        });
        window.settle();
        let mut found = None;
        let key = KeyEvent { key: Key::Enter, mods };
        window.rt.update(|app, tx| found = app.sends_with(&key, tx));
        found
    };
    let both = Mods { shift: true, ..control() };
    assert_eq!(sent(Sends::Enter, "one", Mods::default(), false), None);
    assert_eq!(sent(Sends::Enter, "one", control(), true), Some(Shortcut::SendOther));
    assert_eq!(sent(Sends::Enter, "one", both, true), Some(Shortcut::SendQueued));
    assert_eq!(sent(Sends::Enter, "one", both, false), None);
    // Where the control key is what sends, the other way takes Shift as well.
    assert_eq!(sent(Sends::WithControl, "one", control(), true), None);
    assert_eq!(sent(Sends::WithControl, "one", both, true), Some(Shortcut::SendOther));
    assert_eq!(sent(Sends::WithControl, "", both, true), Some(Shortcut::SendQueued));
}

#[test]
fn enter_beside_the_chat_goes_by_what_is_written_there() {
    let mut window = Window::new(|app| {
        *app = scene("harbor-side-asked");
        app.settings.sends = Sends::EnterInOneLine;
    });
    window.settle();
    let enter = KeyEvent { key: Key::Enter, mods: Mods::default() };
    window.rt.update(|app, _| {
        let side = Some(app.aside().unwrap().id);
        app.rewrite("one".to_owned());
        app.drafts.insert(side, TextEdit::new("one\ntwo"));
        assert!(app.enter_aside(&enter), "it begins another line");
        assert_eq!(app.drafts[&side].text.lines().count(), 2);
        app.rewrite("one\ntwo".to_owned());
        app.drafts.insert(side, TextEdit::new("one"));
        assert!(!app.enter_aside(&enter), "the field sends it");
    });
}
