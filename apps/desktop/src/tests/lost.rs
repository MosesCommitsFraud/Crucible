//! A thread whose folder is gone.

use super::*;

#[test]
fn a_project_whose_folder_is_gone_goes_on_in_another() {
    with_daemon(|profile| {
        let dir = tempfile::tempdir().unwrap();
        let (root, next) = (dir.path().join("project"), dir.path().join("next"));
        std::fs::create_dir(&root).unwrap();
        let mut window = Window::in_project(profile, &root);
        window.send("say done");
        window.until(|app| app.thread().is_some_and(|it| app.state.active_turn(it.id).is_none()));
        window.until(|app| app.lost.asked.is_none());
        assert!(window.rt.state.lost_folder().is_none());

        // Windows does not move a folder that a program still looks at.
        window.until(|_| std::fs::rename(&root, &next).is_ok());
        window.rt.update(|app, _| app.look_at_folder());
        window.until(|app| app.lost_folder().is_some());
        window.settle();
        assert!(window.shows(texts().folder_gone) && !window.rt.state.can_send());
        // Nothing has changed since.
        window.click("/folder-gone/#0/words/#1/buttons/again");
        window.until(|app| app.lost.asked.is_none());
        assert!(window.rt.state.lost_folder().is_some());

        window.click("/folder-gone/#0/words/#1/buttons/change");
        window.settle();
        let typed = next.to_string_lossy().into_owned();
        window.rt.update(move |app, _| {
            app.palette.as_mut().unwrap().search = TextEdit::new(typed);
            app.look_in_folder();
        });
        window.until(|app| app.can_submit());
        window.settle();
        window.click("/submit");
        window.until(|app| app.thread().is_some_and(|it| Path::new(&it.workdir) == next));
        window.until(|app| app.lost.asked.is_none());
        window.settle();
        assert!(window.rt.state.lost_folder().is_none());
        assert!(!window.shows(texts().folder_gone));
    });
}

#[test]
fn a_thread_can_leave_its_project() {
    let mut window = Window::new(|app| *app = scene("harbor-folder-gone"));
    window.settle();
    window.click("/folder-gone/#0/words/#1/buttons/leave");
    window.settle();
    assert!(window.shows(texts().go_on_without_project_detail));
    window.click("/buttons/cancel");
    assert!(window.rt.state.relocating.is_none());
}
