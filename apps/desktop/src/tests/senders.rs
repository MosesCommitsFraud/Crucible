//! Messages that did not come from the user.

use crucible_proto::{Came, HandoverId};
use rune::Key;

use super::{Window, scene, texts};

fn has(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| it.path.ends_with(end))
}

#[test]
fn a_message_of_an_agent_is_a_line_that_unfolds() {
    let mut window = Window::new(|app| *app = scene("harbor-senders"));
    window.settle();
    let more = "Please use those for the selection, too.";
    assert!(window.shows("Sync offline edits on reconnect") && !window.shows(more));
    assert!(window.shows(texts().sent_by_crucible) && !window.shows("not from the user"));
    window.click("/#0/bubble/sender");
    window.settle();
    assert!(window.shows(more));
    // It leads to the thread it is from.
    window.click("/about/open");
    window.settle();
    assert_eq!(window.rt.state.thread().unwrap().title, "Sync offline edits on reconnect");
}

#[test]
fn a_waiting_message_of_an_agent_is_folded_too() {
    let mut window = Window::new(|app| *app = scene("harbor-senders"));
    window.settle();
    let turn = window.rt.state.thread().unwrap().queue[0].turn;
    assert!(!has(&window, &format!("/queue/{turn}/bubble/words")));
    window.click(&format!("/queue/{turn}/bubble/sender"));
    window.settle();
    assert!(has(&window, &format!("/queue/{turn}/bubble/words")));
}

#[test]
fn the_arrow_key_brings_back_only_what_the_user_wrote() {
    let mut window = Window::new(|app| *app = scene("harbor-senders"));
    window.rt.update(|app, tx| app.write(tx));
    window.settle();
    window.press(Key::Up);
    let back = window.rt.state.written_text();
    assert!(!back.is_empty() && !back.contains("not from the user"), "{back}");
}

#[test]
fn a_thread_that_moved_says_where_it_came_from() {
    let mut window = Window::new(|app| *app = scene("harbor-steered"));
    let came = |open| Some(Came { id: HandoverId::new(), from: "Laptop".into(), open, story: None });
    let set = |window: &mut Window, open| {
        window.rt.update(|app, _| {
            let thread = app.open.unwrap();
            app.state.threads.get_mut(&thread).unwrap().came = came(open);
        });
        window.settle();
    };
    let said = texts().thread_moved_from.replacen("{}", "Laptop", 1);
    set(&mut window, false);
    assert!(!window.shows(&said), "it is not here yet");
    set(&mut window, true);
    assert!(window.shows(&said));
}
