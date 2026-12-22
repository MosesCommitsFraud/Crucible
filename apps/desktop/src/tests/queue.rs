//! Messages that wait for the running turn: their places, and changing them in the field.

use crucible_proto::{ThreadId, TurnId};
use rune::{Key, KeyEvent, Mods, TextEdit};

use super::{Window, scene, texts, with_daemon};
use crate::app::{App, Notice};
use crate::queue::change::beside;

fn queue(app: &App) -> Vec<String> {
    app.thread().map(|it| it.queue.iter().map(|it| it.text.clone()).collect()).unwrap_or_default()
}

fn waiting(app: &App, at: usize) -> (ThreadId, TurnId) {
    let thread = app.thread().unwrap();
    (thread.id, thread.queue[at].turn)
}

/// The daemon says that the message is not in the queue any more.
fn gone(app: &mut App, thread: ThreadId, turn: TurnId) {
    app.state.threads.get_mut(&thread).unwrap().queue.retain(|it| it.turn != turn);
    app.mind_change(thread);
}

#[test]
fn a_waiting_message_is_changed_moved_and_removed() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("wait");
        window.until(|app| app.open.is_some_and(|it| app.state.active_turn(it).is_some()));
        window.until(|app| app.chat.working());
        window.send("say one");
        window.until(|app| queue(app) == ["say one"]);
        window.send("say two");
        window.until(|app| queue(app) == ["say one", "say two"]);

        // The draft waits meanwhile, and so does the message, at its place.
        *window.rt.state.draft_mut() = TextEdit::new("a draft");
        let (_, first) = waiting(&window.rt.state, 0);
        window.click(&format!("/queue/{first}/actions/edit"));
        assert_eq!(window.rt.state.draft().text, "say one");
        assert!(window.shows(texts().changing_queued));
        *window.rt.state.draft_mut() = TextEdit::new("say first");
        window.click("/controls/send");
        window.until(|app| queue(app) == ["say first", "say two"]);
        assert_eq!(window.rt.state.draft().text, "a draft");
        window.settle();

        window.click(&format!("/queue/{first}/actions/edit"));
        *window.rt.state.draft_mut() = TextEdit::new("say nothing");
        window.click(&format!("/queue/{first}/actions/leave"));
        assert_eq!(window.rt.state.draft().text, "a draft");
        assert_eq!(queue(&window.rt.state), ["say first", "say two"]);

        window.click(&format!("/queue/{first}/actions/moves/down"));
        window.until(|app| queue(app) == ["say two", "say first"]);
        window.settle();
        window.click(&format!("/queue/{first}/actions/moves/up"));
        window.until(|app| queue(app) == ["say first", "say two"]);
        window.settle();
        window.click(&format!("/queue/{first}/actions/remove"));
        window.until(|app| queue(app) == ["say two"]);
        // Only without a draft there is something to stop.
        window.rt.update(|app, _| *app.draft_mut() = TextEdit::new(""));
        window.settle();
        window.click("/stop");
        window.until(|app| !app.chat.working());
        assert_eq!(window.rt.state.problem, None);
    });
}

#[test]
fn keys_take_the_last_waiting_message_into_the_field() {
    let mut window = Window::new(|app| *app = scene("queued"));
    let (thread, last) = waiting(&window.rt.state, 1);
    window.rt.update(|app, tx| app.write(tx));
    window.settle();
    let alt = Mods { alt: true, ..Mods::default() };
    window.rt.key(KeyEvent { key: Key::Up, mods: alt });
    window.frame();
    assert_eq!(window.rt.state.changing(thread), Some(last));
    assert_eq!(window.rt.state.written_text(), queue(&window.rt.state)[1]);
}

#[test]
fn what_was_changed_is_not_lost_when_the_message_goes_off() {
    let begin = |draft: &str| {
        let mut window = Window::new(|app| *app = scene("queued"));
        let (thread, turn) = waiting(&window.rt.state, 0);
        window.rt.update(|app, tx| {
            *app.draft_mut() = TextEdit::new(draft);
            app.edit_queued(turn, tx);
        });
        (window, thread, turn)
    };
    // Nothing was changed, so nothing is said.
    let (mut window, thread, turn) = begin("a draft");
    gone(&mut window.rt.state, thread, turn);
    assert_eq!(window.rt.state.draft().text, "a draft");
    assert!(window.rt.state.list.notice.is_none());

    for (draft, kept) in [("", true), ("a draft", false)] {
        let (mut window, thread, turn) = begin(draft);
        let app = &mut window.rt.state;
        *app.draft_mut() = TextEdit::new("changed");
        assert_eq!(
            app.kept().drafts.get(&thread).map(String::as_str),
            Some(draft).filter(|it| !it.is_empty())
        );
        gone(app, thread, turn);
        assert_eq!(app.draft().text, if kept { "changed" } else { draft });
        assert!(matches!(app.list.notice, Some(Notice::NotQueued { kept: it }) if it == kept));
        assert_eq!(app.changing(thread), None);
    }
}

#[test]
fn a_waiting_message_knows_where_it_can_go() {
    let app = scene("queued");
    let thread = app.thread().unwrap();
    let [first, last] = [0, 1].map(|at| thread.queue[at].turn);
    assert_eq!([beside(thread, first, true), beside(thread, last, false)], [None, None]);
    assert_eq!(beside(thread, first, false), Some(None));
    assert_eq!(beside(thread, last, true), Some(Some(first)));
}
