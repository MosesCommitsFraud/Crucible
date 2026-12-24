//! What stands above the field: one thing at a time, and the rest once it is open.

use super::{Window, scene, texts};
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
