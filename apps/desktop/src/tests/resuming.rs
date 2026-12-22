//! Going on with a turn that the user stopped.

use super::*;

#[test]
fn a_stopped_turn_goes_on_from_the_empty_field() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let count = |app: &App, state| app.chat.turns().iter().filter(|it| it.state == state).count();
        window.send("wait");
        window.until(|app| count(app, TurnState::Running) == 1);
        assert!(!window.rt.state.can_resume());
        window.rt.state.stop();
        window.until(|app| count(app, TurnState::Stopped) == 1);
        window.settle();
        let named = |window: &Window, name: &str| {
            let elements = window.rt.elements();
            elements.iter().any(|it| it.path.ends_with("/controls/send") && it.label.as_deref() == Some(name))
        };
        assert!(named(&window, texts().resume_thread));

        // With something written, that is sent instead.
        window.rt.update(|app, _| *app.draft_mut() = TextEdit::new("say done"));
        window.settle();
        assert!(named(&window, texts().send));
        window.rt.update(|app, _| *app.draft_mut() = TextEdit::new(""));
        window.settle();
        window.click("/controls/send");
        window.until(|app| count(app, TurnState::Finished) == 1);
        assert!(!window.rt.state.can_resume());
    });
}
