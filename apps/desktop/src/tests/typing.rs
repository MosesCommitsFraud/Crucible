//! Where the keyboard goes when nothing has it.

use crucible_diff::Source;
use rune::{ClipboardContent, Key};

use super::{Window, scene};
use crate::settings::Page;
use crate::tabs::Tab;
use crate::way::Board;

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

#[test]
fn a_press_on_the_open_thread_leads_into_its_message() {
    let mut window = Window::new(|app| *app = scene("harbor-sent"));
    window.settle();
    window.rt.update(|_, tx| tx.blur());
    window.settle();
    let here = window.rt.state.open.unwrap();
    window.rt.update(|app, _| app.open(here));
    window.settle();
    assert!(writes(&window));
}

#[test]
fn the_keyboard_comes_back_when_the_panel_goes() {
    let mut window = Window::new(|app| *app = scene("harbor-sent"));
    window.settle();
    window.rt.update(|app, tx| {
        app.show_beside(Tab::Changes);
        tx.blur();
    });
    window.settle();
    assert!(!writes(&window));
    window.rt.update(|app, _| app.close_beside());
    window.settle();
    assert!(writes(&window));
}

#[test]
fn the_changes_come_back_as_they_were_chosen() {
    let mut window = Window::new(|app| *app = scene("harbor-sent"));
    window.settle();
    let source = |window: &Window| window.rt.state.review.source().clone();
    window.rt.update(|app, _| {
        app.show_beside(Tab::Changes);
        app.pick_changes(Source::Uncommitted);
        app.close_beside();
    });
    window.settle();
    assert_eq!(source(&window), Source::Thread, "the numbers beside the chat are about everything");
    window.rt.update(|app, _| app.show_beside(Tab::Changes));
    assert_eq!(source(&window), Source::Uncommitted);
    // Another thread begins with what was chosen last, and keeps its own.
    let here = window.rt.state.open.unwrap();
    let other = *window.rt.state.state.threads.keys().find(|it| **it != here).unwrap();
    window.rt.update(|app, _| {
        app.open(other);
        app.show_beside(Tab::Changes);
    });
    assert_eq!(source(&window), Source::Uncommitted);
    window.rt.update(|app, _| {
        app.pick_changes(Source::LastTurn);
        app.open(here);
    });
    assert_eq!(source(&window), Source::Uncommitted);
}

#[test]
fn bold_needs_words_that_are_marked() {
    let mut window = Window::new(|app| *app = scene("harbor-sent"));
    window.settle();
    window.rt.update(|app, tx| {
        app.rewrite("Look");
        app.write(tx);
    });
    window.settle();
    let shown = window.rt.state.sidebar;
    window.command('b');
    assert_eq!((draft(&window).as_str(), window.rt.state.sidebar), ("Look", !shown));
    window.rt.update(|app, _| app.draft_mut().set_selection(0, 4));
    window.command('b');
    assert_eq!((draft(&window).as_str(), window.rt.state.sidebar), ("**Look**", !shown));
}

#[test]
fn escape_leaves_the_page_of_the_pull_requests() {
    let mut window = Window::new(|app| *app = scene("harbor-sent"));
    window.settle();
    window.rt.update(|app, _| app.show_board(Board::Pulls));
    window.settle();
    window.press(Key::Escape);
    window.settle();
    assert!(window.rt.state.board.is_none());
}

#[test]
fn the_keyboard_goes_back_to_what_had_it_in_a_part_of_the_window() {
    let mut window = Window::new(|app| *app = scene("harbor-sent"));
    window.settle();
    let to = |window: &mut Window, area: &'static str| {
        for _ in 0..8 {
            window.rt.update(|app, tx| app.step_area(true, tx));
            window.settle();
            let mut there = false;
            window.rt.update(|_, tx| there = tx.focus_within(area));
            if there {
                return window.rt.state.last_in[area].clone();
            }
        }
        panic!("{area} never had it");
    };
    let first = to(&mut window, "sidebar");
    window.press(Key::Tab);
    window.settle();
    let second = window.rt.state.last_in["sidebar"].clone();
    assert_ne!(first, second);
    to(&mut window, "composer");
    assert_eq!(to(&mut window, "sidebar"), second);
    // Where that is gone, it is the first again.
    to(&mut window, "composer");
    window.rt.state.last_in.insert("sidebar", "rune-frame/kit-root/gone/for-good".into());
    assert_eq!(to(&mut window, "sidebar"), first);
}
