//! Dialogs that are filled in: what they offer, and the steps they lead through. And what a busy control shows.

use rune::Key;

use super::{Window, scene, texts};

fn has(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

#[test]
fn an_action_offers_only_what_does_something() {
    let mut window = Window::new(|app| *app = scene("project-actions"));
    window.rt.update(|app, tx| app.edit_action(None, None, tx));
    window.settle();
    assert!(has(&window, "/switches/on-worktree") && has(&window, "/switches/ends"));
    assert!(!has(&window, "/switches/opens-page"), "there is no address to open");
    assert!(!has(&window, "/switches/first"), "nothing waits for it");
    window.click("/switches/on-worktree/switch");
    window.settle();
    assert!(has(&window, "/switches/first"));
    window.click("/action-page");
    window.press(Key::Text("localhost:5173".into()));
    window.settle();
    assert!(has(&window, "/switches/opens-page"));
}

#[test]
fn a_past_step_leads_back() {
    let mut window = Window::new(|app| *app = scene("publish-name"));
    window.settle();
    let asked = texts().publish_visibility;
    assert!(window.shows(asked));
    window.click("/steps/step-0");
    window.settle();
    assert!(!window.shows(asked), "that is asked in the step after it");
    window.click("/buttons/act");
    window.settle();
    assert!(window.shows(asked), "what was written is still there");
}

#[test]
fn a_refresh_that_runs_shows_the_turning_ring() {
    let mut window = Window::new(|app| *app = scene("harbor-pulls-page"));
    window.settle();
    let turns = |window: &Window| {
        window.rt.elements().iter().any(|it| it.path.ends_with("/again/sign") && it.loop_phase.is_some())
    };
    assert!(!turns(&window));
    window.click("/again");
    window.frame();
    assert!(turns(&window));
}
