//! The page about archived threads.

use crucible_proto::{ProjectId, Thread, ThreadState};

use super::*;

/// The archived one first, then all threads that are not.
fn page(change: impl FnOnce(&mut App)) -> Window {
    let mut window = Window::sized((1280.0, 1600.0), |app| {
        *app = scene("conversation");
        let settled = app.state.threads.values_mut().find(|it| it.state == ThreadState::Settled);
        settled.unwrap().state = ThreadState::Archived;
        change(app);
        app.show_page(Page::Archive);
    });
    window.settle();
    window
}

fn archived(app: &App) -> &Thread {
    app.state.threads.values().find(|it| it.state == ThreadState::Archived).unwrap()
}

#[test]
fn the_page_about_the_archive_says_when_nothing_is_there() {
    let texts = texts();
    let window = page(|app| app.state.threads.retain(|_, it| it.state != ThreadState::Archived));
    assert!(window.shows(texts.no_archived) && window.shows(texts.no_archived_detail));
}

#[test]
fn an_archived_thread_comes_back_from_the_page() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.new_thread();
        window.send("say done");
        window.until(|app| app.thread().is_some() && !app.chat.working());
        let id = window.rt.state.open.unwrap();
        window.until(|app| app.state.turns.get(&id).is_some_and(|it| !it.state.is_active()));
        window.rt.update(|app, _| {
            app.put_in_archive(vec![id]);
            app.show_page(Page::Archive);
        });
        window.until(|app| app.state.threads[&id].state == ThreadState::Archived);
        window.settle();
        window.click(&format!("/thread-{id}/acts/back"));
        window.until(|app| app.state.threads[&id].state == ThreadState::Active);
        window.settle();
        assert!(window.shows(texts().no_archived));
    });
}

#[test]
fn an_archived_thread_is_deleted_only_after_asking_by_its_menu_as_well() {
    let mut window = page(|_| {});
    let id = archived(&window.rt.state).id;
    window.click(&format!("/thread-{id}/acts/delete"));
    window.settle();
    assert!(window.rt.state.deleting.is_some());
    window.press(Key::Escape);
    assert!(window.rt.state.deleting.is_none() && window.rt.state.page == Some(Page::Archive));
    window.click_secondary(&format!("/thread-{id}"));
    window.settle();
    assert!(window.shows(texts().unarchive) && window.rt.state.archive.menu.is_some());
    window.press(Key::Escape);
    assert!(window.rt.state.archive.menu.is_none() && window.rt.state.page == Some(Page::Archive));
}

#[test]
fn a_project_shows_only_its_own_and_long_lists_come_in_portions() {
    let mut window = page(|app| {
        let one = archived(app).clone();
        for _ in 0..60 {
            let it = Thread { id: crucible_proto::ThreadId::new(), ..one.clone() };
            app.state.threads.insert(it.id, it);
        }
    });
    let rows = |window: &Window| {
        let elements = window.rt.elements();
        elements.iter().filter(|it| it.path.ends_with("/acts/back")).count()
    };
    assert_eq!(rows(&window), 50);
    window.click("/more/show");
    window.settle();
    assert_eq!(rows(&window), 61);
    let mine = archived(&window.rt.state).project;
    let other = window.rt.state.state.projects.keys().copied().find(|it: &ProjectId| Some(*it) != mine);
    window.rt.update(|app, _| app.show_scope(other));
    window.settle();
    assert_eq!(rows(&window), 0);
    assert!(window.shows(texts().no_archived));
}
