//! What is said in a thread about others that began for it, and about its folder.

use crucible_proto::RequestKind;

use super::{Window, scene, texts};

#[test]
fn a_thread_shows_what_its_subagents_wait_for() {
    let mut window = Window::new(|app| *app = scene("harbor-beneath"));
    window.settle();
    let texts = texts();
    let both = texts.need_you.replacen("{}", &(texts.subagents_wait)(2), 1);
    assert!(window.shows(&both), "{both}");
    // Permissions are decided here, a question in the thread it is asked in.
    let app = &window.rt.state;
    let open = app.open;
    let asking = |app: &crate::app::App, id| {
        let kind = app.state.requests_of(id).next().map(|it| &it.kind);
        matches!(kind, Some(RequestKind::Permission { .. }))
    };
    let child = app.tasks.keys().copied().find(|it| asking(app, *it)).unwrap();
    let title = app.state.threads[&child].title.clone();
    assert!(window.shows(texts.command_approval) && window.shows(&title));
    window.click(&format!("/name-{child}"));
    window.settle();
    assert_eq!(window.rt.state.open, Some(child));
    assert_ne!(open, Some(child));
    assert!(!window.shows(&both));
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
