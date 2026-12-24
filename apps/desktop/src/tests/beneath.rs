//! What is said in a thread about others that began for it, and about its folder.

use crucible_proto::{Request, RequestId, RequestKind};
use rune::{Key, TextEdit};

use super::{Window, scene, texts};

fn there(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

fn step_to(window: &mut Window, question: bool) {
    let app = &window.rt.state;
    let shown = app.beneath_shown().unwrap().0;
    if matches!(shown.kind, RequestKind::Question { .. }) != question {
        window.click("/steps/step-on");
        window.settle();
    }
}

#[test]
fn a_thread_shows_what_its_subagents_wait_for() {
    let mut window = Window::new(|app| *app = scene("harbor-beneath"));
    window.settle();
    let texts = texts();
    let open = window.rt.state.open;
    assert_eq!(window.rt.state.asked_all_beneath().len(), 2);
    step_to(&mut window, false);
    assert!(there(&window, "/yes") && window.shows("2/2") != window.shows("1/2"));
    assert_eq!(window.rt.state.decides(), None, "the keys only allow what the open thread asks");
    // One after the other, and after the last the first again.
    step_to(&mut window, true);
    assert!(!there(&window, "/yes") && there(&window, "/options"));
    let child = window.rt.state.question().map(|it| it.0).unwrap();
    let child = window.rt.state.state.requests[&child].thread;
    let title = window.rt.state.state.threads[&child].title.clone();
    assert!(window.shows(&title) && window.names(texts.open_question));
    window.click("/asker/open");
    window.settle();
    assert_eq!(window.rt.state.open, Some(child));
    assert_ne!(open, Some(child));
    assert!(!there(&window, "/asker"));
}

#[test]
fn words_reach_the_thread_whose_question_is_open_and_no_other() {
    let mut window = Window::new(|app| *app = scene("harbor-beneath"));
    window.settle();
    step_to(&mut window, true);
    let open = window.rt.state.open.unwrap();
    let asks = window.rt.state.question().unwrap().0;
    let child = window.rt.state.state.requests[&asks].thread;
    assert_ne!(child, open);
    let written = |window: &Window| {
        window.rt.state.drafts.get(&Some(open)).map(|it| it.text.clone()).unwrap_or_default()
    };
    let before = written(&window);
    window.click("/line/text/input");
    window.press(Key::Text("Neither".into()));
    window.settle();
    assert_eq!(window.rt.state.answers(), [["Neither"]]);
    assert_eq!(written(&window), before, "the parent hears nothing of it");

    // What the parent asks meanwhile takes neither the field nor the words.
    let permission = window.rt.state.state.requests.values();
    let permission = permission.clone().find(|it| matches!(it.kind, RequestKind::Permission { .. }));
    let own = Request { id: RequestId::new(), thread: open, ..permission.unwrap().clone() };
    let id = own.id;
    window.rt.update(move |app, _| drop(app.state.requests.insert(id, own.clone())));
    window.settle();
    assert_eq!(window.rt.state.asked().map(|it| it.id), Some(asks));
    assert!(there(&window, "/options") && window.rt.state.decides().is_none());

    // Without them the parent comes first.
    window.rt.update(|app, _| *app.draft_mut() = TextEdit::new(""));
    window.settle();
    assert_eq!(window.rt.state.asked().map(|it| it.id), Some(id));
    window.rt.update(move |app, _| drop(app.state.requests.remove(&id)));
    window.settle();

    // Folded, the field belongs to the parent again.
    window.click("/foot/head");
    window.settle();
    assert!(window.rt.state.question().is_none() && !there(&window, "/options"));
    window.click("/line/text/input");
    window.press(Key::Text("Go on".into()));
    window.settle();
    assert_eq!(window.rt.state.drafts[&Some(open)].text, "Go on");
    assert!(!window.rt.state.answers_in_words(asks));
}

#[test]
fn a_question_from_below_does_not_take_the_field_from_who_writes() {
    let mut window = Window::new(|app| *app = scene("harbor-beneath"));
    window.settle();
    let app = &window.rt.state;
    let (id, asked) = app.state.requests.iter().find(|it| it.1.kind.wants_input()).unwrap();
    let (id, asked, open) = (*id, asked.clone(), app.open);
    window.rt.update(move |app, _| {
        app.state.requests.retain(|_, it| Some(it.thread) == open);
        app.keep_asks();
        *app.draft_mut() = TextEdit::new("While I write");
        app.state.requests.insert(id, asked.clone());
        app.meet_beneath();
    });
    window.settle();
    assert!(window.rt.state.question().is_none() && there(&window, "/foot/head"));
    assert_eq!(window.rt.state.draft().text, "While I write");
    // A press opens it, and what was written is still there afterwards.
    window.click("/foot/head");
    window.settle();
    assert!(window.rt.state.question().is_some() && window.rt.state.draft().text.is_empty());
    window.click("/foot/head");
    window.settle();
    assert_eq!(window.rt.state.draft().text, "While I write");
}

#[test]
fn a_changed_branch_is_said_once_something_is_written() {
    let mut window = Window::new(|app| {
        *app = scene("harbor-drifted");
        app.rewrite("");
    });
    window.settle();
    let says = texts().branch_drifted;
    assert!(!window.shows(says));
    window.rt.update(|app, _| app.rewrite("Go on"));
    window.settle();
    assert!(window.shows(says) && window.shows("crucible/offline-sync"));
    // It does not jump away while the user thinks again.
    window.rt.update(|app, _| app.rewrite(""));
    window.settle();
    assert!(window.shows(says));
    window.click("/drifted/acts/dismiss");
    window.settle();
    window.rt.update(|app, _| app.rewrite("Go on"));
    window.settle();
    assert!(!window.shows(says));
}
