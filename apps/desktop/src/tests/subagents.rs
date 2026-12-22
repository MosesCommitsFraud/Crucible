//! Everyone who works for a thread, in a tab beside it.

use rune::Key;

use super::{Window, scene, texts};
use crate::tabs::Tab;

fn has(window: &Window, path: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.contains(path))
}

#[test]
fn everyone_who_works_for_a_thread_stands_below_who_gave_the_task() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor-subagents"));
    window.settle();
    let app = &window.rt.state;
    let open = app.open.unwrap();
    let nested = app.tasks.iter().find(|it| *it.1 != open).map(|it| (*it.0, *it.1)).unwrap();
    let top = |window: &Window, id| window.rect("a line", |it| it.path.ends_with(&format!("/task-{id}")))[1];
    assert!(top(&window, nested.0) > top(&window, nested.1));
    // One that gives a task to whoever gave it one is listed once.
    window.rt.update(move |app, _| {
        app.tasks.insert(open, nested.0);
    });
    window.settle();
    assert!(!has(&window, &format!("/task-{open}")));

    // A line opens its thread beside this one, and the sign at its end opens it here.
    window.click(&format!("/task-{}", nested.0));
    window.settle();
    assert_eq!((window.rt.state.open, window.rt.state.panel.shown), (Some(open), Tab::Thread(nested.0)));
    window.rt.update(|app, _| app.show_beside(Tab::Subagents));
    window.settle();
    window.click(&format!("/task-{}/over/main", nested.0));
    window.settle();
    assert_eq!(window.rt.state.open, Some(nested.0));
}

#[test]
fn without_subagents_there_is_nothing_to_open() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor-code"));
    window.settle();
    window.rt.update(|app, _| app.show_beside(Tab::New));
    window.settle();
    window.press(Key::Text("a".into()));
    window.settle();
    assert_eq!(window.rt.state.panel.shown, Tab::New);
    window.rt.update(|app, _| app.show_beside(Tab::Subagents));
    window.settle();
    assert!(window.shows(texts().no_subagents));
}
