//! A message that is sent before its images are ready.

use crucible_proto::{Attachment, ThreadId};
use rune::Key;

use super::{Window, scene, texts};

fn held() -> Window {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor-held"));
    window.settle();
    window
}

fn picture(name: &str) -> Attachment {
    Attachment { name: name.into(), path: format!("/pictures/{name}"), image: true }
}

/// Whether nothing of the message is left behind.
fn sent(window: &Window, thread: Option<ThreadId>) -> bool {
    let app = &window.rt.state;
    !app.attached.contains_key(&thread) && app.drafts.get(&thread).is_none_or(|it| it.text.is_empty())
}

#[test]
fn a_message_waits_for_its_images() {
    let mut window = held();
    assert!(window.shows(&texts().held_for_images.replace("{}", "2")));
    let open = window.rt.state.open;
    window.rt.update(move |app, _| app.taken(open, Ok(picture("a.png"))));
    window.settle();
    assert!(window.shows(texts().held_for_image) && !sent(&window, open));
    window.rt.update(move |app, _| app.taken(open, Ok(picture("b.png"))));
    window.settle();
    assert!(sent(&window, open) && !window.shows(texts().held_for_image));
}

#[test]
fn a_thread_that_was_left_sends_all_the_same() {
    let mut window = held();
    let open = window.rt.state.open;
    window.rt.update(move |app, _| {
        let other = app.state.threads.keys().copied().find(|it| Some(*it) != open).unwrap();
        app.open(other);
        app.taken(open, Ok(picture("a.png")));
        app.taken(open, Ok(picture("b.png")));
    });
    assert!(sent(&window, open));
}

#[test]
fn escape_and_an_edit_take_it_back() {
    for keys in [vec![Key::Escape], vec![Key::Text("x".into()), Key::Backspace]] {
        let mut window = held();
        window.click("/line/text/input");
        for key in keys {
            window.press(key);
            window.settle();
        }
        let open = window.rt.state.open;
        window.rt.update(move |app, _| {
            app.taken(open, Ok(picture("a.png")));
            app.taken(open, Ok(picture("b.png")));
        });
        assert!(!sent(&window, open) && !window.rt.state.held());
        assert_eq!(window.rt.state.attached().len(), 2);
    }
}
