//! What can be done with a plan besides deciding on it.

use crucible_proto::{Request, RequestId, RequestKind};
use rune::TextEdit;

use super::{Window, scene, texts, with_daemon};

#[test]
fn a_plan_is_saved_beside_the_code() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("say one");
        window.until(|app| app.chat.asked().len() == 1 && !app.chat.working());
        let id = RequestId::new();
        window.rt.update(|app, _| {
            let (thread, turn) = (app.open.unwrap(), app.state.turns[&app.open.unwrap()].id);
            let kind = RequestKind::Plan { plan: "# Cache results\n\nFirst".into() };
            app.state
                .requests
                .insert(id, Request { id, thread, turn, generation: 0, native: String::new(), kind });
            app.ask_where_to_save(id);
        });
        window.settle();
        assert_eq!(window.rt.state.asks.save_as.text, "cache-results.md");
        window.rt.update(|app, _| app.asks.save_as = TextEdit::new("docs/plan.md"));
        window.settle();
        window.click("/buttons/save");
        window.until(|app| app.asks.saving.is_none());
        let saved = || std::fs::read_to_string(folder.path().join("docs/plan.md")).unwrap();
        assert_eq!(saved(), "# Cache results\n\nFirst\n");
        window.settle();
        assert!(window.shows(texts().plan_saved));

        // What is there already stays, and the dialog too.
        std::fs::write(folder.path().join("docs/plan.md"), "mine").unwrap();
        window.rt.update(|app, _| {
            app.ask_where_to_save(id);
            app.asks.save_as = TextEdit::new("docs/plan.md");
        });
        window.settle();
        window.click("/buttons/save");
        window.until(|app| app.asks.saving.as_ref().is_some_and(|it| !it.busy));
        window.settle();
        assert_eq!(saved(), "mine");
        assert!(window.shows(texts().plan_not_saved));
    });
}

#[test]
fn a_plan_needs_a_place_to_be_saved() {
    let mut window = Window::new(|app| *app = scene("harbor-plan-save"));
    window.rt.state.language = rune::system_languages().into_iter().next();
    window.settle();
    window.rt.update(|app, _| app.asks.save_as = TextEdit::new(" "));
    window.settle();
    window.click("/buttons/save");
    window.settle();
    assert!(window.shows(texts().plan_path_empty) && window.rt.state.asks.saving.is_some());
    window.click("/buttons/cancel");
    assert!(window.rt.state.asks.saving.is_none());
}
