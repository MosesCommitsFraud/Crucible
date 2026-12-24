//! What stands above the field: one thing at a time, and the rest once it is open.

use super::{Window, scene, texts};
use crate::reason::own;
use rune::{Key, TextEdit};

fn there(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

#[test]
fn the_rest_is_listed_once_the_pill_is_open() {
    let mut window = Window::new(|app| {
        *app = scene("harbor-pill");
        app.pill_open = false;
    });
    window.settle();
    assert!(window.shows(texts().works) && !there(&window, "/lines/tasks"));
    window.click("/face/fold");
    window.settle();
    assert!(there(&window, "/lines/tasks") && there(&window, "/lines/background"));
    window.click("/face/fold");
    window.settle();
    assert!(!there(&window, "/lines/tasks"));
}

#[test]
fn a_press_anywhere_else_closes_it_and_still_does_what_it_is_for() {
    let mut window = Window::new(|app| *app = scene("harbor-pill"));
    window.settle();
    window.click("/lines/tasks");
    window.settle();
    assert!(there(&window, "/lines/tasks"), "a press inside changes nothing");
    window.click("/line/text/input");
    window.press(Key::Text("Go".into()));
    window.settle();
    assert!(!there(&window, "/lines/tasks") && window.rt.state.draft().text == "Go");
}

#[test]
fn an_error_is_said_once() {
    let said = |window: &Window, what: &str| {
        window.rt.elements().iter().filter(|it| !it.exiting && it.path.ends_with(what)).count()
    };
    // The failed turn says it itself.
    let mut window = Window::new(|app| *app = scene("harbor-failed"));
    window.settle();
    assert_eq!((said(&window, "/reason"), said(&window, "/problem")), (1, 0));
    // What the user did and did not work stands on the pill until it is put away, even while something is asked.
    for name in ["harbor-failed", "harbor-approval"] {
        let mut window = Window::new(|app| {
            *app = scene(name);
            app.problem = Some(own(&"The folder is gone."));
        });
        window.settle();
        assert!(window.shows("The folder is gone.") && there(&window, "/problem"));
        assert!(!there(&window, "/problem-place"));
        window.click("/problem/acts/dismiss");
        window.settle();
        assert!(!window.shows("The folder is gone."));
    }
}

#[test]
fn what_goes_on_is_one_small_line_until_it_is_opened() {
    let mut window = Window::new(|app| *app = scene("harbor-working"));
    window.settle();
    assert!(there(&window, "/head/line") && !there(&window, "/list/parts"));
    window.click("/head/line");
    window.settle();
    assert!(there(&window, "/list/parts"));
}

#[test]
fn what_is_asked_opens_by_itself_and_gets_room() {
    let mut window = Window::new(|app| *app = scene("harbor-approval"));
    window.settle();
    let rect = |window: &Window, end: &str| window.rect(end, |it| !it.exiting && it.path.ends_with(end));
    let room = |window: &Window| rect(window, "/pill-room")[3];
    // Nothing that is said lies behind it.
    assert!((room(&window) - rect(&window, "/pill-place")[3] - 8.0).abs() < 1.0);
    let open = room(&window);
    window.click("/pill/head");
    window.settle();
    assert!(!there(&window, "/yes") && window.shows(texts().command_approval));
    assert!(room(&window) < open);
    window.click("/pill/head");
    window.settle();
    assert!(there(&window, "/yes"));
}

#[test]
fn the_pill_goes_while_the_field_offers_something() {
    let mut window = Window::new(|app| *app = scene("harbor-working"));
    window.settle();
    assert!(there(&window, "/pill"));
    window.click("/line/text/input");
    window.press(Key::Text("/".into()));
    window.settle();
    assert!(!there(&window, "/pill"));
    // What it needs stays free, so that the field does not jump.
    assert!(there(&window, "/pill-room"));
}

#[test]
fn the_field_has_one_line_until_the_text_needs_more() {
    let mut window = Window::new(|app| *app = scene("harbor"));
    let high = |window: &Window| window.rect("the field", |it| it.path.ends_with("/composer-field"))[3];
    window.rt.update(|app, _| *app.draft_mut() = TextEdit::new("Open it"));
    window.settle();
    assert!(high(&window) <= 50.0 && !there(&window, "/write/foot"));
    // The keyboard stays in the field while it changes its shape.
    window.click("/line/text/input");
    window.press(Key::Text(" and say which of the tests you ran, how long each of them took and why".into()));
    window.press(Key::Text(", then wait for me".into()));
    window.settle();
    assert!(high(&window) > 80.0 && there(&window, "/write/foot"));
    window.press(Key::Text("!".into()));
    window.settle();
    assert!(window.rt.state.draft().text.ends_with("wait for me!"));
}
