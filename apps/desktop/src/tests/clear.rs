//! A new session in the same thread.

use super::{Window, texts, with_daemon};
use crate::app::App;

fn done(app: &App, turns: usize) -> bool {
    app.chat.asked().len() == turns && !app.chat.working()
}

#[test]
fn a_new_session_begins_with_the_next_message() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("say one");
        window.until(|app| done(app, 1));
        window.settle();
        let thread = window.rt.state.open.unwrap();

        window.send("/clear");
        window.settle();
        assert!(window.shows(texts().clears));
        assert_eq!(window.rt.state.draft().text, "");
        window.click("/acts/keep");
        window.settle();
        assert!(!window.shows(texts().clears));

        window.send("say two");
        window.until(|app| done(app, 2));
        window.settle();
        assert!(!window.shows(texts().new_session));

        window.send("/clear");
        window.settle();
        window.send("say three");
        window.until(|app| done(app, 3));
        window.settle();
        assert_eq!(window.rt.state.open, Some(thread));
        assert!(window.rt.state.state.turns[&thread].fresh);
        assert!(window.shows(texts().new_session));
        assert!(!window.shows(texts().clears));
        assert_eq!(window.rt.state.problem, None);
    });
}
