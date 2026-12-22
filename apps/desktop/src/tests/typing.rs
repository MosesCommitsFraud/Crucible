//! Where the keyboard goes when nothing has it.

use rune::{ClipboardContent, Key};

use super::{Window, scene};
use crate::settings::Page;

fn draft(window: &Window) -> String {
    window.rt.state.draft().text.clone()
}

fn writes(window: &Window) -> bool {
    window.rt.state.draft().focused
}

#[test]
fn a_thread_that_is_opened_takes_what_is_typed() {
    let mut window = Window::new(|app| *app = scene("harbor-sent"));
    window.settle();
    let here = window.rt.state.open.unwrap();
    let other = *window.rt.state.state.threads.keys().find(|it| **it != here).unwrap();
    window.rt.update(|app, _| app.open(other));
    window.settle();
    assert!(writes(&window));
    window.press(Key::Text("a".into()));
    assert_eq!(draft(&window), "a");
}

#[test]
fn what_is_typed_or_pasted_beside_the_field_lands_in_it() {
    let mut window = Window::new(|app| *app = scene("harbor-sent"));
    window.settle();
    window.rt.update(|app, tx| {
        app.rewrite("Look");
        tx.blur();
    });
    window.settle();
    assert!(!writes(&window));
    window.press(Key::Text("!".into()));
    window.settle();
    assert_eq!(draft(&window), "Look!");
    assert!(writes(&window));
    window.rt.update(|_, tx| tx.blur());
    window.settle();
    window.rt.paste_content(ClipboardContent::new(" Here"));
    window.settle();
    assert_eq!(draft(&window), "Look! Here");
    // Shortcuts of the system and what lies above the chat keep their keys.
    window.rt.update(|app, tx| {
        tx.blur();
        app.show_page(Page::General);
    });
    window.settle();
    window.press(Key::Text("x".into()));
    window.settle();
    assert_eq!(draft(&window), "Look! Here");
}

#[test]
fn who_comes_back_to_the_window_goes_on_writing() {
    let mut window = Window::new(|app| *app = scene("harbor-sent"));
    window.settle();
    window.rt.update(|_, tx| tx.blur());
    window.rt.window_focus(false);
    window.settle();
    assert!(!writes(&window));
    window.rt.window_focus(true);
    window.settle();
    assert!(writes(&window));
}

/// Only the outermost element is told about it.
#[test]
fn the_window_knows_whether_it_is_in_front() {
    let mut window = Window::new(|app| *app = scene("harbor-sent"));
    window.settle();
    for front in [false, true, false] {
        window.rt.window_focus(front);
        window.settle();
        assert_eq!(window.rt.state.focused, front);
    }
}
