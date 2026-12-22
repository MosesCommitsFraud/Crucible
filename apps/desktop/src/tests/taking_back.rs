//! What the menus of threads and projects do besides, and the keys that take back what was put away.

use crucible_proto::{ProjectId, ThreadId, ThreadState};
use rune::{Key, KeyEvent, Mods, PointerPress};

use super::*;
use crate::app::Notice;

const AT: PointerPress = PointerPress { x: 60.0, y: 200.0 };

fn undo(window: &mut Window) {
    let mods = Mods { cmd: true, ..Mods::default() };
    window.rt.key(KeyEvent { key: Key::Command('z'), mods });
    window.settle();
}

/// Types into the field of the message, where the keyboard is then.
fn write(window: &mut Window, text: &str) {
    window.rt.update(|app, tx| app.write(tx));
    window.settle();
    window.press(Key::Text(text.into()));
}

/// Two threads in a project, the second one open.
fn two(window: &mut Window) -> [ThreadId; 2] {
    ["say one", "say two"].map(|it| {
        window.new_thread();
        window.send(it);
        window.until(|app| app.thread().is_some() && !app.chat.working());
        let id = window.rt.state.open.unwrap();
        window.until(|app| app.state.turns.get(&id).is_some_and(|it| !it.state.is_active()));
        window.settle();
        id
    })
}

#[test]
fn the_keys_take_back_what_was_put_away_even_from_a_field_that_has_text() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let [one, two] = two(&mut window);
        let state = |app: &App, id: ThreadId| app.state.threads[&id].state;
        write(&mut window, "a word");
        window.settle();
        window.rt.update(|app, _| app.settle(one, true));
        window.until(|app| state(app, one) == ThreadState::Settled);
        window.rt.update(|app, _| app.settle(two, true));
        window.until(|app| state(app, two) == ThreadState::Settled);
        // Done one after the other, they are said in one and come back together.
        assert!(matches!(&window.rt.state.list.notice, Some(Notice::Settled(all, _)) if *all == [one, two]));
        window.settle();
        assert!(window.shows(&format!("{} 2,", texts().settled)));
        undo(&mut window);
        window.until(|app| [one, two].iter().all(|it| state(app, *it) == ThreadState::Active));
        assert!(window.rt.state.list.notice.is_none());

        // Whoever goes on writing gets the keys back for what is written.
        window.rt.update(|app, _| app.open(two));
        write(&mut window, "more");
        window.rt.update(|app, _| app.settle(one, true));
        window.until(|app| state(app, one) == ThreadState::Settled);
        write(&mut window, "!");
        undo(&mut window);
        assert!(window.rt.state.list.notice.is_some());
        assert_eq!(state(&window.rt.state, one), ThreadState::Settled);
    });
}

#[test]
fn a_thread_goes_on_in_another_project() {
    with_daemon(|profile| {
        let (folder, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let mut window = Window::in_project(profile, folder.path());
        let [one, _] = two(&mut window);
        let from = window.rt.state.state.threads[&one].project.unwrap();
        window.rt.update(|app, _| app.add_project(other.path()));
        window.until(|app| app.state.projects.len() == 2);
        let to = |app: &App| app.state.projects.keys().copied().find(|it| *it != from).unwrap();
        let to: ProjectId = to(&window.rt.state);

        window.rt.update(|app, _| app.list.menu = Some((one, AT)));
        window.settle();
        window.click("/rows/move-to");
        window.settle();
        // Its own project is not offered, and nothing goes before one is chosen.
        assert!(!window.rt.elements().iter().any(|it| it.path.ends_with(&format!("/places/{from}"))));
        window.click("/buttons/act");
        assert!(window.rt.state.state.threads[&one].project == Some(from));
        window.click(&format!("/places/{to}"));
        window.settle();
        window.click("/buttons/act");
        window.until(|app| app.state.threads[&one].project == Some(to) && app.relocating.is_none());
        window.settle();
        assert!(window.shows(texts().relocated));
        let known = &window.rt.state.state;
        assert_eq!(known.threads[&one].workdir, known.projects[&to].root);
    });
}

#[test]
fn the_conversation_of_a_thread_that_is_not_open_is_copied_too() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let clipboard = rune::clipboard::memory();
        window.rt.use_clipboard(&clipboard);
        let [one, two] = two(&mut window);
        window.rt.update(|app, _| app.list.menu = Some((one, AT)));
        window.settle();
        window.click("/rows/copy");
        window.settle();
        window.click("/copy-thread");
        window.until(|_| clipboard.text().is_some_and(|it| it.contains("say one")));
        assert_eq!(window.rt.state.open, Some(two));
    });
}

#[test]
fn a_project_is_pinned_from_its_menu() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let project = window.rt.state.project().unwrap();
        for pinned in [true, false] {
            window.rt.update(|app, _| app.list.project_menu = Some((project, AT)));
            window.settle();
            window.click("/rows/pin");
            window.until(|app| app.is_pinned(project) == pinned);
        }
    });
}

#[test]
fn the_times_to_snooze_until_are_changed_where_one_is_chosen() {
    let mut window = Window::new(|app| *app = scene("harbor-snooze-custom"));
    window.settle();
    window.click("/buttons/options");
    window.settle();
    assert!(window.rt.state.snoozing.is_none());
    assert_eq!(window.rt.state.page, Some(crate::settings::Page::Threads));
}
