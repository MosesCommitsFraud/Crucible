//! What opens by itself beside a thread if the user wants that: who works for it, and its pull request.

use crucible_proto::{Pull, ThreadId, Turn, TurnId, TurnState};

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
    // It also stays closed for whoever comes back, even without its tab.
    window.rt.update(|app, _| app.panel.tabs.clear());
    window.rt.update(move |app, _| app.open(other));
    window.rt.update(move |app, _| app.open(first));
    seen(&mut window, first, 8);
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

/// Another one of the project gets a task from this thread, and is at it unless `state` says that it is done.
fn helps(window: &mut Window, of: ThreadId, at: usize, state: TurnState) -> ThreadId {
    let mut others: Vec<_> = window.rt.state.state.threads.keys().copied().filter(|it| *it != of).collect();
    others.sort();
    let helper = others[at];
    window.rt.update(move |app, _| {
        app.state.requests.retain(|_, it| it.thread != helper);
        let known = app.state.turns.values().next().expect("somebody worked").clone();
        app.state.turns.insert(helper, Turn { id: TurnId::new(), thread: helper, state, ..known });
        app.tasks.insert(helper, of);
        app.offer_beside();
    });
    window.settle();
    helper
}

fn shown(window: &Window) -> Option<Tab> {
    let app = &window.rt.state;
    app.panel.open.then_some(app.panel.shown)
}

#[test]
fn whoever_works_for_a_thread_is_shown_before_its_pull_request() {
    let (mut window, first, _) = window(true);
    let helper = helps(&mut window, first, 0, TurnState::Running);
    assert_eq!(shown(&window), Some(Tab::Subagents));
    seen(&mut window, first, 7);
    assert_eq!(shown(&window), Some(Tab::Subagents));
    let there = |window: &Window| window.rt.elements().iter().any(|it| it.path.ends_with("/sign/busy"));
    assert!(there(&window));
    helps(&mut window, first, 0, TurnState::Finished);
    assert!(!there(&window) && beside(&window) == Some(7));

    // The same one again is nothing new, but another one is, also for whoever has closed the panel.
    window.rt.update(|app, _| app.close_beside());
    assert_eq!(helps(&mut window, first, 0, TurnState::Running), helper);
    assert_eq!(shown(&window), None);
    helps(&mut window, first, 1, TurnState::Running);
    assert_eq!(shown(&window), Some(Tab::Subagents));
}

#[test]
fn whoever_works_for_a_thread_does_not_cover_what_the_user_chose() {
    let (mut window, first, other) = window(true);
    window.rt.update(|app, _| app.show_beside(Tab::Files));
    helps(&mut window, first, 0, TurnState::Running);
    assert_eq!(shown(&window), Some(Tab::Files));
    // They were offered, so they are not for whoever comes back either.
    window.rt.update(move |app, _| app.open(other));
    window.rt.update(move |app, _| app.open(first));
    window.settle();
    assert_eq!(shown(&window), Some(Tab::Files));
}

#[test]
fn whoever_works_for_a_thread_can_be_stopped_from_its_card() {
    let (mut window, first, _) = window(false);
    let helper = helps(&mut window, first, 0, TurnState::Running);
    let stop = format!("/works-{helper}/stop");
    let there = |window: &Window, path: &str| window.rt.elements().iter().any(|it| it.path.ends_with(path));
    assert!(there(&window, &stop));
    helps(&mut window, first, 0, TurnState::Finished);
    assert!(!there(&window, &stop));
}
