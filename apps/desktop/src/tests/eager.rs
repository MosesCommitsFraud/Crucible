//! The pull request of a thread, which opens by itself if the user wants that.

use crucible_proto::{Pull, ThreadId};

use super::*;

fn seen(window: &mut Window, thread: ThreadId, number: u64) {
    let pull = Pull { number, ..Pull::default() };
    window.rt.update(move |app, _| app.pulled(thread, Some(pull), false));
    window.settle();
}

/// The number of the pull request in sight beside the chat.
fn beside(window: &Window) -> Option<u64> {
    let app = &window.rt.state;
    let number = if let Tab::Pull(_, number) = app.panel.shown { Some(number) } else { None };
    number.filter(|_| app.panel.open)
}

fn window(eager: bool) -> (Window, ThreadId, ThreadId) {
    let mut window = Window::sized((1440.0, 900.0), move |app| {
        *app = scene("harbor-files-tab");
        app.settings.opens_changes = eager;
        app.close_beside();
        app.panel = crate::tabs::Panel::default();
        // Nobody did anything yet.
        app.eager = crate::tabs::Eager::default();
    });
    window.settle();
    let app = &window.rt.state;
    let first = app.open.unwrap();
    let project = app.state.threads[&first].project;
    let other = app.state.threads.values().find(|it| it.id != first && it.project == project).unwrap().id;
    (window, first, other)
}

#[test]
fn the_pull_request_of_a_thread_opens_once_it_is_known() {
    let (mut window, first, other) = window(true);
    seen(&mut window, other, 3);
    assert_eq!(beside(&window), None, "it is of another thread");
    seen(&mut window, first, 7);
    assert_eq!(beside(&window), Some(7));
    // Whoever closes it is not bothered again while they are there.
    window.rt.update(|app, _| app.close_beside());
    seen(&mut window, first, 7);
    seen(&mut window, first, 8);
    assert_eq!(beside(&window), None);
    // Its tab is still there, so it stays closed for whoever comes back.
    window.rt.update(move |app, _| app.open(other));
    window.rt.update(move |app, _| app.open(first));
    seen(&mut window, first, 7);
    assert_eq!(beside(&window), None);
}

#[test]
fn what_the_user_did_since_the_thread_was_opened_counts_more() {
    let (mut window, first, _) = window(true);
    window.rt.update(|app, _| app.show_beside(Tab::Files));
    seen(&mut window, first, 7);
    assert_eq!(window.rt.state.panel.shown, Tab::Files);
}

#[test]
fn the_one_in_sight_gives_way_to_a_newer_one_of_the_same_branch() {
    let (mut window, first, other) = window(false);
    seen(&mut window, first, 7);
    assert_eq!(beside(&window), None, "nobody asked for it");
    // The tab was opened in an earlier visit.
    window.rt.update(|app, _| app.open_own_pull());
    window.rt.update(move |app, _| app.open(other));
    window.rt.update(move |app, _| app.open(first));
    seen(&mut window, first, 7);
    seen(&mut window, first, 9);
    assert_eq!(beside(&window), Some(9));
}
